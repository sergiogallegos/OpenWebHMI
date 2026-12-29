#![cfg(feature = "sim-tests")]

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use futures_util::{StreamExt, poll};
use openwebhmi_driver_api::{Driver, TagAddress};
use openwebhmi_driver_rockwell::RockwellDriver;
use openwebhmi_protocol::{Quality, TagValue};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, copy_bidirectional};
use tokio::net::TcpStream;
use tokio::process::{Child, Command};
use tokio::sync::oneshot;
use tokio::time::{sleep, timeout};

#[tokio::test]
#[ignore = "requires an isolated bench with the selected synthetic kit loaded"]
async fn training_kit_read_only_sample() {
    let host = std::env::var("OPENWEBHMI_KIT_BENCH_HOST").unwrap();
    let kit = std::env::var("OPENWEBHMI_KIT_BENCH_PROJECT").unwrap();
    let names = match kit.as_str() {
        "mesa-compute" => [
            "MC01_Site_ItPower",
            "MC01_FWS_P01_Trip",
            "MC01_FWS_P03_RunProof",
        ],
        "arroyo-link" => ["K6_ORG_Sequence", "K6_BST_Sequence", "K6_RCV_Sequence"],
        _ => panic!("select mesa-compute or arroyo-link"),
    };
    let mut driver = RockwellDriver::new();
    driver
        .connect(serde_json::json!({"host":host,"slot":0}))
        .await
        .unwrap();
    let mut count = 0;
    for name in names {
        let result = timeout(Duration::from_secs(5), driver.read(&TagAddress::new(name))).await;
        eprintln!("{name}: {result:?}");
        if let Ok(Ok(value)) = result {
            let correct = match name {
                "MC01_Site_ItPower" => matches!(value, TagValue::Real(_)),
                "MC01_FWS_P01_Trip" | "MC01_FWS_P03_RunProof" => matches!(value, TagValue::Bool(_)),
                _ => matches!(value, TagValue::Int(_)),
            };
            count += usize::from(correct);
        }
    }
    driver.disconnect().await.unwrap();
    assert_eq!(count, names.len(), "{kit} typed read coverage");
}

#[tokio::test]
#[ignore = "requires an isolated Automated Cell 1 bench with the 18 read-only tags"]
async fn automated_cell_mixed_reads_have_good_quality() {
    let host = std::env::var("OPENWEBHMI_CELL_BENCH_HOST").unwrap();
    let mut driver = RockwellDriver::new();
    driver
        .connect(
            serde_json::json!({"host": host, "poll_rate_ms": 500, "max_operations_per_packet": 4}),
        )
        .await
        .unwrap();
    let mut expected: std::collections::BTreeSet<_> =
        include_str!("../../../examples/projects/automated-cell-1/rockwell-tags.csv")
            .lines()
            .skip(1)
            .map(|line| line.split(',').nth(1).unwrap())
            .collect();
    assert_eq!(expected.len(), 18);
    let addresses = expected.iter().map(|name| TagAddress::new(*name)).collect();
    let mut updates = driver.subscribe(addresses).await.unwrap();
    timeout(Duration::from_secs(15), async {
        while !expected.is_empty() {
            let update = updates.next().await.unwrap();
            assert_eq!(update.quality, Quality::Good, "{update:?}");
            expected.remove(update.address.raw.as_str());
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn sim_reads_writes_and_subscribes() {
    if std::env::var("OPENWEBHMI_SIM_RUNNING").ok().as_deref() != Some("1") {
        eprintln!("skipping sim test; set OPENWEBHMI_SIM_RUNNING=1");
        return;
    }

    let (mut sim, port) = spawn_sim(0).await;

    let result = async {
        let mut driver = RockwellDriver::new();
        driver.connect(config(port)).await.unwrap();

        let first = read_counter(&driver).await;
        sleep(Duration::from_millis(200)).await;
        let second = read_counter(&driver).await;
        assert!(second > first, "counter should increment across reads");

        driver
            .write(&TagAddress::new("Setpoint"), TagValue::Real(42.5))
            .await
            .unwrap();
        assert_eq!(
            driver.read(&TagAddress::new("Setpoint")).await.unwrap(),
            TagValue::Real(42.5)
        );

        let mut stream = driver
            .subscribe(vec![
                TagAddress::new("Pressure"),
                TagAddress::new("Heartbeat"),
            ])
            .await
            .unwrap();
        let mut good_updates = 0;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        while good_updates < 3 && tokio::time::Instant::now() < deadline {
            if timeout(Duration::from_millis(750), stream.next())
                .await
                .unwrap()
                .unwrap()
                .quality
                == Quality::Good
            {
                good_updates += 1;
            }
        }
        assert!(
            good_updates >= 3,
            "expected at least 3 good subscription updates"
        );

        let _ = sim.kill().await;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        let mut saw_bad = false;
        while tokio::time::Instant::now() < deadline {
            let update = timeout(Duration::from_millis(750), stream.next())
                .await
                .expect("read failure should produce updates")
                .expect("stream should stay open");
            if update.quality == Quality::Bad {
                saw_bad = true;
                break;
            }
        }
        assert!(saw_bad, "expected a Bad update after simulator shutdown");

        (sim, _) = spawn_sim(port).await;
        driver.disconnect().await.unwrap();
        driver
            .connect(config(port))
            .await
            .expect("driver should reconnect after simulator restart");
        let mut restored = driver
            .subscribe(vec![TagAddress::new("Pressure")])
            .await
            .expect("subscription should restart after reconnect");
        let restored_update = timeout(Duration::from_secs(5), restored.next())
            .await
            .expect("good update should return after restart")
            .expect("restored stream should stay open");
        assert_eq!(restored_update.quality, Quality::Good);

        Ok::<(), Box<dyn std::error::Error>>(())
    }
    .await;

    let _ = sim.kill().await;
    result.unwrap();
}

#[tokio::test]
async fn direct_read_waits_for_in_flight_subscription_reply() {
    if std::env::var("OPENWEBHMI_SIM_RUNNING").as_deref() != Ok("1") {
        eprintln!("skipping sim test; set OPENWEBHMI_SIM_RUNNING=1");
        return;
    }

    let (mut simulator, port) = spawn_sim(0).await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_port = listener.local_addr().unwrap().port();
    let (arm, mut armed) = oneshot::channel();
    let (held, waiting) = oneshot::channel();
    let (release, released) = oneshot::channel();
    let proxy = tokio::spawn(async move {
        let (mut driver, _) = listener.accept().await.unwrap();
        let mut upstream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        // Registration and packet-size negotiation finish before the caller arms the gate.
        loop {
            upstream
                .write_all(&read_frame(&mut driver).await)
                .await
                .unwrap();
            let reply = read_frame(&mut upstream).await;
            if armed.try_recv().is_ok() {
                held.send(()).unwrap();
                released.await.unwrap();
                driver.write_all(&reply).await.unwrap();
                break;
            }
            driver.write_all(&reply).await.unwrap();
        }
        let _ = copy_bidirectional(&mut driver, &mut upstream).await;
    });

    let mut driver = RockwellDriver::new();
    driver.connect(config(proxy_port)).await.unwrap();
    arm.send(()).unwrap();
    let mut subscription = driver
        .subscribe(vec![
            TagAddress::new("Pressure"),
            TagAddress::new("Heartbeat"),
        ])
        .await
        .unwrap();
    waiting.await.unwrap();
    let address = TagAddress::new("Setpoint");
    let mut read = driver.read(&address);
    let first = poll!(&mut read);
    release.send(()).unwrap();
    assert!(
        first.is_pending(),
        "read bypassed the active poll: {first:?}"
    );
    assert_eq!(read.await.unwrap(), TagValue::Real(0.0));
    assert_eq!(subscription.next().await.unwrap().quality, Quality::Good);
    proxy.abort();
    assert!(proxy.await.unwrap_err().is_cancelled());
    simulator.kill().await.unwrap();
}

async fn read_frame(stream: &mut TcpStream) -> Vec<u8> {
    let mut frame = vec![0; 24];
    stream.read_exact(&mut frame).await.unwrap();
    let length = u16::from_le_bytes([frame[2], frame[3]]);
    frame.resize(24 + usize::from(length), 0);
    stream.read_exact(&mut frame[24..]).await.unwrap();
    frame
}

fn config(port: u16) -> serde_json::Value {
    serde_json::json!({
        "host": format!("127.0.0.1:{port}"),
        "slot": 0,
        "poll_rate_ms": 100,
        "connection_timeout_ms": 1000
    })
}

async fn read_counter(driver: &RockwellDriver) -> i64 {
    match driver.read(&TagAddress::new("Counter")).await.unwrap() {
        TagValue::Int(value) => value,
        other => panic!("expected Counter int, got {other:?}"),
    }
}

async fn spawn_sim(port: u16) -> (Child, u16) {
    let mut command = if let Some(exe) = sim_binary_path() {
        Command::new(exe)
    } else {
        let mut command = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
        command.args(["run", "-p", "sim-rockwell", "--quiet", "--"]);
        command
    };

    command
        .arg("--bind")
        .arg("127.0.0.1")
        .arg("--port")
        .arg(port.to_string())
        .arg("--config")
        .arg("does-not-exist.toml")
        .kill_on_drop(true)
        .stderr(Stdio::null());

    let mut simulator = command
        .env("RUST_LOG", "info")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut logs = BufReader::new(simulator.stdout.take().unwrap()).lines();
    let listening = timeout(Duration::from_secs(5), logs.next_line())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let port = listening
        .split_once("127.0.0.1:")
        .unwrap()
        .1
        .split(|character: char| !character.is_ascii_digit())
        .next()
        .unwrap()
        .parse::<u16>()
        .unwrap();
    (simulator, port)
}

fn sim_binary_path() -> Option<PathBuf> {
    // Cargo can place integration binaries under deps/ or build/<crate>/<hash>/out/.
    let test = std::env::current_exe().ok()?;
    let directory = test.parent()?;
    let profile = directory
        .ancestors()
        .find(|path| {
            matches!(
                path.file_name().and_then(|name| name.to_str()),
                Some("deps" | "build")
            )
        })
        .and_then(|path| path.parent())
        .unwrap_or(directory);
    let binary = profile.join(format!("sim-rockwell{}", std::env::consts::EXE_SUFFIX));
    binary.is_file().then_some(binary)
}
