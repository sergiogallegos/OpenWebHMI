//! Minimal Modbus TCP slave used by OpenWebHMI driver tests.
//!
//! This simulator intentionally implements only the function codes exercised by
//! `crates/driver-modbus`: FC1/2/3/4 reads and FC5/6/15/16 writes.

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, Notify};

const FC_READ_COILS: u8 = 1;
const FC_READ_DISCRETE_INPUTS: u8 = 2;
const FC_READ_HOLDING_REGISTERS: u8 = 3;
const FC_READ_INPUT_REGISTERS: u8 = 4;
const FC_WRITE_SINGLE_COIL: u8 = 5;
const FC_WRITE_SINGLE_REGISTER: u8 = 6;
const FC_WRITE_MULTIPLE_COILS: u8 = 15;
const FC_WRITE_MULTIPLE_REGISTERS: u8 = 16;

const EX_ILLEGAL_FUNCTION: u8 = 1;
const EX_ILLEGAL_DATA_ADDRESS: u8 = 2;
const EX_ILLEGAL_DATA_VALUE: u8 = 3;

/// Shared simulator state.
#[derive(Debug)]
pub struct SimState {
    holding: Vec<u16>,
    input: Vec<u16>,
    coils: Vec<bool>,
    discrete: Vec<bool>,
    notify: Notify,
    assembly: Option<tokio::time::Instant>,
}

impl Default for SimState {
    fn default() -> Self {
        let mut holding = vec![0; 512];
        let f32_words = 12.5_f32.to_bits().to_be_bytes();
        holding[100] = u16::from_be_bytes([f32_words[0], f32_words[1]]);
        holding[101] = u16::from_be_bytes([f32_words[2], f32_words[3]]);
        holding[200] = 0x4f4b;
        holding[201] = 0x2100;

        let mut input = vec![0; 512];
        input[10] = 1234;

        let mut coils = vec![false; 2048];
        coils[0] = true;

        let mut discrete = vec![false; 2048];
        discrete[0] = true;

        Self {
            holding,
            input,
            coils,
            discrete,
            notify: Notify::new(),
            assembly: None,
        }
    }
}

impl SimState {
    fn update_assembly(&mut self, ticks: u32) {
        // Twelve six-second parts and a ten-second automatic recovery.
        let period = ticks / 820;
        let phase = ticks % 820;
        let fault = phase >= 720;
        let cleared = phase >= 770;
        let total = period * 12 + phase.min(720) / 60;
        let failed = total / 10;
        let passed = total - failed;
        let step = if fault { 0 } else { 1 + phase % 60 / 10 };
        let jam = fault && !cleared && period.is_multiple_of(2);
        let low_air = fault && !cleared && !jam;
        let code = if !fault {
            0
        } else if period.is_multiple_of(2) {
            101
        } else {
            202
        };
        let torque_ok = step >= 4 && !(total + 1).is_multiple_of(10);
        let inspected = step >= 5 && torque_ok;
        self.discrete[..25].copy_from_slice(&[
            !fault,
            true,
            !jam,
            !fault,
            true,
            fault,
            false,
            false,
            fault,
            false,
            !fault,
            false,
            false,
            false,
            !fault,
            cleared,
            step >= 2,
            (2..=5).contains(&step),
            step == 3,
            torque_ok,
            inspected,
            step == 6 && !inspected,
            jam,
            low_air,
            !low_air,
        ]);
        let run = period * 720 + phase.min(720);
        let availability = 100.0 * run as f32 / ticks.max(1) as f32;
        let performance = 5000.0 * total as f32 / run.max(1) as f32;
        let quality = 100.0 * passed as f32 / total.max(1) as f32;
        let torque = if torque_ok {
            12.4
        } else if step >= 4 {
            8.2
        } else {
            0.0
        };
        let numbers = [
            u32::from(fault),
            total,
            passed,
            failed,
            step,
            ticks,
            ticks / 10,
            run / 10,
            (ticks - run) / 10,
            code,
            period + u32::from(fault),
            12 - total % 12,
        ];
        let readings = [
            quality,
            availability,
            performance,
            availability * performance * quality / 10000.0,
            torque,
            if low_air { 3.1 } else { 6.2 },
            if fault {
                0.0
            } else {
                (phase % 60) as f32 / 10.0
            },
            5.0,
        ];
        for (pair, value) in self.input[..40]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(numbers.into_iter().chain(readings.map(f32::to_bits)))
        {
            pair[0] = (value >> 16) as u16;
            pair[1] = value as u16;
        }
        let operation = match step {
            1 => "01  Feed housing",
            2 => "02  Clamp fixture",
            3 => "03  Press insert",
            4 => "04  Tighten fastener",
            5 => "05  Inspect assembly",
            6 => "06  Sort and eject",
            _ => "00  Idle",
        };
        let alarm = if cleared {
            "Cause cleared. Simulated auto resume."
        } else if jam {
            "101  Outfeed jam - auto recovery"
        } else if low_air {
            "202  Low air pressure - auto recovery"
        } else {
            ""
        };
        let seconds = ticks / 10;
        let clock = format!(
            "{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        );
        let part = format!("AC-{total:06}");
        let result = if total == 0 {
            "Pending"
        } else if total.is_multiple_of(10) {
            "Reject"
        } else {
            "Pass"
        };
        for (range, text) in [
            (40..46, if fault { "Faulted" } else { "Running" }),
            (
                46..66,
                if cleared {
                    alarm
                } else if fault {
                    "Check alarm cause"
                } else {
                    operation
                },
            ),
            (66..90, alarm),
            (90..94, clock.as_str()),
            (94..100, part.as_str()),
            (100..104, result),
            (104..116, operation),
            (116..120, "Auto"),
        ] {
            let mut bytes = text.bytes().chain(std::iter::repeat(0));
            for word in &mut self.input[range] {
                *word = u16::from_be_bytes([bytes.next().unwrap_or(0), bytes.next().unwrap_or(0)]);
            }
        }
        self.input[120..124].copy_from_slice(&[0x4148, 0, 0, 0x4148]);
    }

    /// Return a holding register value.
    pub async fn holding(&self, address: u16) -> Option<u16> {
        self.holding.get(address as usize).copied()
    }

    /// Return a coil value.
    pub async fn coil(&self, address: u16) -> Option<bool> {
        self.coils.get(address as usize).copied()
    }

    /// Wait until any write modifies simulator state.
    pub async fn wait_for_write(&self) {
        self.notify.notified().await;
    }
}

/// Shared simulator state handle.
pub type SharedSimState = Arc<Mutex<SimState>>;

/// Create the default simulator state.
pub fn default_state() -> SharedSimState {
    Arc::new(Mutex::new(SimState::default()))
}

/// Start a read-only Cell 1 image with an independent simulation clock.
pub fn assembly_state() -> SharedSimState {
    Arc::new(Mutex::new(SimState {
        assembly: Some(tokio::time::Instant::now()),
        ..SimState::default()
    }))
}

/// Serve Modbus TCP on an already-bound listener.
pub async fn serve(listener: TcpListener, state: SharedSimState) -> Result<()> {
    loop {
        let (stream, peer) = listener.accept().await?;
        let state = state.clone();
        tokio::spawn(async move {
            if let Err(error) = handle_connection(stream, state).await {
                tracing::debug!(%peer, %error, "sim-modbus connection ended");
            }
        });
    }
}

/// Bind and serve Modbus TCP until the task is cancelled.
pub async fn bind_and_serve(bind: SocketAddr, state: SharedSimState) -> Result<()> {
    let listener = TcpListener::bind(bind).await?;
    tracing::info!(%bind, "sim-modbus listening");
    serve(listener, state).await
}

async fn handle_connection(mut stream: TcpStream, state: SharedSimState) -> Result<()> {
    loop {
        let mut header = [0_u8; 7];
        stream.read_exact(&mut header).await?;
        let transaction_id = u16::from_be_bytes([header[0], header[1]]);
        let protocol_id = u16::from_be_bytes([header[2], header[3]]);
        if protocol_id != 0 {
            bail!("unsupported protocol id {protocol_id}");
        }
        let length = u16::from_be_bytes([header[4], header[5]]) as usize;
        if length == 0 {
            bail!("invalid zero-length Modbus frame");
        }
        let unit_id = header[6];
        let mut pdu = vec![0_u8; length - 1];
        stream.read_exact(&mut pdu).await?;

        let response_pdu = {
            let mut guard = state.lock().await;
            match handle_pdu(&mut guard, &pdu) {
                Ok(response) => response,
                Err(exception) => vec![pdu.first().copied().unwrap_or_default() | 0x80, exception],
            }
        };

        let response_length = response_pdu.len() + 1;
        let mut response = Vec::with_capacity(7 + response_pdu.len());
        response.extend_from_slice(&transaction_id.to_be_bytes());
        response.extend_from_slice(&0_u16.to_be_bytes());
        response.extend_from_slice(&(response_length as u16).to_be_bytes());
        response.push(unit_id);
        response.extend_from_slice(&response_pdu);
        stream.write_all(&response).await?;
    }
}

fn handle_pdu(state: &mut SimState, pdu: &[u8]) -> Result<Vec<u8>, u8> {
    let function = *pdu.first().ok_or(EX_ILLEGAL_DATA_VALUE)?;
    if let Some(start) = state.assembly {
        let ticks = ((start.elapsed().as_millis() / 100) % 288_000) as u32;
        state.update_assembly(ticks);
        return match function {
            FC_READ_DISCRETE_INPUTS => read_bits(function, &state.discrete[..25], pdu),
            FC_READ_INPUT_REGISTERS => read_registers(function, &state.input[..124], pdu),
            _ => Err(EX_ILLEGAL_FUNCTION),
        };
    }
    match function {
        FC_READ_COILS => read_bits(function, &state.coils, pdu),
        FC_READ_DISCRETE_INPUTS => read_bits(function, &state.discrete, pdu),
        FC_READ_HOLDING_REGISTERS => read_registers(function, &state.holding, pdu),
        FC_READ_INPUT_REGISTERS => read_registers(function, &state.input, pdu),
        FC_WRITE_SINGLE_COIL => write_single_coil(state, pdu),
        FC_WRITE_SINGLE_REGISTER => write_single_register(state, pdu),
        FC_WRITE_MULTIPLE_COILS => write_multiple_coils(state, pdu),
        FC_WRITE_MULTIPLE_REGISTERS => write_multiple_registers(state, pdu),
        _ => Err(EX_ILLEGAL_FUNCTION),
    }
}

fn read_bits(function: u8, values: &[bool], pdu: &[u8]) -> Result<Vec<u8>, u8> {
    let (address, quantity) = read_address_and_quantity(pdu)?;
    if quantity == 0 || quantity > 2000 {
        return Err(EX_ILLEGAL_DATA_VALUE);
    }
    let end = address
        .checked_add(quantity)
        .ok_or(EX_ILLEGAL_DATA_ADDRESS)? as usize;
    let slice = values
        .get(address as usize..end)
        .ok_or(EX_ILLEGAL_DATA_ADDRESS)?;
    let byte_count = slice.len().div_ceil(8);
    let mut response = vec![function, byte_count as u8];
    response.resize(2 + byte_count, 0);
    for (index, bit) in slice.iter().copied().enumerate() {
        if bit {
            response[2 + index / 8] |= 1 << (index % 8);
        }
    }
    Ok(response)
}

fn read_registers(function: u8, values: &[u16], pdu: &[u8]) -> Result<Vec<u8>, u8> {
    let (address, quantity) = read_address_and_quantity(pdu)?;
    if quantity == 0 || quantity > 125 {
        return Err(EX_ILLEGAL_DATA_VALUE);
    }
    let end = address
        .checked_add(quantity)
        .ok_or(EX_ILLEGAL_DATA_ADDRESS)? as usize;
    let slice = values
        .get(address as usize..end)
        .ok_or(EX_ILLEGAL_DATA_ADDRESS)?;
    let mut response = vec![function, (slice.len() * 2) as u8];
    for value in slice {
        response.extend_from_slice(&value.to_be_bytes());
    }
    Ok(response)
}

fn write_single_coil(state: &mut SimState, pdu: &[u8]) -> Result<Vec<u8>, u8> {
    if pdu.len() != 5 {
        return Err(EX_ILLEGAL_DATA_VALUE);
    }
    let address = u16::from_be_bytes([pdu[1], pdu[2]]) as usize;
    let value = match u16::from_be_bytes([pdu[3], pdu[4]]) {
        0x0000 => false,
        0xff00 => true,
        _ => return Err(EX_ILLEGAL_DATA_VALUE),
    };
    *state
        .coils
        .get_mut(address)
        .ok_or(EX_ILLEGAL_DATA_ADDRESS)? = value;
    state.notify.notify_waiters();
    Ok(pdu.to_vec())
}

fn write_single_register(state: &mut SimState, pdu: &[u8]) -> Result<Vec<u8>, u8> {
    if pdu.len() != 5 {
        return Err(EX_ILLEGAL_DATA_VALUE);
    }
    let address = u16::from_be_bytes([pdu[1], pdu[2]]) as usize;
    let value = u16::from_be_bytes([pdu[3], pdu[4]]);
    *state
        .holding
        .get_mut(address)
        .ok_or(EX_ILLEGAL_DATA_ADDRESS)? = value;
    state.notify.notify_waiters();
    Ok(pdu.to_vec())
}

fn write_multiple_coils(state: &mut SimState, pdu: &[u8]) -> Result<Vec<u8>, u8> {
    if pdu.len() < 6 {
        return Err(EX_ILLEGAL_DATA_VALUE);
    }
    let (address, quantity) = read_address_and_quantity(pdu)?;
    let byte_count = pdu[5] as usize;
    if pdu.len() != 6 + byte_count {
        return Err(EX_ILLEGAL_DATA_VALUE);
    }
    let end = address
        .checked_add(quantity)
        .ok_or(EX_ILLEGAL_DATA_ADDRESS)? as usize;
    let slice = state
        .coils
        .get_mut(address as usize..end)
        .ok_or(EX_ILLEGAL_DATA_ADDRESS)?;
    for (index, value) in slice.iter_mut().enumerate() {
        *value = (pdu[6 + index / 8] & (1 << (index % 8))) != 0;
    }
    state.notify.notify_waiters();
    Ok(vec![
        FC_WRITE_MULTIPLE_COILS,
        pdu[1],
        pdu[2],
        pdu[3],
        pdu[4],
    ])
}

fn write_multiple_registers(state: &mut SimState, pdu: &[u8]) -> Result<Vec<u8>, u8> {
    if pdu.len() < 6 {
        return Err(EX_ILLEGAL_DATA_VALUE);
    }
    let (address, quantity) = read_address_and_quantity(pdu)?;
    let byte_count = pdu[5] as usize;
    if pdu.len() != 6 + byte_count || byte_count != quantity as usize * 2 {
        return Err(EX_ILLEGAL_DATA_VALUE);
    }
    let end = address
        .checked_add(quantity)
        .ok_or(EX_ILLEGAL_DATA_ADDRESS)? as usize;
    let slice = state
        .holding
        .get_mut(address as usize..end)
        .ok_or(EX_ILLEGAL_DATA_ADDRESS)?;
    for (index, value) in slice.iter_mut().enumerate() {
        let offset = 6 + index * 2;
        *value = u16::from_be_bytes([pdu[offset], pdu[offset + 1]]);
    }
    state.notify.notify_waiters();
    Ok(vec![
        FC_WRITE_MULTIPLE_REGISTERS,
        pdu[1],
        pdu[2],
        pdu[3],
        pdu[4],
    ])
}

fn read_address_and_quantity(pdu: &[u8]) -> Result<(u16, u16), u8> {
    if pdu.len() < 5 {
        return Err(EX_ILLEGAL_DATA_VALUE);
    }
    Ok((
        u16::from_be_bytes([pdu[1], pdu[2]]),
        u16::from_be_bytes([pdu[3], pdu[4]]),
    ))
}

/// Bind helper used by tests that already need the selected port.
pub async fn bind_ephemeral() -> Result<(TcpListener, SocketAddr)> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("bind sim-modbus ephemeral port")?;
    let addr = listener.local_addr().map_err(|err| anyhow!(err))?;
    Ok((listener, addr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assembly_image_is_read_only_and_recovers_from_both_faults() {
        let mut state = SimState {
            assembly: Some(tokio::time::Instant::now()),
            ..SimState::default()
        };
        for function in [1, 3, 5, 6, 15, 16] {
            assert_eq!(
                handle_pdu(&mut state, &[function, 0, 0, 0, 1]),
                Err(EX_ILLEGAL_FUNCTION)
            );
        }
        state.update_assembly(600);
        assert_eq!(&state.input[2..8], &[0, 10, 0, 9, 0, 1]);
        assert_eq!(state.input[100], u16::from_be_bytes(*b"Re"));
        for (tick, code, bit) in [(720, 101, 22), (1540, 202, 23)] {
            state.update_assembly(tick);
            assert!(!state.discrete[0] && state.discrete[5] && state.discrete[bit]);
            assert_eq!(state.input[19], code);
            state.update_assembly(tick + 50);
            assert!(state.discrete[5] && !state.discrete[bit]);
            state.update_assembly(tick + 100);
            assert!(state.discrete[3] && !state.discrete[5]);
            assert_eq!(state.input[9], 1);
            assert_eq!(state.input[66], 0);
        }
    }
}
