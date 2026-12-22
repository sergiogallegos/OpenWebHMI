//! Cell 1 assembly cycle shared by the loopback simulators.

pub struct Snapshot {
    pub flags: [bool; 25],
    pub numbers: [u32; 12],
    pub readings: [f32; 8],
    pub labels: [String; 8],
}

pub fn snapshot(ticks: u32) -> Snapshot {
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
    let flags = [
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
    ];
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

    let message = if cleared {
        alarm
    } else if fault {
        "Check alarm cause"
    } else {
        operation
    };
    Snapshot {
        flags,
        numbers,
        readings,
        labels: [
            if fault { "Faulted" } else { "Running" }.into(),
            message.into(),
            alarm.into(),
            clock,
            part,
            result.into(),
            operation.into(),
            "Auto".into(),
        ],
    }
}
