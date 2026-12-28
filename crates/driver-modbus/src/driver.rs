//! Modbus driver implementation.

use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use futures_util::future::BoxFuture;
use futures_util::stream::{self, BoxStream};
use openwebhmi_driver_api::{
    Capabilities, Driver, DriverError, DriverMetadata, DriverResult, DriverUpdate, TagAddress,
    TagNode, make_metadata,
};
use openwebhmi_protocol::{Quality, TagValue};
use tokio::net::{TcpStream, lookup_host};
use tokio::sync::Mutex;
use tokio::time;
use tokio_modbus::ExceptionCode;
use tokio_modbus::client::{rtu, tcp};
use tokio_modbus::prelude::{Client, Request, Response, Slave, SlaveContext, Writer};
use tokio_serial::{DataBits, FlowControl};

use crate::address::{Area, EncodedValue, ModbusAddress};
use crate::connection::{Connection, ModbusConfig, Parity, StopBits};

type SharedClient = Arc<RequestClient>;

struct RequestClient {
    inner: Mutex<Option<Box<dyn ModbusClientLike>>>,
    timeout: Duration,
}

impl RequestClient {
    fn shared(client: Box<dyn ModbusClientLike>, config: &ModbusConfig) -> SharedClient {
        Arc::new(Self {
            inner: Mutex::new(Some(client)),
            timeout: Duration::from_millis(config.request_timeout_ms),
        })
    }

    async fn request<T>(
        &self,
        unit_id: u8,
        operation: impl for<'a> FnOnce(&'a mut dyn ModbusClientLike) -> BoxFuture<'a, DriverResult<T>>,
    ) -> DriverResult<T> {
        let deadline = time::Instant::now() + self.timeout;
        let mut guard = time::timeout_at(deadline, self.inner.lock())
            .await
            .map_err(|_| DriverError::Io(io::ErrorKind::TimedOut.into()))?;
        // Cancellation or timeout must discard the socket before another caller
        // can consume a late reply. The gateway reconnects on stream end.
        let mut client = guard.take().ok_or(DriverError::NotConnected)?;
        client.set_slave(Slave(unit_id));
        let result = time::timeout_at(deadline, operation(client.as_mut()))
            .await
            .map_err(|_| DriverError::Io(io::ErrorKind::TimedOut.into()))?;
        if !matches!(result, Err(DriverError::Io(_))) {
            *guard = Some(client);
        }
        result
    }
}

type ModbusRequestResult<T> = Result<Result<T, ExceptionCode>, tokio_modbus::Error>;

#[async_trait]
pub(crate) trait ModbusClientLike: Send {
    async fn read_coils(&mut self, address: u16, quantity: u16) -> ModbusRequestResult<Vec<bool>>;
    async fn read_discrete_inputs(
        &mut self,
        address: u16,
        quantity: u16,
    ) -> ModbusRequestResult<Vec<bool>>;
    async fn read_holding_registers(
        &mut self,
        address: u16,
        quantity: u16,
    ) -> ModbusRequestResult<Vec<u16>>;
    async fn read_input_registers(
        &mut self,
        address: u16,
        quantity: u16,
    ) -> ModbusRequestResult<Vec<u16>>;
    async fn write_single_coil(&mut self, address: u16, value: bool) -> ModbusRequestResult<()>;
    async fn write_single_register(&mut self, address: u16, value: u16) -> ModbusRequestResult<()>;
    async fn write_multiple_coils(
        &mut self,
        address: u16,
        values: Vec<bool>,
    ) -> ModbusRequestResult<()>;
    async fn write_multiple_registers(
        &mut self,
        address: u16,
        values: Vec<u16>,
    ) -> ModbusRequestResult<()>;
    fn set_slave(&mut self, slave: Slave);
}

struct RealModbusClient {
    context: tokio_modbus::client::Context,
}

// The upstream Reader methods debug-assert response lengths before we can
// mark individual missing values bad. Client::call leaves decoding to us.
#[async_trait]
impl ModbusClientLike for RealModbusClient {
    async fn read_coils(&mut self, address: u16, quantity: u16) -> ModbusRequestResult<Vec<bool>> {
        match self
            .context
            .call(Request::ReadCoils(address, quantity))
            .await?
        {
            Ok(Response::ReadCoils(values)) => Ok(Ok(values)),
            Err(exception) => Ok(Err(exception)),
            _ => Err(tokio_modbus::Error::Transport(
                io::ErrorKind::InvalidData.into(),
            )),
        }
    }

    async fn read_discrete_inputs(
        &mut self,
        address: u16,
        quantity: u16,
    ) -> ModbusRequestResult<Vec<bool>> {
        match self
            .context
            .call(Request::ReadDiscreteInputs(address, quantity))
            .await?
        {
            Ok(Response::ReadDiscreteInputs(values)) => Ok(Ok(values)),
            Err(exception) => Ok(Err(exception)),
            _ => Err(tokio_modbus::Error::Transport(
                io::ErrorKind::InvalidData.into(),
            )),
        }
    }

    async fn read_holding_registers(
        &mut self,
        address: u16,
        quantity: u16,
    ) -> ModbusRequestResult<Vec<u16>> {
        match self
            .context
            .call(Request::ReadHoldingRegisters(address, quantity))
            .await?
        {
            Ok(Response::ReadHoldingRegisters(values)) => Ok(Ok(values)),
            Err(exception) => Ok(Err(exception)),
            _ => Err(tokio_modbus::Error::Transport(
                io::ErrorKind::InvalidData.into(),
            )),
        }
    }

    async fn read_input_registers(
        &mut self,
        address: u16,
        quantity: u16,
    ) -> ModbusRequestResult<Vec<u16>> {
        match self
            .context
            .call(Request::ReadInputRegisters(address, quantity))
            .await?
        {
            Ok(Response::ReadInputRegisters(values)) => Ok(Ok(values)),
            Err(exception) => Ok(Err(exception)),
            _ => Err(tokio_modbus::Error::Transport(
                io::ErrorKind::InvalidData.into(),
            )),
        }
    }

    async fn write_single_coil(&mut self, address: u16, value: bool) -> ModbusRequestResult<()> {
        self.context.write_single_coil(address, value).await
    }

    async fn write_single_register(&mut self, address: u16, value: u16) -> ModbusRequestResult<()> {
        self.context.write_single_register(address, value).await
    }

    async fn write_multiple_coils(
        &mut self,
        address: u16,
        values: Vec<bool>,
    ) -> ModbusRequestResult<()> {
        self.context.write_multiple_coils(address, &values).await
    }

    async fn write_multiple_registers(
        &mut self,
        address: u16,
        values: Vec<u16>,
    ) -> ModbusRequestResult<()> {
        self.context
            .write_multiple_registers(address, &values)
            .await
    }

    fn set_slave(&mut self, slave: Slave) {
        self.context.set_slave(slave);
    }
}

/// Modbus TCP/RTU client driver.
#[derive(Default)]
pub struct ModbusDriver {
    client: Option<SharedClient>,
    config: Option<ModbusConfig>,
}

impl ModbusDriver {
    /// Construct a disconnected Modbus driver.
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub(crate) fn with_client(client: Box<dyn ModbusClientLike>, config: ModbusConfig) -> Self {
        Self {
            client: Some(RequestClient::shared(client, &config)),
            config: Some(config),
        }
    }

    fn client(&self) -> DriverResult<SharedClient> {
        self.client.clone().ok_or(DriverError::NotConnected)
    }
}

#[async_trait]
impl Driver for ModbusDriver {
    fn metadata(&self) -> DriverMetadata {
        make_metadata(
            "Modbus",
            "Modbus TCP/RTU",
            env!("CARGO_PKG_VERSION"),
            Capabilities::new(false, false, true, true),
        )
    }

    async fn connect(&mut self, config: serde_json::Value) -> DriverResult<()> {
        let config = ModbusConfig::from_value(config)
            .map_err(|err| DriverError::Other(anyhow::anyhow!("invalid Modbus config: {err}")))?;
        let client = connect_client(&config).await?;
        self.client = Some(RequestClient::shared(Box::new(client), &config));
        self.config = Some(config);
        Ok(())
    }

    async fn disconnect(&mut self) -> DriverResult<()> {
        self.client = None;
        Ok(())
    }

    async fn browse(&self, _path: Option<&str>) -> DriverResult<Vec<TagNode>> {
        Err(DriverError::UnsupportedType {
            device_type: "Modbus has no browse service".to_string(),
        })
    }

    async fn read(&self, address: &TagAddress) -> DriverResult<TagValue> {
        let address = parse_address(address)?;
        let client = self.client()?;
        let count = usize::from(address.count);
        match read_range(
            &client,
            address.unit_id,
            address.area,
            address.address,
            address.count,
        )
        .await?
        {
            GroupPayload::Bits(values) => address.decode_bits(response_slice(&values, 0, count)?),
            GroupPayload::Registers(values) => {
                address.decode_registers(response_slice(&values, 0, count)?)
            }
        }
    }

    async fn write(&self, address: &TagAddress, value: TagValue) -> DriverResult<()> {
        let address = parse_address(address)?;
        let encoded = address.encode_value(value)?;
        let client = self.client()?;
        client
            .request(address.unit_id, move |guard| {
                Box::pin(async move {
                    match encoded {
                        EncodedValue::Bits(bits) if bits.len() == 1 => {
                            flatten(guard.write_single_coil(address.address, bits[0]).await)
                        }
                        EncodedValue::Bits(bits) => {
                            flatten(guard.write_multiple_coils(address.address, bits).await)
                        }
                        EncodedValue::Registers(registers) if registers.len() == 1 => flatten(
                            guard
                                .write_single_register(address.address, registers[0])
                                .await,
                        ),
                        EncodedValue::Registers(registers) => flatten(
                            guard
                                .write_multiple_registers(address.address, registers)
                                .await,
                        ),
                    }
                })
            })
            .await
    }

    async fn subscribe(
        &self,
        addresses: Vec<TagAddress>,
    ) -> DriverResult<BoxStream<'static, DriverUpdate>> {
        if addresses.is_empty() {
            return Ok(Box::pin(stream::empty()));
        }
        let mut pending = VecDeque::new();
        let mut requests = Vec::new();
        for address in addresses {
            match parse_address(&address) {
                Ok(parsed) => requests.push(SubscriptionAddress {
                    raw: address,
                    parsed,
                }),
                Err(error) => pending.push_back(update_from_result(address, Err(error), now_ms())),
            }
        }

        let client = self.client()?;
        let poll_rate_ms = self
            .config
            .as_ref()
            .map(|config| config.poll_rate_ms)
            .unwrap_or(250)
            .max(10);

        let state = SubscriptionState {
            client,
            groups: build_read_groups(requests),
            interval: time::interval(Duration::from_millis(poll_rate_ms)),
            pending,
        };

        Ok(Box::pin(stream::unfold(state, |mut state| async move {
            loop {
                if let Some(update) = state.pending.pop_front() {
                    return Some((update, state));
                }

                if state.groups.is_empty() {
                    return std::future::pending().await;
                }
                state.interval.tick().await;
                let ts_ms = now_ms();
                state
                    .pending
                    .extend(poll_groups(&state.client, &state.groups, ts_ms).await?);
            }
        })))
    }
}

struct SubscriptionState {
    client: SharedClient,
    groups: Vec<ReadGroup>,
    interval: time::Interval,
    pending: VecDeque<DriverUpdate>,
}

#[derive(Clone)]
struct SubscriptionAddress {
    raw: TagAddress,
    parsed: ModbusAddress,
}

#[derive(Clone)]
struct ReadGroup {
    unit_id: u8,
    area: Area,
    start: u16,
    count: u16,
    items: Vec<SubscriptionAddress>,
}

async fn poll_groups(
    client: &SharedClient,
    groups: &[ReadGroup],
    ts_ms: u64,
) -> Option<Vec<DriverUpdate>> {
    let mut updates = Vec::new();
    for group in groups {
        // A gateway command can suspend stream polling while waiting for the
        // same socket. Let only the current bounded exchange finish on its own.
        let client = client.clone();
        let ReadGroup {
            unit_id,
            area,
            start,
            count,
            ..
        } = *group;
        let exchange =
            tokio::spawn(async move { read_range(&client, unit_id, area, start, count).await });
        match exchange.await.ok()? {
            Ok(GroupPayload::Bits(bits)) => {
                updates.extend(group.items.iter().map(|item| {
                    let offset = (item.parsed.address - group.start) as usize;
                    let count = item.parsed.count as usize;
                    let result = response_slice(&bits, offset, count)
                        .and_then(|slice| item.parsed.decode_bits(slice));
                    update_from_result(item.raw.clone(), result, ts_ms)
                }));
            }
            Ok(GroupPayload::Registers(registers)) => {
                updates.extend(group.items.iter().map(|item| {
                    let offset = (item.parsed.address - group.start) as usize;
                    let count = item.parsed.count as usize;
                    let result = response_slice(&registers, offset, count)
                        .and_then(|slice| item.parsed.decode_registers(slice));
                    update_from_result(item.raw.clone(), result, ts_ms)
                }));
            }
            Err(DriverError::Io(_) | DriverError::NotConnected | DriverError::Connecting) => {
                return None;
            }
            Err(error) => {
                updates.extend(group.items.iter().map(|item| DriverUpdate {
                    address: item.raw.clone(),
                    value: TagValue::String(error.to_string()),
                    quality: error.into_quality(),
                    ts_ms,
                }));
            }
        }
    }
    Some(updates)
}

fn response_slice<T>(values: &[T], offset: usize, count: usize) -> DriverResult<&[T]> {
    values
        .get(offset..)
        .and_then(|tail| tail.get(..count))
        .ok_or_else(|| DriverError::RemoteFault {
            code: "short-read".into(),
            message: format!(
                "Modbus returned {} elements for offset {offset} and count {count}",
                values.len()
            ),
        })
}

async fn read_range(
    client: &SharedClient,
    unit_id: u8,
    area: Area,
    start: u16,
    count: u16,
) -> DriverResult<GroupPayload> {
    client
        .request(unit_id, move |guard| {
            Box::pin(async move {
                match area {
                    Area::Coils => {
                        flatten(guard.read_coils(start, count).await).map(GroupPayload::Bits)
                    }
                    Area::Discrete => flatten(guard.read_discrete_inputs(start, count).await)
                        .map(GroupPayload::Bits),
                    Area::Holding => flatten(guard.read_holding_registers(start, count).await)
                        .map(GroupPayload::Registers),
                    Area::Input => flatten(guard.read_input_registers(start, count).await)
                        .map(GroupPayload::Registers),
                }
            })
        })
        .await
}

enum GroupPayload {
    Bits(Vec<bool>),
    Registers(Vec<u16>),
}

fn update_from_result(
    address: TagAddress,
    result: DriverResult<TagValue>,
    ts_ms: u64,
) -> DriverUpdate {
    match result {
        Ok(value) => DriverUpdate {
            address,
            value,
            quality: Quality::Good,
            ts_ms,
        },
        Err(error) => DriverUpdate {
            address,
            value: TagValue::String(error.to_string()),
            quality: error.into_quality(),
            ts_ms,
        },
    }
}

fn build_read_groups(mut requests: Vec<SubscriptionAddress>) -> Vec<ReadGroup> {
    requests.sort_by_key(|request| {
        (
            request.parsed.unit_id,
            area_sort_key(request.parsed.area),
            request.parsed.address,
        )
    });

    let mut groups: Vec<ReadGroup> = Vec::new();
    for request in requests {
        let max_count = max_group_count(request.parsed.area);
        let request_start = request.parsed.address;
        let request_end = request_start.saturating_add(request.parsed.count);

        if let Some(group) = groups.last_mut() {
            let group_end = group.start.saturating_add(group.count);
            let merged_end = group_end.max(request_end);
            if group.unit_id == request.parsed.unit_id
                && group.area == request.parsed.area
                && request_start <= group_end
                && merged_end - group.start <= max_count
            {
                group.count = merged_end - group.start;
                group.items.push(request);
                continue;
            }
        }

        groups.push(ReadGroup {
            unit_id: request.parsed.unit_id,
            area: request.parsed.area,
            start: request_start,
            count: request.parsed.count,
            items: vec![request],
        });
    }
    groups
}

fn max_group_count(area: Area) -> u16 {
    if area.is_bit_area() { 2000 } else { 125 }
}

fn area_sort_key(area: Area) -> u8 {
    match area {
        Area::Coils => 0,
        Area::Discrete => 1,
        Area::Input => 2,
        Area::Holding => 3,
    }
}

async fn connect_client(config: &ModbusConfig) -> DriverResult<RealModbusClient> {
    let context = match &config.connection {
        Connection::Tcp { host, port } => {
            let host = host
                .strip_prefix('[')
                .and_then(|value| value.strip_suffix(']'))
                .unwrap_or(host);
            let stream =
                time::timeout(Duration::from_millis(config.connection_timeout_ms), async {
                    let addresses: Vec<_> = lookup_host((host, *port)).await?.collect();
                    if addresses.is_empty() {
                        return Err(io::Error::new(
                            io::ErrorKind::AddrNotAvailable,
                            "Modbus host resolved to no addresses",
                        ));
                    }
                    TcpStream::connect(addresses.as_slice()).await
                })
                .await
                .map_err(|_| DriverError::NotConnected)??;
            tcp::attach_slave(stream, Slave(255))
        }
        Connection::Rtu {
            device,
            baud,
            parity,
            data_bits,
            stop_bits,
        } => {
            let builder = tokio_serial::new(device, *baud)
                .parity(match parity {
                    Parity::None => tokio_serial::Parity::None,
                    Parity::Odd => tokio_serial::Parity::Odd,
                    Parity::Even => tokio_serial::Parity::Even,
                })
                .data_bits(match data_bits {
                    5 => DataBits::Five,
                    6 => DataBits::Six,
                    7 => DataBits::Seven,
                    _ => DataBits::Eight,
                })
                .stop_bits(match stop_bits {
                    StopBits::One => tokio_serial::StopBits::One,
                    StopBits::Two => tokio_serial::StopBits::Two,
                })
                .flow_control(FlowControl::None);
            let stream = tokio_serial::SerialStream::open(&builder)
                .map_err(|err| DriverError::Other(anyhow::anyhow!(err)))?;
            rtu::attach_slave(stream, Slave(1))
        }
    };

    Ok(RealModbusClient { context })
}

fn parse_address(address: &TagAddress) -> DriverResult<ModbusAddress> {
    ModbusAddress::parse(&address.raw).map_err(|err| DriverError::InvalidAddress(err.to_string()))
}

fn flatten<T>(result: ModbusRequestResult<T>) -> DriverResult<T> {
    result
        .map_err(map_transport_error)?
        .map_err(map_exception_code)
}

fn map_exception_code(exception: ExceptionCode) -> DriverError {
    match exception {
        ExceptionCode::IllegalDataAddress => DriverError::InvalidAddress(exception.to_string()),
        ExceptionCode::IllegalFunction | ExceptionCode::IllegalDataValue => {
            DriverError::UnsupportedType {
                device_type: exception.to_string(),
            }
        }
        other => DriverError::RemoteFault {
            code: format!("modbus-exception-{}", u8::from(other)),
            message: other.to_string(),
        },
    }
}

fn map_transport_error(error: tokio_modbus::Error) -> DriverError {
    match error {
        tokio_modbus::Error::Transport(error) => DriverError::Io(error),
        tokio_modbus::Error::Protocol(error) => DriverError::RemoteFault {
            code: "protocol".to_string(),
            message: error.to_string(),
        },
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use tokio::sync::oneshot;

    use super::*;
    use futures_util::StreamExt;

    #[derive(Default)]
    struct MockClient {
        hang: bool,
        hold_poll: Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>,
        reads_u16: VecDeque<ModbusRequestResult<Vec<u16>>>,
        reads_bool: VecDeque<ModbusRequestResult<Vec<bool>>>,
        writes_bool: Vec<(u16, bool)>,
        slave: Option<Slave>,
    }

    #[async_trait]
    impl ModbusClientLike for MockClient {
        async fn read_coils(
            &mut self,
            _address: u16,
            _quantity: u16,
        ) -> ModbusRequestResult<Vec<bool>> {
            if let Some((started, release)) = self.hold_poll.take() {
                started.send(()).unwrap();
                release.await.unwrap();
            }
            if self.hang {
                return std::future::pending().await;
            }
            self.reads_bool.pop_front().unwrap_or(Ok(Ok(vec![false])))
        }

        async fn read_discrete_inputs(
            &mut self,
            _address: u16,
            _quantity: u16,
        ) -> ModbusRequestResult<Vec<bool>> {
            self.reads_bool.pop_front().unwrap_or(Ok(Ok(vec![false])))
        }

        async fn read_holding_registers(
            &mut self,
            _address: u16,
            _quantity: u16,
        ) -> ModbusRequestResult<Vec<u16>> {
            self.reads_u16.pop_front().unwrap_or(Ok(Ok(vec![0])))
        }

        async fn read_input_registers(
            &mut self,
            _address: u16,
            _quantity: u16,
        ) -> ModbusRequestResult<Vec<u16>> {
            self.reads_u16.pop_front().unwrap_or(Ok(Ok(vec![0])))
        }

        async fn write_single_coil(
            &mut self,
            address: u16,
            value: bool,
        ) -> ModbusRequestResult<()> {
            if self.hang {
                return std::future::pending().await;
            }
            self.writes_bool.push((address, value));
            Ok(Ok(()))
        }

        async fn write_single_register(
            &mut self,
            _address: u16,
            _value: u16,
        ) -> ModbusRequestResult<()> {
            Ok(Ok(()))
        }

        async fn write_multiple_coils(
            &mut self,
            address: u16,
            values: Vec<bool>,
        ) -> ModbusRequestResult<()> {
            for (offset, value) in values.into_iter().enumerate() {
                self.writes_bool.push((address + offset as u16, value));
            }
            Ok(Ok(()))
        }

        async fn write_multiple_registers(
            &mut self,
            _address: u16,
            _values: Vec<u16>,
        ) -> ModbusRequestResult<()> {
            Ok(Ok(()))
        }

        fn set_slave(&mut self, slave: Slave) {
            self.slave = Some(slave);
        }
    }

    #[tokio::test]
    async fn tcp_hostname_reaches_loopback() {
        let (listener, endpoint) = sim_modbus::bind_ephemeral().await.unwrap();
        let mut driver = ModbusDriver::new();
        driver
            .connect(serde_json::json!({
                "transport":"tcp", "host":"localhost", "port":endpoint.port()
            }))
            .await
            .unwrap();
        assert!(listener.accept().await.unwrap().1.ip().is_loopback());
    }

    #[tokio::test]
    async fn short_group_payload_preserves_complete_items() {
        for paths in [
            ["1/coils/1", "1/coils/2"],
            ["1/holding/1:u16", "1/holding/2:u16"],
        ] {
            let driver =
                ModbusDriver::with_client(Box::<MockClient>::default(), ModbusConfig::default());
            let mut stream = driver
                .subscribe(paths.map(TagAddress::new).to_vec())
                .await
                .unwrap();
            assert_eq!(stream.next().await.unwrap().quality, Quality::Good);
            assert_eq!(stream.next().await.unwrap().quality, Quality::Bad);
        }
    }

    fn hanging_driver() -> ModbusDriver {
        let config = ModbusConfig::from_value(serde_json::json!({
            "transport":"tcp", "host":"127.0.0.1", "request_timeout_ms":50
        }))
        .unwrap();
        ModbusDriver::with_client(
            Box::new(MockClient {
                hang: true,
                ..Default::default()
            }),
            config,
        )
    }

    #[tokio::test(start_paused = true)]
    async fn suspended_subscription_does_not_block_direct_read_or_write() {
        check_in_flight_poll(false).await;
    }

    #[tokio::test(start_paused = true)]
    async fn dropping_subscription_finishes_only_the_in_flight_exchange() {
        check_in_flight_poll(true).await;
    }

    async fn check_in_flight_poll(drop_stream: bool) {
        let (started, mut polling) = oneshot::channel();
        let (release, held) = oneshot::channel();
        let client = MockClient {
            hold_poll: Some((started, held)),
            reads_bool: VecDeque::from([
                Ok(Ok(vec![true])),
                Ok(Ok(vec![false])),
                Ok(Ok(vec![true])),
            ]),
            ..Default::default()
        };
        let driver = ModbusDriver::with_client(Box::new(client), ModbusConfig::default());
        let address = TagAddress::new("1/coils/1");
        let mut updates = driver
            .subscribe(vec![address.clone(), TagAddress::new("1/coils/10")])
            .await
            .unwrap();
        tokio::select! {
            result = &mut polling => result.unwrap(),
            update = updates.next() => panic!("poll finished before release: {update:?}"),
        }
        let read = driver.read(&address);
        tokio::pin!(read);
        assert!(futures_util::poll!(&mut read).is_pending());
        let mut updates = (!drop_stream).then_some(updates);
        release.send(()).unwrap();
        assert_eq!(read.await.unwrap(), TagValue::Bool(false));
        driver.write(&address, TagValue::Bool(true)).await.unwrap();
        if let Some(updates) = &mut updates {
            assert_eq!(updates.next().await.unwrap().value, TagValue::Bool(true));
        } else {
            // Dropping the batch must leave the next group's reply untouched.
            assert_eq!(driver.read(&address).await.unwrap(), TagValue::Bool(true));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn timed_out_poll_ends_stream_for_gateway_reconnect() {
        let driver = hanging_driver();
        let mut updates = driver
            .subscribe(vec![TagAddress::new("1/coils/1")])
            .await
            .unwrap();
        let started = time::Instant::now();
        assert!(
            time::timeout(Duration::from_millis(51), updates.next())
                .await
                .unwrap()
                .is_none()
        );
        assert!(started.elapsed() >= Duration::from_millis(50));
    }

    #[tokio::test(start_paused = true)]
    async fn timed_out_requests_discard_the_connection() {
        for write in [false, true] {
            let driver = hanging_driver();
            let address = TagAddress::new("1/coils/1");
            let result = time::timeout(Duration::from_millis(51), async {
                if write {
                    driver.write(&address, TagValue::Bool(true)).await
                } else {
                    driver.read(&address).await.map(drop)
                }
            })
            .await
            .unwrap();
            assert_eq!(result.unwrap_err().into_quality(), Quality::Bad);
            assert!(matches!(
                driver.read(&address).await,
                Err(DriverError::NotConnected)
            ));
        }
    }

    #[tokio::test]
    async fn read_holding_register_maps_to_value() {
        let mut mock = MockClient::default();
        mock.reads_u16.push_back(Ok(Ok(vec![0x4148, 0x0000])));
        let driver = ModbusDriver::with_client(Box::new(mock), ModbusConfig::default());

        let value = driver
            .read(&TagAddress::new("1/holding/100:2:f32"))
            .await
            .unwrap();

        assert_eq!(value, TagValue::Real(12.5));
    }

    #[tokio::test]
    async fn write_coil_uses_bit_write_path() {
        let mock = MockClient::default();
        let driver = ModbusDriver::with_client(Box::new(mock), ModbusConfig::default());

        driver
            .write(&TagAddress::new("1/coils/7"), TagValue::Bool(true))
            .await
            .unwrap();
    }

    #[test]
    fn maps_illegal_data_address_to_invalid_address() {
        let error = map_exception_code(ExceptionCode::IllegalDataAddress);
        assert!(matches!(error, DriverError::InvalidAddress(_)));
    }

    #[test]
    fn groups_overlapping_and_adjacent_subscription_reads() {
        let groups = build_read_groups(vec![
            subscription_address("1/holding/100:2:f32"),
            subscription_address("1/holding/102:u16"),
            subscription_address("1/holding/101:2:u32"),
            subscription_address("2/holding/100:u16"),
        ]);

        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].unit_id, 1);
        assert_eq!(groups[0].start, 100);
        assert_eq!(groups[0].count, 3);
        assert_eq!(groups[0].items.len(), 3);
        assert_eq!(groups[1].unit_id, 2);
    }

    fn subscription_address(raw: &str) -> SubscriptionAddress {
        SubscriptionAddress {
            raw: TagAddress::new(raw),
            parsed: ModbusAddress::parse(raw).unwrap(),
        }
    }

    #[tokio::test]
    async fn invalid_register_is_local_but_socket_error_ends_stream() {
        let mut mock = MockClient::default();
        mock.reads_bool
            .push_back(Ok(Err(ExceptionCode::IllegalDataAddress)));
        mock.reads_bool.push_back(Ok(Ok(vec![true])));
        let driver = ModbusDriver::with_client(Box::new(mock), ModbusConfig::default());
        let mut stream = driver
            .subscribe(vec![
                TagAddress::new("bad"),
                TagAddress::new("1/coils/2"),
                TagAddress::new("1/coils/10"),
            ])
            .await
            .unwrap();
        for quality in [Quality::Bad, Quality::Bad, Quality::Good] {
            assert_eq!(
                futures_util::StreamExt::next(&mut stream)
                    .await
                    .unwrap()
                    .quality,
                quality
            );
        }
        let mut mock = MockClient::default();
        mock.reads_bool
            .push_back(Err(tokio_modbus::Error::Transport(
                std::io::ErrorKind::BrokenPipe.into(),
            )));
        let driver = ModbusDriver::with_client(Box::new(mock), ModbusConfig::default());
        let mut stream = driver
            .subscribe(vec![TagAddress::new("1/coils/2")])
            .await
            .unwrap();
        assert!(futures_util::StreamExt::next(&mut stream).await.is_none());
    }
}
