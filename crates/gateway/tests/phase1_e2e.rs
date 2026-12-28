#![cfg(feature = "sim-tests")]

use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use openwebhmi_audit_log::{AuditEvent, AuditLog, AuditQuery};
use openwebhmi_auth::{Role, SessionManager, UserStore};
use openwebhmi_gateway::{project, server, sim_provider};
use openwebhmi_project_store::ProjectStore;
use openwebhmi_protocol::{ClientMessage, Quality, ServerMessage, TagPath, TagValue};
use openwebhmi_protocol::{CommandOutcome, CommandRequest, CommandWatch, SetpointRequest};
use openwebhmi_tag_engine::TagStore;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

#[tokio::test]
async fn modbus_freshness_is_visible_across_resubscription_and_recovery() {
    let (listener, endpoint) = sim_modbus::bind_ephemeral().await.unwrap();
    let device = sim_modbus::default_state();
    let simulator = tokio::spawn(sim_modbus::serve(listener, device.clone()));
    // Deliberately leave a quiet interval on an open connection between two real polls.
    let project = serde_json::from_value(serde_json::json!({
        "id":"freshness","name":"Freshness","version":1,"schema_version":1,"views":[],
        "drivers":[{"id":"mb","type":"modbus","config":{
            "host":"127.0.0.1","transport":"tcp","port":endpoint.port(),
            "poll_rate_ms":60000,"freshness_timeout_ms":30000
        }}],
        "tags":[{"path":"mb/idle","driver":"mb","address":"1/coils/1"}]
    }))
    .unwrap();
    let store = TagStore::new();
    let handles = project::spawn_project(project, store.clone()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let gateway = tokio::spawn(server::serve_with_driver_handles(
        listener,
        store.clone(),
        handles,
    ));
    let sample = |message, expected| {
        let ServerMessage::TagUpdate {
            value,
            quality,
            driver_ts_ms: Some(time),
            path,
            ..
        } = message
        else {
            panic!("expected a timestamped tag update");
        };
        assert_eq!(path.as_str(), "mb/idle");
        assert_eq!(value, TagValue::Bool(false));
        assert_eq!(quality, expected);
        time
    };
    let limit = Duration::from_secs(5);
    let (mut client, _) = connect_async(&url).await.unwrap();
    subscribe(&mut client, &["mb/idle"]).await;
    let first = sample(next_message(&mut client, limit).await, Quality::Good);
    advance_scan_clock(31).await;
    assert_eq!(
        sample(next_message(&mut client, limit).await, Quality::Stale),
        first
    );
    let (mut late, _) = connect_async(&url).await.unwrap();
    subscribe(&mut late, &["mb/idle"]).await;
    assert_eq!(
        sample(next_message(&mut late, limit).await, Quality::Stale),
        first
    );
    assert_eq!(device.lock().await.read_requests(), 1);
    assert_eq!(
        store.get("system/drivers/mb/status").unwrap().value,
        TagValue::String("connected".into())
    );
    heartbeat(&mut client, limit).await;
    advance_scan_clock(30).await;
    for reader in [&mut client, &mut late] {
        sample(next_message(reader, limit).await, Quality::Good);
    }
    assert_eq!(device.lock().await.read_requests(), 2);
    gateway.abort();
    simulator.abort();
}

#[tokio::test]
async fn modbus_polling_is_shared_by_one_and_ten_websocket_readers() {
    let (listener, endpoint) = sim_modbus::bind_ephemeral().await.unwrap();
    let device = sim_modbus::default_state();
    let simulator = tokio::spawn(sim_modbus::serve(listener, device.clone()));
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("shared");
    std::fs::create_dir_all(root.join("views")).unwrap();
    let path = root.join("project.toml");
    std::fs::write(
        &path,
        format!(
            r#"
schema_version = 1
name = "Shared scan"
[[drivers]]
id = "mb"
type = "modbus"
[drivers.config]
transport = "tcp"
host = "127.0.0.1"
port = {}
poll_rate_ms = 60000
[[tags]]
path = "mb/ready"
driver = "mb"
address = "1/coils/0"
"#,
            endpoint.port()
        ),
    )
    .unwrap();
    let store = TagStore::new();
    let mut initial = store.subscribe("mb/ready");
    let handles = project::spawn_project(project::load(path).unwrap(), store.clone()).unwrap();
    let limit = Duration::from_secs(5);
    assert_eq!(
        timeout(limit, initial.recv())
            .await
            .unwrap()
            .unwrap()
            .quality,
        Quality::Good
    );
    drop(initial);
    assert_eq!(device.lock().await.read_requests(), 1);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let gateway = tokio::spawn(server::serve_with_driver_handles(listener, store, handles));
    let mut clients = Vec::new();
    let check = |sample| {
        assert!(matches!(
            sample,
            ServerMessage::TagUpdate {
                path,
                value: TagValue::Bool(true),
                quality: Quality::Good,
                ..
            } if path.as_str() == "mb/ready"
        ));
    };
    for readers in [1, 10] {
        let before = device.lock().await.read_requests();
        while clients.len() < readers {
            let (mut client, _) = connect_async(&url).await.unwrap();
            subscribe(&mut client, &["mb/ready"]).await;
            check(next_message(&mut client, limit).await);
            clients.push(client);
        }
        assert_eq!(device.lock().await.read_requests(), before);
        for scan in 1..=3 {
            // Keep every client active during the long interval between PLC reads.
            advance_scan_clock(30).await;
            for client in &mut clients {
                heartbeat(client, limit).await;
            }
            advance_scan_clock(30).await;
            for client in &mut clients {
                check(next_message(client, limit).await);
                heartbeat(client, limit).await;
            }
            assert_eq!(
                device.lock().await.read_requests() - before,
                scan,
                "{readers} readers"
            );
        }
    }
    gateway.abort();
    simulator.abort();
}

#[tokio::test]
async fn phase1_project_publishes_rockwell_tags_and_recovers() {
    if std::env::var("OPENWEBHMI_SIM_RUNNING").ok().as_deref() != Some("1") {
        eprintln!("skipping phase1 e2e; set OPENWEBHMI_SIM_RUNNING=1");
        return;
    }

    let sim_port = unused_port();
    let project_path = write_project_file(sim_port);

    let store = TagStore::new();
    tokio::spawn(sim_provider::run(store.clone()));
    let project = project::load(&project_path).unwrap();
    let driver_handles = project::spawn_project(project, store.clone()).unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gateway_addr: SocketAddr = listener.local_addr().unwrap();
    let gateway = tokio::spawn(server::serve_with_driver_handles(
        listener,
        store,
        driver_handles,
    ));

    let (mut ws, _) = connect_async(format!("ws://{gateway_addr}")).await.unwrap();
    subscribe(
        &mut ws,
        &[
            "system/drivers/rockwell-1/status",
            "rockwell-1/Pressure",
            "rockwell-1/Setpoint",
        ],
    )
    .await;

    assert_status(&mut ws, "connecting", Duration::from_secs(3)).await;

    let mut sim = spawn_sim(sim_port).await;

    assert_status(&mut ws, "connected", Duration::from_secs(8)).await;
    assert_good_pressure_updates(&mut ws, 2, Duration::from_secs(3)).await;
    write_tag(&mut ws, "rockwell-1/Setpoint", TagValue::Real(42.5)).await;
    assert_setpoint_value(&mut ws, 42.5, Duration::from_secs(3)).await;

    let _ = sim.kill().await;
    assert_status_and_pressure(
        &mut ws,
        "disconnected",
        Quality::Bad,
        Duration::from_secs(5),
    )
    .await;

    sim = spawn_sim(sim_port).await;
    assert_status_and_pressure(&mut ws, "connected", Quality::Good, Duration::from_secs(8)).await;

    let _ = sim.kill().await;
    gateway.abort();
    if let Some(dir) = project_path.parent() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

async fn write_tag(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    path: &str,
    value: TagValue,
) {
    let message = ClientMessage::TagWrite {
        path: TagPath::new(path),
        value,
    };
    ws.send(Message::Text(
        serde_json::to_string(&message).unwrap().into(),
    ))
    .await
    .unwrap();
}

async fn subscribe(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    paths: &[&str],
) {
    let message = ClientMessage::TagSubscribe {
        paths: paths.iter().map(|path| TagPath::new(*path)).collect(),
    };
    ws.send(Message::Text(
        serde_json::to_string(&message).unwrap().into(),
    ))
    .await
    .unwrap();
}

async fn assert_status(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    expected: &str,
    wait: Duration,
) {
    let deadline = tokio::time::Instant::now() + wait;
    while tokio::time::Instant::now() < deadline {
        if let ServerMessage::TagUpdate { path, value, .. } =
            next_message(ws, Duration::from_millis(750)).await
            && path.as_str() == "system/drivers/rockwell-1/status"
            && matches!(value, openwebhmi_protocol::TagValue::String(value) if value == expected)
        {
            return;
        }
    }
    panic!("status did not reach {expected}");
}

async fn assert_good_pressure_updates(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    count: usize,
    wait: Duration,
) {
    let deadline = tokio::time::Instant::now() + wait;
    let mut seen = 0;
    while seen < count && tokio::time::Instant::now() < deadline {
        if is_pressure_quality(
            next_message(ws, Duration::from_millis(750)).await,
            Quality::Good,
        ) {
            seen += 1;
        }
    }
    assert!(seen >= count, "expected {count} good pressure updates");
}

async fn assert_setpoint_value(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    expected: f64,
    wait: Duration,
) {
    let deadline = tokio::time::Instant::now() + wait;
    while tokio::time::Instant::now() < deadline {
        match next_message(ws, Duration::from_millis(750)).await {
            ServerMessage::Error { code, message } if code == "protocol.parse" => {
                panic!("tag.write parsed as invalid protocol: {message}");
            }
            ServerMessage::TagUpdate {
                path,
                value: TagValue::Real(value),
                quality: Quality::Good,
                ..
            } if path.as_str() == "rockwell-1/Setpoint" && (value - expected).abs() < 0.001 => {
                return;
            }
            _ => {}
        }
    }
    panic!("setpoint did not update to {expected}");
}

async fn assert_status_and_pressure(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    expected_status: &str,
    expected_quality: Quality,
    wait: Duration,
) {
    let deadline = tokio::time::Instant::now() + wait;
    let mut saw_status = false;
    let mut saw_pressure = false;
    while tokio::time::Instant::now() < deadline {
        let message = next_message(ws, Duration::from_millis(750)).await;
        match &message {
            ServerMessage::TagUpdate { path, value, .. }
                if path.as_str() == "system/drivers/rockwell-1/status"
                    && matches!(value, openwebhmi_protocol::TagValue::String(value) if value == expected_status) =>
            {
                saw_status = true;
            }
            _ => {}
        }
        if is_pressure_quality(message, expected_quality) {
            saw_pressure = true;
        }

        if saw_status && saw_pressure {
            return;
        }
    }

    panic!("did not see status {expected_status} and pressure quality {expected_quality:?}");
}

fn is_pressure_quality(message: ServerMessage, expected: Quality) -> bool {
    matches!(
        message,
        ServerMessage::TagUpdate { path, quality, .. }
            if path.as_str() == "rockwell-1/Pressure" && quality == expected
    )
}

async fn advance_scan_clock(seconds: u64) {
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(seconds)).await;
    tokio::time::resume();
}

async fn heartbeat(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    wait: Duration,
) {
    ws.send(Message::Text(
        serde_json::to_string(&ClientMessage::Ping).unwrap().into(),
    ))
    .await
    .unwrap();
    assert_eq!(next_message(ws, wait).await, ServerMessage::Pong);
}

async fn next_message(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    wait: Duration,
) -> ServerMessage {
    let frame = timeout(
        wait,
        ws.by_ref()
            .filter(|frame| std::future::ready(!matches!(frame, Ok(Message::Ping(_)))))
            .next(),
    )
    .await
    .expect("timed out waiting for message")
    .expect("socket closed")
    .expect("websocket error");
    let text = frame.into_text().expect("expected text frame");
    serde_json::from_str::<ServerMessage>(&text).expect("valid server message")
}

fn unused_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    listener.local_addr().expect("local addr").port()
}

fn write_project_file(port: u16) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openwebhmi-phase1-{}-{port}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create project dir");
    let path = dir.join("project.toml");
    let body = format!(
        r#"
schema_version = 1
name = "phase1-e2e"

[[drivers]]
id = "rockwell-1"
type = "rockwell"

[drivers.config]
host = "127.0.0.1:{port}"
slot = 0
poll_rate_ms = 100
connection_timeout_ms = 500

[[tags]]
path = "rockwell-1/Pressure"
driver = "rockwell-1"
address = "Pressure"

[[tags]]
path = "rockwell-1/Counter"
driver = "rockwell-1"
address = "Counter"

[[tags]]
path = "rockwell-1/Setpoint"
driver = "rockwell-1"
address = "Setpoint"
"#
    );
    std::fs::write(&path, body).expect("write project file");
    path
}

async fn spawn_sim(port: u16) -> Child {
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
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let child = command.spawn().expect("spawn simulator");
    wait_for_port(port).await;
    child
}

fn sim_binary_path() -> Option<PathBuf> {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_openwebhmi-gateway"))
        .with_file_name(format!("sim-rockwell{}", std::env::consts::EXE_SUFFIX));
    path.exists().then_some(path)
}

async fn wait_for_port(port: u16) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        if tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_ok()
        {
            return;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("simulator did not listen on port {port}");
}

#[tokio::test]
async fn machine_command_reaches_loopback_rockwell_simulator() {
    if std::env::var("OPENWEBHMI_SIM_RUNNING").as_deref() != Ok("1") {
        eprintln!("skipping simulator test; set OPENWEBHMI_SIM_RUNNING=1");
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let id = "automated-cell-1";
    let root = directory.path().join(id);
    std::fs::create_dir_all(root.join("views")).unwrap();
    let mut simulated = String::new();
    let mut tags = String::new();
    for name in [
        "startRequest",
        "startAllowed",
        "running",
        "stopRequest",
        "stopAllowed",
        "stopped",
        "remote",
    ] {
        let value = matches!(name, "startAllowed" | "stopAllowed" | "remote");
        simulated.push_str(&format!(
            r#"
[[tag]]
name="{name}"
type="BOOL"
behavior={{kind="latch",value={value}}}
"#
        ));
        tags.push_str(&format!(
            r#"
[[tags]]
path="cell/{name}"
driver="cell"
address="{name}"
"#
        ));
    }
    for (name, initial) in [("speedRequest", 0), ("speedActual", 21)] {
        simulated.push_str(&format!("\n[[tag]]\nname=\"{name}\"\ntype=\"REAL\"\nbehavior={{kind=\"latch\",value={initial}.0}}\n"));
        tags.push_str(&format!(
            "\n[[tags]]\npath=\"cell/{name}\"\ndriver=\"cell\"\naddress=\"{name}\"\n"
        ));
    }
    let config = directory.path().join("Sim.toml");
    std::fs::write(&config, simulated).unwrap();
    let (mut simulator, port) = start_configured_simulator(config).await;
    std::fs::write(
        root.join("project.toml"),
        format!(
            r#"schema_version=1
name="Automated Cell 1"
[[drivers]]
id="cell"
type="rockwell"
[drivers.config]
host="127.0.0.1:{port}"
slot=0
poll_rate_ms=100
{tags}"#
        ),
    )
    .unwrap();
    let mut view: serde_json::Value = serde_json::from_str(include_str!(
        "../../../examples/projects/automated-cell-1/views/machine.json"
    ))
    .unwrap();
    view["root"]["children"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "kind":"MachineCommand","id":"speed","props":{"label":"Speed","action":"machine.speed"},
            "bindings":[{"prop":"permitted","source":{"kind":"tag","path":"cell/startAllowed"}},
                {"prop":"actual","source":{"kind":"tag","path":"cell/speedActual"}}],"children":[]
        }));
    std::fs::write(
        root.join("views/machine.json"),
        serde_json::to_vec(&view).unwrap(),
    )
    .unwrap();
    let store = ProjectStore::open(directory.path()).unwrap();
    let project = store.load(id).unwrap();
    let users = UserStore::memory().unwrap();
    let sessions = SessionManager::new(b"sim-test".to_vec(), Duration::from_secs(120));
    let issue = |name, role| {
        let user = users
            .create_user(name, "test-simulator", vec![role])
            .unwrap();
        sessions
            .issue(&user.id, &user.username, &user.roles)
            .unwrap()
    };
    let first = issue("operator", Role::Operator);
    let second = issue("peer", Role::Operator);
    let viewer = issue("viewer", Role::Viewer);
    let mut policy: serde_json::Value = serde_json::from_str(include_str!(
        "../../../examples/projects/automated-cell-1/commands.example.json"
    ))
    .unwrap();
    policy["commands"].as_array_mut().unwrap().push(serde_json::json!({
        "action":"machine.speed","view":"machine","roles":["Operator"],"request":"cell/speedRequest",
        "permissive":"cell/startAllowed","feedback":"cell/speedActual","remote_mode":"cell/remote","timeout_ms":1500,
        "setpoint":{"unit":"rpm","min":0,"max":50,"scale":2,"offset":1}
    }));
    let auth = server::AuthContext::new(users, sessions);
    let audit_path = directory.path().join("audit.sqlite");
    let audit_key = b"phase-one-test-only-persistent-audit-key";
    let audit = AuditLog::open(&audit_path, 30, audit_key).unwrap();
    for (field, value) in [
        ("scale", serde_json::json!(0)),
        ("max", serde_json::json!(-1)),
        ("scale", serde_json::json!(1e38)),
        ("unit", serde_json::json!("")),
    ] {
        let mut invalid = policy.clone();
        invalid["commands"][2]["setpoint"][field] = value;
        assert!(
            auth.clone()
                .with_machine_commands(&project, &invalid.to_string(), audit.clone())
                .is_err(),
            "{field}"
        );
    }
    let auth = auth
        .with_machine_commands(&project, &policy.to_string(), audit.clone())
        .unwrap();
    let live = TagStore::new();
    let mut requests = live.subscribe("cell/startRequest");
    let drivers = project::spawn_project(project, live.clone()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let gateway = tokio::spawn(server::serve_with_project_store_driver_handles_and_auth(
        listener,
        live.clone(),
        Some(store.clone()),
        drivers,
        auth,
    ));
    let wait = Duration::from_secs(5);
    let initial = timeout(wait, requests.recv()).await.unwrap().unwrap();
    assert_eq!(initial.value, TagValue::Bool(false));

    let frame =
        |message: ClientMessage| Message::Text(serde_json::to_string(&message).unwrap().into());
    let open = |token: &str| {
        let url = format!("ws://{address}/?token={token}");
        async move {
            let (mut socket, _) = connect_async(url).await.unwrap();
            let message = ClientMessage::ViewOpen {
                project_id: id.into(),
                view_id: "machine".into(),
            };
            socket.send(frame(message)).await.unwrap();
            socket
        }
    };
    let operator = |token: &str| {
        let opening = open(token);
        async move {
            let mut socket = opening.await;
            let ServerMessage::CommandReady {
                request_id,
                actions,
                ..
            } = next_message(&mut socket, wait).await
            else {
                panic!("missing action grant")
            };
            assert!(actions.iter().any(|action| action == "machine.start"));
            assert!(actions.iter().any(|action| action == "machine.stop"));
            assert!(matches!(
                next_message(&mut socket, wait).await,
                ServerMessage::ViewDefinition { .. }
            ));
            (socket, request_id)
        }
    };
    let mut observer = open(&viewer).await;
    assert!(matches!(
        next_message(&mut observer, wait).await,
        ServerMessage::ViewDefinition { .. }
    ));
    for request in [
        ClientMessage::CommandWatch(CommandWatch {
            project_id: id.into(),
            view_id: "machine".into(),
        }),
        ClientMessage::Ping,
    ] {
        observer.send(frame(request)).await.unwrap();
    }
    assert_eq!(next_message(&mut observer, wait).await, ServerMessage::Pong);

    // Each operator holds an independent offer before either attempts to start.
    let (mut left, left_id) = operator(&first).await;
    let (mut right, right_id) = operator(&second).await;
    assert_ne!(left_id, right_id);
    let request = |request_id: &str, action: &str| CommandRequest {
        request_id: request_id.into(),
        action: action.into(),
    };
    let command =
        |id: &str, action: &str| frame(ClientMessage::CommandRequest(request(id, action)));
    let lookup = |id: &str, action: &str| frame(ClientMessage::CommandLookup(request(id, action)));
    tokio::try_join!(
        left.send(command(&left_id, "machine.start")),
        right.send(command(&right_id, "machine.start"))
    )
    .unwrap();
    let mut winner = None;
    let mut expected = std::collections::HashMap::new();
    for (socket, token, id) in [
        (&mut left, &first, &left_id),
        (&mut right, &second, &right_id),
    ] {
        let ServerMessage::CommandResult {
            request_id,
            outcome,
            reason,
        } = next_message(socket, wait).await
        else {
            panic!("missing command result")
        };
        assert_eq!(&request_id, id);
        if outcome == CommandOutcome::Accepted {
            assert!(
                winner.replace((token, id)).is_none(),
                "both requests accepted"
            );
            assert_eq!(reason, "accepted");
        } else {
            assert_eq!(outcome, CommandOutcome::Rejected);
            assert!(
                matches!(reason.as_str(), "equipment_busy" | "stale_offer"),
                "{reason}"
            );
        }
        expected.insert(request_id, (outcome, reason));
    }
    let (winner_token, start_id) = winner.expect("one request must succeed");
    for _ in 0..2 {
        let ServerMessage::CommandStatus(status) = next_message(&mut observer, wait).await else {
            panic!("viewer did not receive command status")
        };
        assert_eq!(status.action, "machine.start");
        let (outcome, reason) = expected
            .remove(&status.request_id)
            .expect("unknown or duplicate status");
        assert_eq!(status.outcome, outcome);
        assert_eq!(status.reason, reason);
    }
    drop((left, right));

    timeout(wait, async {
        loop {
            let observed = requests.recv().await.unwrap();
            assert_eq!(observed.quality, Quality::Good);
            if observed.value == TagValue::Bool(true) {
                break;
            }
        }
    })
    .await
    .unwrap();
    let accepted = |message: ServerMessage, id: &str, action: &str| {
        let ServerMessage::CommandStatus(status) = message else {
            panic!("missing decision for {action}: {message:?}")
        };
        assert_eq!(status.request_id, id);
        assert_eq!(status.action, action);
        assert_eq!(status.outcome, CommandOutcome::Accepted);
        assert_eq!(status.reason, "accepted");
    };
    let (mut recovered, stop_id) = operator(winner_token).await;
    recovered
        .send(lookup(start_id, "machine.start"))
        .await
        .unwrap();
    accepted(
        next_message(&mut recovered, wait).await,
        start_id,
        "machine.start",
    );
    assert_eq!(
        live.get("cell/running").unwrap().value,
        TagValue::Bool(false)
    );

    // The client loses the reply. A separate viewer can confirm completion,
    // and reconnecting retrieves that result without resubmitting the write.
    recovered
        .send(command(&stop_id, "machine.stop"))
        .await
        .unwrap();
    recovered.close(None).await.unwrap();
    accepted(
        next_message(&mut observer, wait).await,
        &stop_id,
        "machine.stop",
    );
    let (mut reopened, stale_id) = operator(winner_token).await;
    reopened
        .send(lookup(&stop_id, "machine.stop"))
        .await
        .unwrap();
    accepted(
        next_message(&mut reopened, wait).await,
        &stop_id,
        "machine.stop",
    );
    observer.send(frame(ClientMessage::Ping)).await.unwrap();
    assert_eq!(next_message(&mut observer, wait).await, ServerMessage::Pong);

    // A screen edit invalidates a live offer, while an authorized fresh view
    // can still retrieve the exact result from the previous revision.
    tokio::task::spawn_blocking(move || {
        let mut screen = store.load(id).unwrap().views.remove(0);
        screen.title = "Revised machine".into();
        store
            .save_artifact(
                id,
                openwebhmi_project_store::ArtifactKind::View {
                    id: screen.id.clone(),
                },
                serde_json::to_value(screen).unwrap(),
            )
            .unwrap();
    })
    .await
    .unwrap();
    reopened
        .send(command(&stale_id, "machine.start"))
        .await
        .unwrap();
    assert!(matches!(
        next_message(&mut reopened, wait).await,
        ServerMessage::CommandResult { request_id, outcome: CommandOutcome::Rejected, reason }
            if request_id == stale_id && reason == "authorization_changed"
    ));
    let (mut fresh, _) = operator(winner_token).await;
    fresh.send(lookup(start_id, "machine.start")).await.unwrap();
    accepted(
        next_message(&mut fresh, wait).await,
        start_id,
        "machine.start",
    );
    let (mut numeric, mut ticket) = operator(winner_token).await;
    numeric
        .send(frame(ClientMessage::CommandSetpoint(SetpointRequest {
            action: "machine.start".into(),
            request_id: ticket.clone(),
            value: 15.0,
            unit: "rpm".into(),
            confirmed: true,
        })))
        .await
        .unwrap();
    assert!(matches!(next_message(&mut numeric, wait).await,
        ServerMessage::CommandResult {reason, ..} if reason == "wrong_command_type"));
    let ServerMessage::CommandReady { request_id, .. } = next_message(&mut numeric, wait).await
    else {
        panic!("fresh grant after rejection")
    };
    numeric
        .send(lookup(&ticket, "machine.start"))
        .await
        .unwrap();
    let ServerMessage::CommandStatus(status) = next_message(&mut numeric, wait).await else {
        panic!("missing Boolean decision")
    };
    assert_eq!(status.unit, None);
    assert_eq!(status.requested, None);
    ticket = request_id;
    for (value, unit, confirmed, reason) in [
        (15.0, "rpm", false, "confirmation_required"),
        (15.0, "Hz", true, "unit_mismatch"),
        (50.1, "rpm", true, "out_of_range"),
        (15.0, "rpm", true, "accepted"),
    ] {
        numeric
            .send(frame(ClientMessage::CommandSetpoint(SetpointRequest {
                action: "machine.speed".into(),
                request_id: ticket.clone(),
                value,
                unit: unit.into(),
                confirmed,
            })))
            .await
            .unwrap();
        let result = next_message(&mut numeric, wait).await;
        assert!(
            matches!(&result, ServerMessage::CommandResult { reason: code, .. } if code == reason),
            "expected {reason} for {value} {unit} (confirmed={confirmed}), received {result:?}"
        );
        let ServerMessage::CommandReady {
            request_id,
            setpoints,
            ..
        } = next_message(&mut numeric, wait).await
        else {
            panic!("fresh numeric grant")
        };
        assert_eq!(setpoints["machine.speed"].scale, 2.0);
        numeric
            .send(lookup(&ticket, "machine.speed"))
            .await
            .unwrap();
        let ServerMessage::CommandStatus(status) = next_message(&mut numeric, wait).await else {
            panic!("missing setpoint decision")
        };
        assert_eq!(status.requested, Some(value));
        assert_eq!(status.accepted, (reason == "accepted").then_some(value));
        assert_eq!(status.unit.as_deref(), Some(unit));
        ticket = request_id;
    }
    let (initial, mut changes) = live.subscribe_with_snapshot("cell/speedRequest");
    timeout(wait, async {
        let mut target = initial.unwrap();
        while target.value != TagValue::Real(31.0) {
            target = changes.recv().await.unwrap();
        }
        assert_eq!(target.quality, Quality::Good);
    })
    .await
    .unwrap();
    assert_eq!(
        live.get("cell/speedActual").unwrap().value,
        TagValue::Real(21.0)
    );
    let reopened_audit = AuditLog::open(audit_path, 30, audit_key).unwrap();
    // Only the confirmed, in-range request can become an interrupted setpoint.
    // Recovery needs engineering units even though the driver wrote the scaled value.
    let (entries, _) = reopened_audit.query(&AuditQuery::default()).unwrap();
    let intents: Vec<_> = entries
        .into_iter()
        .filter_map(|entry| match entry.kind {
            AuditEvent::MachineCommand {
                action,
                dispatch_intent: Some(intent),
                ..
            } if action == "machine.speed" => Some(intent),
            _ => None,
        })
        .collect();
    assert_eq!(intents.len(), 1);
    assert_eq!(intents[0].requested, Some(15.0));
    assert_eq!(intents[0].unit.as_deref(), Some("rpm"));
    assert_eq!(
        reopened_audit
            .command_decision(id, "machine", "machine.start", Some(start_id))
            .unwrap()
            .unwrap()
            .1
            .outcome,
        CommandOutcome::Accepted
    );
    assert_eq!(
        reopened_audit
            .command_decision(id, "other", "machine.start", Some(start_id))
            .unwrap(),
        None
    );
    subscribe(&mut fresh, &["cell/running"]).await;
    assert!(matches!(
        next_message(&mut fresh, wait).await,
        ServerMessage::TagUpdate { path, value: TagValue::Bool(false), quality: Quality::Good, .. }
            if path.as_str() == "cell/running"
    ));
    gateway.abort();
    simulator.kill().await.unwrap();
}

async fn start_configured_simulator(config: PathBuf) -> (Child, u16) {
    let mut simulator =
        Command::new(sim_binary_path().expect("build sim-rockwell before running simulator tests"))
            .args(["--bind", "127.0.0.1", "--port", "0", "--config"])
            .arg(config)
            .env("RUST_LOG", "info")
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
    let mut lines = BufReader::new(simulator.stdout.take().unwrap()).lines();
    let line = timeout(Duration::from_secs(5), lines.next_line())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let port = line
        .split_once("127.0.0.1:")
        .expect("listener address")
        .1
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse::<u16>()
        .unwrap();
    (simulator, port)
}

#[tokio::test]
async fn machine_profile_reads_loopback_rockwell_as_viewer() {
    if std::env::var("OPENWEBHMI_SIM_RUNNING").as_deref() != Ok("1") {
        eprintln!("skipping simulator test; set OPENWEBHMI_SIM_RUNNING=1");
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("cell-01");
    std::fs::create_dir_all(root.join("views")).unwrap();
    std::fs::write(
        root.join("project.toml"),
        include_str!("../../../examples/machine-profiles/cell-01/project.toml"),
    )
    .unwrap();
    std::fs::write(
        root.join("views/machine.json"),
        include_str!("../../../examples/machine-profiles/cell-01/views/machine.json"),
    )
    .unwrap();
    let store = ProjectStore::open(directory.path()).unwrap();
    let mut project = store.load("cell-01").unwrap();
    assert_eq!(project.drivers.len(), 1);
    assert_eq!(project.drivers[0].config["host"], "127.0.0.1");
    let config = directory.path().join("Sim.toml");
    std::fs::write(
        &config,
        include_str!("../../../examples/machine-profiles/Sim.toml"),
    )
    .unwrap();
    let (mut simulator, port) = start_configured_simulator(config).await;
    project.drivers[0].config["host"] = format!("127.0.0.1:{port}").into();
    let users = UserStore::memory().unwrap();
    let user = users
        .create_user("viewer", "test-simulator", vec![Role::Viewer])
        .unwrap();
    let sessions = SessionManager::new(b"sim-test".to_vec(), Duration::from_secs(120));
    let token = sessions
        .issue(&user.id, &user.username, &user.roles)
        .unwrap();
    let live = TagStore::new();
    let drivers = project::spawn_project(project, live.clone()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let gateway = tokio::spawn(server::serve_with_project_store_driver_handles_and_auth(
        listener,
        live,
        Some(store),
        drivers,
        server::AuthContext::new(users, sessions),
    ));
    let (mut socket, _) = connect_async(format!("ws://{address}/?token={token}"))
        .await
        .unwrap();
    let open = ClientMessage::ViewOpen {
        project_id: "cell-01".into(),
        view_id: "machine".into(),
    };
    socket
        .send(Message::Text(serde_json::to_string(&open).unwrap().into()))
        .await
        .unwrap();
    let wait = Duration::from_secs(5);
    assert!(matches!(
        next_message(&mut socket, wait).await,
        ServerMessage::ViewDefinition { .. }
    ));
    let mut remaining = vec![
        "cell-01/infeed",
        "cell-01/vision",
        "cell-01/outfeedClear",
        "cell-01/running",
        "cell-01/auto",
        "cell-01/fault",
        "cell-01/startAllowed",
    ];
    subscribe(&mut socket, &remaining).await;
    timeout(wait, async {
        while !remaining.is_empty() {
            if let ServerMessage::TagUpdate {
                path,
                value,
                quality: Quality::Good,
                ..
            } = next_message(&mut socket, wait).await
                && remaining.contains(&path.as_str())
            {
                assert_eq!(
                    value,
                    TagValue::Bool(!matches!(
                        path.as_str(),
                        "cell-01/fault" | "cell-01/startAllowed"
                    ))
                );
                remaining.retain(|item| *item != path.as_str());
            }
        }
    })
    .await
    .unwrap();
    gateway.abort();
    simulator.kill().await.unwrap();
}
