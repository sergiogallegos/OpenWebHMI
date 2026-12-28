use std::time::Duration;

use openwebhmi_project_store::{ScriptConfig, ScriptTriggerConfig};
use openwebhmi_protocol::{Quality, TagPath, TagValue};
use openwebhmi_scripting::worker::WorkerProc;
use openwebhmi_scripting::{
    MemorySink, ScriptEvent, ScriptHost, ScriptHostOptions, ScriptStatus, TagWriteError,
    TagWriteSink,
};
use openwebhmi_tag_engine::TagStore;
use tempfile::TempDir;
use tokio::time::{Instant, sleep, timeout};

fn write_script(dir: &TempDir, name: &str, source: &str) -> std::path::PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, source).expect("write script");
    path
}

fn script_config(path: std::path::PathBuf, timeout_ms: Option<u64>) -> ScriptConfig {
    ScriptConfig {
        id: "derived-setpoint".to_string(),
        path: path.to_string_lossy().into_owned(),
        enabled: true,
        triggers: vec![ScriptTriggerConfig::OnTagChange {
            path: "rockwell-1/Pressure".to_string(),
        }],
        handler_timeout_ms: timeout_ms,
    }
}

async fn wait_ready(events: &mut tokio::sync::broadcast::Receiver<ScriptEvent>) {
    timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(ScriptEvent::Status {
                status: ScriptStatus::Ready,
                ..
            }) = events.recv().await
            {
                return;
            }
        }
    })
    .await
    .expect("worker should become ready");
}

async fn wait_tag(store: &TagStore, path: &str, expected: TagValue) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(snapshot) = store.get(path)
            && snapshot.value == expected
        {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {path}");
        sleep(Duration::from_millis(25)).await;
    }
}

#[tokio::test]
async fn local_worker_does_not_inherit_gateway_secrets() {
    // Pass test credentials to a separate process so other tests never see them.
    if std::env::var_os("OPENWEBHMI_TEST_WORKER_PARENT").is_none() {
        let status = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "local_worker_does_not_inherit_gateway_secrets"])
            .env("OPENWEBHMI_TEST_WORKER_PARENT", "1")
            .env("OPENWEBHMI_AUDIT_HMAC_KEY", "test-audit-secret")
            .env("OPENWEBHMI_JWT_SECRET", "test-jwt-secret")
            .status()
            .await
            .unwrap();
        assert!(status.success());
        return;
    }
    let dir = TempDir::new().unwrap();
    let script = write_script(
        &dir,
        "check_credentials.py",
        r#"
import os
assert "OPENWEBHMI_AUDIT_HMAC_KEY" not in os.environ
assert "OPENWEBHMI_JWT_SECRET" not in os.environ
"#,
    );
    let mut worker = WorkerProc::spawn("check-credentials", script)
        .await
        .unwrap();
    worker.kill().await.unwrap();
}

#[tokio::test]
async fn tag_change_script_writes_derived_tag() {
    let dir = TempDir::new().unwrap();
    let script = write_script(
        &dir,
        "derived.py",
        r#"
import system

@system.on_tag_change("rockwell-1/Pressure")
def pressure_changed(tag):
    value = tag["value"]["value"]
    if value > 100:
        system.tag.write("rockwell-1/Setpoint", value * 0.5)
"#,
    );
    let store = TagStore::new();
    let host = ScriptHost::spawn(
        "phase1-demo",
        store.clone(),
        std::sync::Arc::new(MemorySink::new(store.clone())),
        vec![script_config(script, None)],
        ScriptHostOptions::default(),
    );
    let mut events = host.subscribe_events();
    wait_ready(&mut events).await;

    store.publish("rockwell-1/Pressure", TagValue::Real(120.0), Quality::Good);
    wait_tag(&store, "rockwell-1/Setpoint", TagValue::Real(60.0)).await;

    host.shutdown().await;
}

#[tokio::test]
async fn worker_crash_mid_handler_respawns_and_next_trigger_runs() {
    let dir = TempDir::new().unwrap();
    let flag = dir.path().join("crashed.once");
    let script = write_script(
        &dir,
        "crashy.py",
        &format!(
            r#"
import os
import system

FLAG = {flag:?}

@system.on_tag_change("rockwell-1/Pressure")
def pressure_changed(tag):
    if not os.path.exists(FLAG):
        open(FLAG, "w", encoding="utf-8").close()
        os._exit(7)
    system.tag.write("rockwell-1/Setpoint", tag["value"]["value"] * 0.5)
"#,
            flag = flag.to_string_lossy()
        ),
    );
    let store = TagStore::new();
    let host = ScriptHost::spawn(
        "phase1-demo",
        store.clone(),
        std::sync::Arc::new(MemorySink::new(store.clone())),
        vec![script_config(script, None)],
        ScriptHostOptions::default(),
    );
    let mut events = host.subscribe_events();
    wait_ready(&mut events).await;

    store.publish("rockwell-1/Pressure", TagValue::Real(120.0), Quality::Good);
    wait_ready(&mut events).await;
    store.publish("rockwell-1/Pressure", TagValue::Real(122.0), Quality::Good);

    wait_tag(&store, "rockwell-1/Setpoint", TagValue::Real(61.0)).await;
    host.shutdown().await;
}

#[tokio::test]
async fn handler_timeout_restarts_worker_and_next_trigger_runs() {
    let dir = TempDir::new().unwrap();
    let script = write_script(
        &dir,
        "slow.py",
        r#"
import time
import system

@system.on_tag_change("rockwell-1/Pressure")
def pressure_changed(tag):
    value = tag["value"]["value"]
    if value == 1:
        time.sleep(10)
    else:
        system.tag.write("rockwell-1/Setpoint", value)
"#,
    );
    let store = TagStore::new();
    let host = ScriptHost::spawn(
        "phase1-demo",
        store.clone(),
        std::sync::Arc::new(MemorySink::new(store.clone())),
        vec![script_config(script, Some(100))],
        ScriptHostOptions {
            handler_timeout: Duration::from_millis(100),
            ..ScriptHostOptions::default()
        },
    );
    let mut events = host.subscribe_events();
    wait_ready(&mut events).await;

    store.publish("rockwell-1/Pressure", TagValue::Int(1), Quality::Good);
    timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(ScriptEvent::Error { message, .. }) = events.recv().await
                && message.contains("timed out")
            {
                return;
            }
        }
    })
    .await
    .expect("timeout error should be emitted");
    wait_ready(&mut events).await;

    store.publish("rockwell-1/Pressure", TagValue::Int(2), Quality::Good);
    wait_tag(&store, "rockwell-1/Setpoint", TagValue::Int(2)).await;
    host.shutdown().await;
}

#[tokio::test]
async fn util_log_emits_script_event() {
    let dir = TempDir::new().unwrap();
    let script = write_script(
        &dir,
        "log.py",
        r#"
import system

@system.on_tag_change("rockwell-1/Pressure")
def pressure_changed(tag):
    system.util.log("pressure changed")
"#,
    );
    let store = TagStore::new();
    let host = ScriptHost::spawn(
        "phase1-demo",
        store.clone(),
        std::sync::Arc::new(MemorySink::new(store.clone())),
        vec![script_config(script, None)],
        ScriptHostOptions::default(),
    );
    let mut events = host.subscribe_events();
    wait_ready(&mut events).await;

    store.publish("rockwell-1/Pressure", TagValue::Real(5.0), Quality::Good);
    timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(ScriptEvent::Log {
                project_id,
                script_id,
                message,
            }) = events.recv().await
            {
                assert_eq!(project_id, "phase1-demo");
                assert_eq!(script_id, "derived-setpoint");
                assert_eq!(message, "pressure changed");
                return;
            }
        }
    })
    .await
    .expect("system.util.log should emit an event");
    host.shutdown().await;
}

#[tokio::test]
async fn python_rpc_bridge_correlates_concurrent_calls() {
    let dir = TempDir::new().unwrap();
    let script = write_script(
        &dir,
        "concurrent.py",
        r#"
import threading
import system

@system.on_tag_change("rockwell-1/Pressure")
def pressure_changed(tag):
    results = []

    def read_time():
        results.append(system.util.now())

    threads = [threading.Thread(target=read_time) for _ in range(4)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()

    system.tag.write("rockwell-1/Setpoint", len(results))
"#,
    );
    let store = TagStore::new();
    let host = ScriptHost::spawn(
        "phase1-demo",
        store.clone(),
        std::sync::Arc::new(MemorySink::new(store.clone())),
        vec![script_config(script, None)],
        ScriptHostOptions::default(),
    );
    let mut events = host.subscribe_events();
    wait_ready(&mut events).await;

    store.publish("rockwell-1/Pressure", TagValue::Real(5.0), Quality::Good);
    wait_tag(&store, "rockwell-1/Setpoint", TagValue::Int(4)).await;
    host.shutdown().await;
}

#[derive(Default)]
struct RecordingSink {
    writes: std::sync::Mutex<Vec<(String, TagValue)>>,
}

impl RecordingSink {
    fn writes(&self) -> Vec<(String, TagValue)> {
        self.writes.lock().unwrap().clone()
    }
}

impl TagWriteSink for RecordingSink {
    fn enqueue(&self, path: &TagPath, value: TagValue) -> Result<(), TagWriteError> {
        self.writes.lock().unwrap().push((path.to_string(), value));
        Ok(())
    }
}

#[tokio::test]
async fn tag_write_routes_to_driver_sink() {
    let dir = TempDir::new().unwrap();
    let script = write_script(
        &dir,
        "route.py",
        r#"
import system

@system.on_tag_change("rockwell-1/Pressure")
def pressure_changed(tag):
    system.tag.write("rockwell-1/Setpoint", 60.0)
"#,
    );
    let store = TagStore::new();
    let sink = std::sync::Arc::new(RecordingSink::default());
    let host = ScriptHost::spawn(
        "phase1-demo",
        store.clone(),
        sink.clone(),
        vec![script_config(script, None)],
        ScriptHostOptions::default(),
    );
    let mut events = host.subscribe_events();
    wait_ready(&mut events).await;

    store.publish("rockwell-1/Pressure", TagValue::Real(120.0), Quality::Good);
    timeout(Duration::from_secs(5), async {
        loop {
            if sink.writes() == vec![("rockwell-1/Setpoint".to_string(), TagValue::Real(60.0))] {
                return;
            }
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("script write should reach sink");
    assert!(
        store.get("rockwell-1/Setpoint").is_none(),
        "recording sink must not publish to cache"
    );
    host.shutdown().await;
}

struct BusySink {
    memory: MemorySink,
}

impl TagWriteSink for BusySink {
    fn enqueue(&self, path: &TagPath, value: TagValue) -> Result<(), TagWriteError> {
        if path.as_str() == "rockwell-1/Setpoint" {
            return Err(TagWriteError::Busy(path.to_string()));
        }
        self.memory.enqueue(path, value)
    }
}

#[tokio::test]
async fn tag_write_busy_propagates_error_to_python() {
    let dir = TempDir::new().unwrap();
    let script = write_script(
        &dir,
        "busy.py",
        r#"
import system

@system.on_tag_change("rockwell-1/Pressure")
def pressure_changed(tag):
    try:
        system.tag.write("rockwell-1/Setpoint", 60.0)
    except RuntimeError as err:
        system.tag.write("mem/write_error", str(err))
"#,
    );
    let store = TagStore::new();
    let host = ScriptHost::spawn(
        "phase1-demo",
        store.clone(),
        std::sync::Arc::new(BusySink {
            memory: MemorySink::new(store.clone()),
        }),
        vec![script_config(script, None)],
        ScriptHostOptions::default(),
    );
    let mut events = host.subscribe_events();
    wait_ready(&mut events).await;

    store.publish("rockwell-1/Pressure", TagValue::Real(120.0), Quality::Good);
    wait_tag(
        &store,
        "mem/write_error",
        TagValue::String("driver write queue full for 'rockwell-1/Setpoint'".to_string()),
    )
    .await;
    host.shutdown().await;
}

#[tokio::test]
async fn tag_change_and_read_preserve_quality_and_driver_time_through_recovery() {
    let dir = TempDir::new().unwrap();
    let script = write_script(
        &dir,
        "observations.py",
        r#"
import json
import system

@system.on_tag_change("rockwell-1/Pressure")
def pressure_changed(event):
    current = system.tag.read(event["tag_path"])
    system.util.log(json.dumps([event, current]))
"#,
    );
    let store = TagStore::new();
    let host = ScriptHost::spawn(
        "station",
        store.clone(),
        std::sync::Arc::new(MemorySink::new(store.clone())),
        vec![script_config(script, None)],
        ScriptHostOptions::default(),
    );
    let mut events = host.subscribe_events();
    wait_ready(&mut events).await;
    let path = "rockwell-1/Pressure";
    for (quality, driver_time) in [
        (Quality::Good, Some(100)),
        (Quality::Stale, Some(100)),
        (Quality::Bad, Some(100)),
        (Quality::Good, Some(99)),
        (Quality::Good, None),
    ] {
        if quality != Quality::Good {
            store.invalidate(path, quality, "unavailable");
        } else if let Some(time) = driver_time {
            store.publish_driver(path, TagValue::Int(0), quality, time);
        } else {
            store.publish(path, TagValue::Int(0), quality);
        }
        let snapshot = store.get(path).unwrap();
        let event = timeout(Duration::from_secs(5), events.recv())
            .await
            .unwrap()
            .unwrap();
        let ScriptEvent::Log { message, .. } = event else {
            panic!("expected script observations, got {event:?}");
        };
        let [trigger, read]: [serde_json::Value; 2] = serde_json::from_str(&message).unwrap();
        assert_eq!(trigger["tag_path"], path);
        assert_eq!(read["path"], path);
        for sample in [trigger, read] {
            assert_eq!(sample["quality"], serde_json::json!(quality));
            assert_eq!(sample["value"], serde_json::json!(TagValue::Int(0)));
            assert_eq!(sample["ts_ms"], snapshot.ts);
            if let Some(time) = driver_time {
                assert_eq!(sample["driver_ts_ms"], time);
            } else {
                assert!(sample.get("driver_ts_ms").is_none());
            }
        }
    }
    host.shutdown().await;
}

#[tokio::test]
async fn typed_pressure_handler_reports_quality_and_rejects_wrong_values() {
    let dir = TempDir::new().unwrap();
    let script = write_script(&dir, "pressure.py", include_str!("../examples/pressure.py"));
    let config = ScriptConfig {
        id: "pressure".into(),
        triggers: vec![ScriptTriggerConfig::OnTagChange {
            path: "header/pressure".into(),
        }],
        ..script_config(script, None)
    };
    let store = TagStore::new();
    let host = ScriptHost::spawn(
        "transfer",
        store.clone(),
        std::sync::Arc::new(MemorySink::new(store.clone())),
        vec![config],
        ScriptHostOptions::default(),
    );
    let mut events = host.subscribe_events();
    wait_ready(&mut events).await;
    for (quality, value, expected) in [
        (
            Quality::Good,
            TagValue::Real(260.0),
            "Header pressure 260.0 kPa",
        ),
        (
            Quality::Stale,
            TagValue::Real(260.0),
            "Pressure unavailable (stale)",
        ),
        (
            Quality::Uncertain,
            TagValue::Real(260.0),
            "Pressure unavailable (uncertain)",
        ),
        (
            Quality::Bad,
            TagValue::Real(260.0),
            "Pressure unavailable (bad)",
        ),
        (
            Quality::Good,
            TagValue::Bool(true),
            "Pressure type mismatch",
        ),
    ] {
        store.publish("header/pressure", value, quality);
        loop {
            match timeout(Duration::from_secs(5), events.recv())
                .await
                .unwrap()
                .unwrap()
            {
                ScriptEvent::Log { message, .. } => {
                    assert_eq!(message, expected);
                    break;
                }
                ScriptEvent::Error { .. } => panic!("Pressure handler failed"),
                _ => {}
            }
        }
    }
    host.shutdown().await;
}
