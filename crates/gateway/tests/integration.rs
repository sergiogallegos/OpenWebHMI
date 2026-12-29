use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use openwebhmi_alarm_engine::{AlarmCondition, AlarmDefinition, AlarmJournal, spawn_alarm_engine};
use openwebhmi_audit_log::{AuditEvent, AuditLog};
use openwebhmi_auth::{Role, SessionManager, UserPatch, UserStore};
use openwebhmi_gateway::{server, sim_provider};
use openwebhmi_project_store::{ProjectStore, ScriptConfig, ScriptTriggerConfig};
use openwebhmi_protocol::{
    ArtifactKind, ClientMessage, CommandRequest, Quality, ServerMessage, TagPath, TagValue,
};
use openwebhmi_scripting::{MemorySink, ScriptEvent, ScriptHost, ScriptHostOptions, ScriptStatus};
use openwebhmi_tag_engine::TagStore;
use rusqlite::{Connection, OpenFlags};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::timeout;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::Frame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::{CloseCode, Data, OpCode};
use tokio_util::sync::CancellationToken;

type TestWs =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

const TEST_AUDIT_KEY: &str = "gateway-integration-audit-key-for-tests";

#[tokio::test]
async fn invalid_audit_credentials_fail_before_database_creation() {
    for key in [None, Some("short-key"), Some(TEST_AUDIT_KEY)] {
        let root = TempDir::new().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_openwebhmi-gateway"));
        command
            .current_dir(root.path())
            .args(["--bind", "127.0.0.1:0", "--data-dir", "data"])
            .env("OPENWEBHMI_JWT_SECRET", TEST_AUDIT_KEY)
            .env_remove("OPENWEBHMI_AUDIT_HMAC_KEY")
            .kill_on_drop(true);
        if let Some(key) = key {
            command.env("OPENWEBHMI_AUDIT_HMAC_KEY", key);
        }
        let output = timeout(Duration::from_secs(5), command.output())
            .await
            .unwrap()
            .unwrap();
        assert!(!output.status.success());
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains("OPENWEBHMI_AUDIT_HMAC_KEY"), "{message}");
        assert!(!message.contains(TEST_AUDIT_KEY));
        assert!(!root.path().join("data").exists());
    }
}

#[tokio::test]
async fn json_logs_announce_a_live_observability_listener() {
    let root = TempDir::new().unwrap();
    let mut gateway = Command::new(env!("CARGO_BIN_EXE_openwebhmi-gateway"))
        .current_dir(root.path())
        .args(["--bind", "127.0.0.1:0", "--dev-insecure"])
        .args([
            "--observability-bind",
            "127.0.0.1:0",
            "--log-format",
            "json",
        ])
        .arg("--data-dir")
        .arg(root.path())
        .env_remove("OPENWEBHMI_JWT_SECRET")
        .env("OPENWEBHMI_AUDIT_HMAC_KEY", TEST_AUDIT_KEY)
        .env("OPENWEBHMI_LOG_FORMAT", "human")
        .env("RUST_LOG", "info")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(gateway.stdout.take().unwrap()).lines();
    timeout(Duration::from_secs(15), async {
        let address: SocketAddr = loop {
            let line = lines
                .next_line()
                .await
                .unwrap()
                .expect("gateway exited before startup");
            let event: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert!(event["fields"].get("password").is_none());
            if event["fields"]["message"] == "observability HTTP listening" {
                break event["fields"]["local_addr"]
                    .as_str()
                    .unwrap()
                    .parse()
                    .unwrap();
            }
        };
        assert!(address.ip().is_loopback());
        for (path, marker) in [("/health", "ok\n"), ("/metrics", "# TYPE openwebhmi_")] {
            let mut client = TcpStream::connect(address).await.unwrap();
            let request =
                format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
            client.write_all(request.as_bytes()).await.unwrap();
            let mut response = String::new();
            client.read_to_string(&mut response).await.unwrap();
            assert!(response.starts_with("HTTP/1.1 200 "));
            let body = response.split_once("\r\n\r\n").unwrap().1;
            assert!(body.contains(marker));
        }
    })
    .await
    .unwrap();
    gateway.kill().await.unwrap();
}

#[tokio::test]
async fn data_directory_survives_restart_from_another_working_directory() {
    let root = TempDir::new().unwrap();
    let project = root.path().join("projects/demo");
    std::fs::create_dir_all(project.join("views")).unwrap();
    let manifest = project.join("project.toml");
    std::fs::write(
        &manifest,
        "schema_version = 1\nname = \"Demo\"\ndrivers = []\ntags = []\n",
    )
    .unwrap();
    let data = root.path().join("persistent data");
    let password = "gateway-restart-test-password";
    let limit = Duration::from_secs(15);
    let mut identity = None;
    for directory in ["first", "second"] {
        let working = root.path().join(directory);
        std::fs::create_dir(&working).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_openwebhmi-gateway"));
        command
            .current_dir(&working)
            .args(["--bind", "127.0.0.1:0", "--dev-insecure", "--project"])
            .arg(&manifest)
            .arg("--data-dir")
            .arg(&data)
            .env_remove("OPENWEBHMI_JWT_SECRET")
            .env("OPENWEBHMI_AUDIT_HMAC_KEY", TEST_AUDIT_KEY)
            .env("RUST_LOG", "info")
            .stdout(Stdio::piped())
            .kill_on_drop(true);
        if directory == "first" {
            command.args(["--admin-password", password]);
        }
        let mut gateway = command.spawn().unwrap();
        let mut lines = BufReader::new(gateway.stdout.take().unwrap()).lines();
        let address = timeout(limit, async {
            while let Some(line) = lines.next_line().await.unwrap() {
                if line.contains("gateway listening")
                    && let Some((_, suffix)) = line.split_once("127.0.0.1:")
                {
                    let port: u16 = suffix
                        .chars()
                        .take_while(char::is_ascii_digit)
                        .collect::<String>()
                        .parse()
                        .unwrap();
                    return SocketAddr::from(([127, 0, 0, 1], port));
                }
            }
            panic!("gateway exited before startup")
        })
        .await
        .unwrap();
        let (mut socket, _) = connect_async(format!("ws://{address}")).await.unwrap();
        send_client(
            &mut socket,
            ClientMessage::AuthLogin {
                username: "admin".into(),
                password: password.into(),
            },
        )
        .await;
        let ServerMessage::AuthResult {
            session_token: Some(_),
            user_id: Some(user),
            ..
        } = next_message(&mut socket, limit).await
        else {
            panic!("persisted credentials rejected")
        };
        if let Some(original) = identity.replace(user.clone()) {
            assert_eq!(original, user);
        }
        socket.close(None).await.unwrap();
        gateway.kill().await.unwrap();
        let stopped_data = data.clone();
        tokio::task::spawn_blocking(move || inspect_crash_snapshot(&stopped_data))
            .await
            .unwrap();
        assert!(std::fs::read_dir(&working).unwrap().all(|entry| {
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains(".sqlite")
        }));
    }
}

fn inspect_crash_snapshot(data: &Path) {
    // Simulate loss of the transient WAL index while retaining the committed frames.
    let volatile_index = data.join("openwebhmi-history.sqlite-shm");
    std::fs::write(&volatile_index, []).unwrap();
    // After a kill, even a SELECT can require SQLite recovery. Allow recovery
    // on a disposable copy so the next gateway still sees the original crash.
    let snapshot = TempDir::new().unwrap();
    for (name, table) in [
        ("auth", "users"),
        ("audit", "audit_log"),
        ("alarms", "alarm_journal"),
        ("history", "tag_history"),
    ] {
        let filename = format!("openwebhmi-{name}.sqlite");
        let database = snapshot.path().join(&filename);
        std::fs::copy(data.join(&filename), &database).unwrap();
        for suffix in ["-wal", "-journal"] {
            let sidecar = format!("{filename}{suffix}");
            let source = data.join(&sidecar);
            if source.try_exists().unwrap() {
                std::fs::copy(source, snapshot.path().join(sidecar)).unwrap();
            }
        }
        let connection =
            Connection::open_with_flags(&database, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        let initialized: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1)",
                [table],
                |row| row.get(0),
            )
            .unwrap();
        assert!(initialized, "missing {table} in {database:?}");
    }
    assert_eq!(
        std::fs::metadata(&volatile_index).unwrap().len(),
        0,
        "the gateway itself must recover the live WAL index on restart"
    );
}

#[tokio::test]
async fn websocket_connection_limit_releases_a_slot_after_close() {
    let limits = server::WebSocketLimits {
        max_connections: 1,
        ..server::WebSocketLimits::default()
    };
    let (address, shutdown, gateway) =
        start_limited_gateway(limits, TagStore::new(), None, None).await;
    let url = format!("ws://{address}");
    let (mut first, _) = connect_async(&url).await.unwrap();
    assert!(connect_async(&url).await.is_err());

    first.close(None).await.unwrap();
    assert!(
        timeout(Duration::from_secs(2), first.next())
            .await
            .unwrap()
            .is_none_or(|item| item.map_or(true, |message| message.is_close()))
    );
    let (mut replacement, _) = connect_async(&url).await.unwrap();
    send_client(&mut replacement, ClientMessage::Ping).await;
    assert_eq!(
        next_message(&mut replacement, Duration::from_secs(2)).await,
        ServerMessage::Pong
    );
    shutdown.cancel();
    gateway.await.unwrap().unwrap();
}

#[tokio::test]
async fn websocket_bounds_single_frames_and_fragmented_messages() {
    let limits = server::WebSocketLimits {
        max_message_bytes: 128,
        ..server::WebSocketLimits::default()
    };
    let (address, shutdown, gateway) =
        start_limited_gateway(limits, TagStore::new(), None, None).await;
    let ping = serde_json::to_string(&ClientMessage::Ping).unwrap();

    for fragmented in [false, true] {
        let (mut ws, _) = connect_async(format!("ws://{address}")).await.unwrap();
        let at_limit = format!("{ping:<128}");
        ws.send(Message::Text(at_limit.into())).await.unwrap();
        assert_eq!(
            next_message(&mut ws, Duration::from_secs(2)).await,
            ServerMessage::Pong
        );
        if fragmented {
            ws.send(Message::Frame(Frame::message(
                format!("{ping:<64}"),
                OpCode::Data(Data::Text),
                false,
            )))
            .await
            .unwrap();
            ws.send(Message::Frame(Frame::message(
                " ".repeat(65),
                OpCode::Data(Data::Continue),
                true,
            )))
            .await
            .unwrap();
        } else {
            ws.send(Message::Text(format!("{ping:<129}").into()))
                .await
                .unwrap();
        }
        let closed = timeout(Duration::from_secs(2), ws.next()).await.unwrap();
        assert!(
            matches!(closed, Some(Ok(Message::Close(Some(frame)))) if frame.code == CloseCode::Size)
        );
    }
    shutdown.cancel();
    gateway.await.unwrap().unwrap();
}

#[tokio::test]
async fn websocket_subscription_limit_counts_unique_paths_and_project_subscriptions() {
    let limits = server::WebSocketLimits {
        max_subscriptions_per_connection: 2,
        ..server::WebSocketLimits::default()
    };
    let directory = TempDir::new().unwrap();
    let projects = ProjectStore::open(directory.path()).unwrap();
    let tags = TagStore::new();
    for path in ["temperature", "pressure", "level"] {
        tags.publish(path, TagValue::Real(1.0), Quality::Good);
    }
    let (address, shutdown, gateway) =
        start_limited_gateway(limits, tags, Some(projects), None).await;
    let (mut preview, _) = connect_async(format!("ws://{address}/preview"))
        .await
        .unwrap();
    send_client(
        &mut preview,
        ClientMessage::TagSubscribe {
            paths: vec![TagPath::new("pressure")],
        },
    )
    .await;
    assert!(
        matches!(next_message(&mut preview, Duration::from_secs(2)).await, ServerMessage::Error {code, ..} if code == "auth.unavailable")
    );
    let (mut ws, _) = connect_async(format!("ws://{address}")).await.unwrap();
    send_client(
        &mut ws,
        ClientMessage::ProjectSubscribe {
            project_id: "test".into(),
        },
    )
    .await;
    let subscribe = |paths: &[&str]| ClientMessage::TagSubscribe {
        paths: paths.iter().map(|path| TagPath::new(*path)).collect(),
    };
    let reply_timeout = Duration::from_secs(2);
    send_client(&mut ws, subscribe(&["temperature", "temperature"])).await;
    assert!(
        matches!(next_message(&mut ws, reply_timeout).await, ServerMessage::TagUpdate { path, .. } if path.as_str() == "temperature")
    );

    send_client(
        &mut ws,
        ClientMessage::ProjectUnsubscribe {
            project_id: "test".into(),
        },
    )
    .await;
    send_client(&mut ws, subscribe(&["pressure", "level"])).await;
    assert!(
        matches!(next_message(&mut ws, reply_timeout).await, ServerMessage::Error { code, .. } if code == "subscription.limit")
    );
    send_client(&mut ws, subscribe(&["level"])).await;
    assert!(
        matches!(next_message(&mut ws, reply_timeout).await, ServerMessage::TagUpdate { path, .. } if path.as_str() == "level")
    );
    send_client(
        &mut ws,
        ClientMessage::ProjectSubscribe {
            project_id: "test".into(),
        },
    )
    .await;
    assert!(
        matches!(next_message(&mut ws, reply_timeout).await, ServerMessage::Error { code, .. } if code == "subscription.limit")
    );

    send_client(
        &mut ws,
        ClientMessage::TagUnsubscribe {
            paths: vec![TagPath::new("temperature")],
        },
    )
    .await;
    send_client(&mut ws, subscribe(&["pressure"])).await;
    assert!(
        matches!(next_message(&mut ws, reply_timeout).await, ServerMessage::TagUpdate { path, .. } if path.as_str() == "pressure")
    );
    shutdown.cancel();
    gateway.await.unwrap().unwrap();
}

#[tokio::test]
async fn role_regrant_does_not_revive_subscriptions_or_old_tokens() {
    let users = UserStore::memory().unwrap();
    let operator = users
        .create_user("operator", "test-only", vec![Role::Operator])
        .unwrap();
    let sessions = SessionManager::new(b"test-secret".to_vec(), Duration::from_secs(60));
    let token = sessions
        .issue(&operator.id, &operator.username, &operator.roles)
        .unwrap();
    let store = TagStore::new();
    store.publish("level", TagValue::Real(5.0), Quality::Good);
    let (address, shutdown, gateway) = start_limited_gateway(
        server::WebSocketLimits::default(),
        store.clone(),
        None,
        Some(server::AuthContext::new(users.clone(), sessions)),
    )
    .await;
    let url = format!("ws://{address}/?token={token}");
    let (mut socket, _) = connect_async(&url).await.unwrap();
    let subscribe = || ClientMessage::TagSubscribe {
        paths: vec![TagPath::new("level")],
    };
    let limit = Duration::from_secs(3);
    send_client(&mut socket, subscribe()).await;
    assert!(matches!(
        next_message(&mut socket, limit).await,
        ServerMessage::TagUpdate { .. }
    ));
    for role in [Role::Viewer, Role::Operator] {
        users
            .upsert_user(UserPatch {
                username: operator.username.clone(),
                password: None,
                roles: vec![role],
            })
            .unwrap();
    }
    store.publish("level", TagValue::Real(10.0), Quality::Good);
    let (mut reconnect, _) = connect_async(&url).await.unwrap();
    // Refusal is unsolicited. Writing after rejection can reset the connection on Windows.
    let live = next_message(&mut socket, limit).await;
    let resumed = next_message(&mut reconnect, limit).await;
    let rejected = |message: &ServerMessage| matches!(message, ServerMessage::Error { code, .. } if code == "auth.required");
    assert!(
        rejected(&live) && rejected(&resumed),
        "{live:?}, {resumed:?}"
    );
    assert!(
        matches!(next_non_ping(&mut socket, limit).await, Some(Ok(Message::Close(Some(frame)))) if frame.code == CloseCode::Policy)
    );
    shutdown.cancel();
    gateway.await.unwrap().unwrap();
}

#[tokio::test]
async fn authenticated_sockets_expire_even_when_idle() {
    let sessions = SessionManager::new(b"test-secret".to_vec(), Duration::from_secs(60));
    let users = UserStore::memory().unwrap();
    let engineer = users
        .create_user("engineer", "session-test-password", vec![Role::Designer])
        .unwrap();
    let token = sessions.issue_user(&engineer).unwrap();
    let (address, shutdown, gateway) = start_limited_gateway(
        server::WebSocketLimits::default(),
        TagStore::new(),
        None,
        Some(server::AuthContext::new(users, sessions)),
    )
    .await;
    let (mut by_token, _) = connect_async(format!("ws://{address}/?token={token}"))
        .await
        .unwrap();
    let (mut by_login, _) = connect_async(format!("ws://{address}")).await.unwrap();
    send_client(
        &mut by_login,
        ClientMessage::AuthLogin {
            username: "engineer".into(),
            password: "session-test-password".into(),
        },
    )
    .await;
    let limit = Duration::from_secs(5);
    assert!(matches!(
        next_message(&mut by_login, limit).await,
        ServerMessage::AuthResult {
            session_token: Some(_),
            ..
        }
    ));
    for socket in [&mut by_token, &mut by_login] {
        send_client(socket, ClientMessage::Ping).await;
        assert_eq!(next_message(socket, limit).await, ServerMessage::Pong);
    }
    // Pong traffic keeps the socket alive without extending either session.
    for seconds in [30, 15] {
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(seconds)).await;
        tokio::time::resume();
        for socket in [&mut by_token, &mut by_login] {
            let frame = timeout(limit, socket.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            assert!(frame.is_ping());
            socket.flush().await.unwrap();
            // A control round trip confirms that the server processed the pong
            // before we advance time, without sending any application requests.
            socket.send(Message::Ping(vec![1].into())).await.unwrap();
            assert_eq!(
                timeout(limit, socket.next())
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap(),
                Message::Pong(vec![1].into())
            );
        }
    }
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(16)).await;
    tokio::time::resume();
    for socket in [&mut by_token, &mut by_login] {
        assert!(
            matches!(next_message(socket,limit).await,ServerMessage::Error{code,..} if code=="auth.required")
        );
        assert!(
            matches!(timeout(limit,socket.next()).await.unwrap(),Some(Ok(Message::Close(Some(frame)))) if frame.code==CloseCode::Policy)
        );
    }
    shutdown.cancel();
    gateway.await.unwrap().unwrap();
}

#[tokio::test]
async fn websocket_handshake_deadline_applies_before_and_after_upgrade() {
    let limits = server::WebSocketLimits {
        max_connections: 3,
        handshake_timeout_secs: 10,
        ..server::WebSocketLimits::default()
    };
    let sessions = SessionManager::new(b"test-secret".to_vec(), Duration::from_secs(60));
    let users = UserStore::memory().unwrap();
    let operator = users
        .create_user("operator", "test-only", vec![Role::Operator])
        .unwrap();
    let token = sessions.issue_user(&operator).unwrap();
    let auth = server::AuthContext::new(users, sessions);
    let (address, shutdown, gateway) =
        start_limited_gateway(limits, TagStore::new(), None, Some(auth)).await;

    let mut waiting_for_upgrade = TcpStream::connect(address).await.unwrap();
    let (mut anonymous, _) = connect_async(format!("ws://{address}")).await.unwrap();
    let (mut authenticated, _) = connect_async(format!("ws://{address}/?token={token}"))
        .await
        .unwrap();
    // The upgrade completes before the token's account lookup.
    for socket in [&mut anonymous, &mut authenticated] {
        send_client(socket, ClientMessage::Ping).await;
        assert_eq!(
            next_message(socket, Duration::from_secs(2)).await,
            ServerMessage::Pong
        );
    }

    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(11)).await;
    tokio::time::resume();
    assert_eq!(
        timeout(Duration::from_secs(2), waiting_for_upgrade.read(&mut [0]))
            .await
            .unwrap()
            .unwrap(),
        0
    );
    let closed = next_non_ping(&mut anonymous, Duration::from_secs(2)).await;
    assert!(matches!(
        closed,
        None | Some(Err(_) | Ok(Message::Close(_)))
    ));
    send_client(&mut authenticated, ClientMessage::Ping).await;
    assert_eq!(
        next_message(&mut authenticated, Duration::from_secs(2)).await,
        ServerMessage::Pong
    );

    send_client(&mut authenticated, ClientMessage::AuthLogout).await;
    assert!(matches!(
        next_message(&mut authenticated, Duration::from_secs(2)).await,
        ServerMessage::AuthResult {
            session_token: None,
            error: None,
            ..
        }
    ));
    send_client(&mut authenticated, ClientMessage::Ping).await;
    assert_eq!(
        next_message(&mut authenticated, Duration::from_secs(2)).await,
        ServerMessage::Pong
    );
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(11)).await;
    tokio::time::resume();
    let closed = next_non_ping(&mut authenticated, Duration::from_secs(2)).await;
    assert!(matches!(
        closed,
        None | Some(Err(_) | Ok(Message::Close(_)))
    ));
    shutdown.cancel();
    gateway.await.unwrap().unwrap();
}

#[tokio::test]
async fn websocket_login_lockout_carries_across_connections_and_records_an_audit_event() {
    let limits = server::WebSocketLimits {
        login_max_attempts: 1,
        login_lockout_secs: 10,
        ..server::WebSocketLimits::default()
    };
    let users = UserStore::memory().unwrap();
    users
        .create_user("test-operator", "test-password", vec![Role::Operator])
        .unwrap();
    let sessions = SessionManager::new(b"test-secret".to_vec(), Duration::from_secs(60));
    let audit = AuditLog::memory().unwrap();
    let mut events = audit.subscribe();
    server::set_default_audit_log(audit);
    let auth = server::AuthContext::new(users, sessions);
    let (address, shutdown, gateway) =
        start_limited_gateway(limits, TagStore::new(), None, Some(auth)).await;
    let url = format!("ws://{address}");
    let (mut first, _) = connect_async(&url).await.unwrap();
    let (mut second, _) = connect_async(&url).await.unwrap();
    let login = |password: &str| ClientMessage::AuthLogin {
        username: "test-operator".into(),
        password: password.into(),
    };
    let reply_timeout = Duration::from_secs(5);
    send_client(&mut first, login("test-password-typo")).await;
    assert!(
        matches!(next_message(&mut first, reply_timeout).await, ServerMessage::AuthResult { session_token: None, error: Some(error), .. } if error == "invalid username or password")
    );
    send_client(&mut second, login("test-password")).await;
    assert!(
        matches!(next_message(&mut second, reply_timeout).await, ServerMessage::AuthResult { session_token: None, error: Some(error), .. } if error.contains("too many failed login attempts"))
    );

    let event = timeout(reply_timeout, async {
        loop {
            let entry = events.recv().await.unwrap();
            if matches!(entry.kind, AuditEvent::AuthLogin { ref username, success: false, ref reason } if username == "test-operator" && reason.as_deref() == Some("temporary login lockout started")) {
                break entry;
            }
        }
    }).await.unwrap();
    assert_eq!(event.source_ip.as_deref(), Some("127.0.0.1"));

    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(10)).await;
    tokio::time::resume();
    send_client(&mut second, login("test-password")).await;
    assert!(matches!(
        next_message(&mut second, reply_timeout).await,
        ServerMessage::AuthResult {
            session_token: Some(_),
            error: None,
            ..
        }
    ));
    shutdown.cancel();
    gateway.await.unwrap().unwrap();
}

async fn start_limited_gateway(
    limits: server::WebSocketLimits,
    store: TagStore,
    project_store: Option<ProjectStore>,
    auth: Option<server::AuthContext>,
) -> (
    SocketAddr,
    CancellationToken,
    JoinHandle<anyhow::Result<()>>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let shutdown = CancellationToken::new();
    let server_shutdown = shutdown.clone();
    let gateway = tokio::spawn(async move {
        let mut tasks = JoinSet::new();
        server::serve_websocket(
            listener,
            server::WebSocketServerConfig {
                store,
                project_store,
                driver_handles: Default::default(),
                auth,
                tls: None,
                limits,
            },
            server_shutdown,
            &mut tasks,
        )
        .await?;
        while let Some(result) = tasks.join_next().await {
            result?;
        }
        Ok(())
    });
    (address, shutdown, gateway)
}

#[tokio::test]
async fn tag_stream_initial_snapshot_exceeds_one_outbound_queue() {
    // On the current-thread executor a single subscription fills the 256-slot
    // outbound queue before its writer can drain the first batch.
    let tags = TagStore::new();
    let paths: Vec<_> = (0..300)
        .map(|index| TagPath::new(format!("station/{index}")))
        .collect();
    let payload = "a".repeat(16 * 1024);
    for path in &paths {
        tags.publish(path, TagValue::String(payload.clone()), Quality::Good);
    }
    let (address, shutdown, gateway) =
        start_limited_gateway(Default::default(), tags.clone(), None, None).await;
    let (mut reader, _) = connect_async(format!("ws://{address}")).await.unwrap();
    let (mut healthy, _) = connect_async(format!("ws://{address}")).await.unwrap();
    send_client(
        &mut healthy,
        ClientMessage::TagSubscribe {
            paths: vec![TagPath::new("station/pressure")],
        },
    )
    .await;
    tag_stream_barrier(&mut healthy).await;
    let mut pending: HashSet<_> = paths.iter().cloned().collect();
    send_client(&mut reader, ClientMessage::TagSubscribe { paths }).await;
    let mut changed = None;
    let mut final_received = false;
    while !pending.is_empty() || !final_received {
        match next_message(&mut reader, Duration::from_secs(3)).await {
            ServerMessage::TagUpdate {
                path,
                value: TagValue::String(value),
                quality: Quality::Good,
                ..
            } => {
                assert_eq!(value, payload);
                assert!(
                    pending.remove(&path),
                    "duplicate initial snapshot for {path}"
                );
                if changed.is_none() {
                    tags.publish(&path, TagValue::Int(2), Quality::Bad);
                    changed = Some(path);
                    // Leave the rest of the multi-megabyte response unread until
                    // a separate reader has received a live value.
                    tags.publish("station/pressure", TagValue::Int(1), Quality::Good);
                    expect_pressure(&mut healthy, 1, Quality::Good).await;
                }
            }
            ServerMessage::TagUpdate {
                path,
                value: TagValue::Int(2),
                quality: Quality::Bad,
                ..
            } => {
                assert_eq!(Some(path), changed);
                assert!(!final_received);
                final_received = true;
            }
            unexpected => panic!("unexpected message: {unexpected:?}"),
        }
    }
    tag_stream_barrier(&mut reader).await;
    shutdown.cancel();
    gateway.await.unwrap().unwrap();
}

#[tokio::test]
async fn tag_stream_overflow_resubscription_and_stalled_peer() {
    for count in [1, 10] {
        let tags = TagStore::new();
        let (address, shutdown, gateway) =
            start_limited_gateway(Default::default(), tags.clone(), None, None).await;
        let path = TagPath::new("station/pressure");
        let subscribe = ClientMessage::TagSubscribe {
            paths: vec![path.clone()],
        };
        let mut readers = Vec::new();
        for _ in 0..count {
            let (mut reader, _) = connect_async(format!("ws://{address}")).await.unwrap();
            send_client(&mut reader, subscribe.clone()).await;
            // The path is empty. A pong confirms the subscription without a synthetic sample.
            tag_stream_barrier(&mut reader).await;
            readers.push(reader);
        }
        tags.publish(&path, TagValue::Int(0), Quality::Uncertain);
        for reader in &mut readers {
            expect_pressure(reader, 0, Quality::Uncertain).await;
        }
        // No await in this loop: every forwarder must overflow its 1024-sample
        // broadcast ring and refresh the current value without another publish.
        for value in 1..=2048 {
            tags.publish(&path, TagValue::Int(value), Quality::Good);
        }
        let stalled = (count > 1).then(|| readers.pop().unwrap());
        for reader in &mut readers {
            expect_pressure(reader, 2048, Quality::Good).await;
        }
        tags.publish(&path, TagValue::Int(2049), Quality::Bad);
        for reader in &mut readers {
            expect_pressure(reader, 2049, Quality::Bad).await;
        }
        if let Some(mut reader) = stalled {
            // Its resnapshot may already include the final update.
            let sample = pressure(&mut reader).await;
            if sample == (2048, Quality::Good) {
                expect_pressure(&mut reader, 2049, Quality::Bad).await;
            } else {
                assert_eq!(sample, (2049, Quality::Bad));
            }
            readers.push(reader);
        }
        for reader in &mut readers {
            send_client(
                reader,
                ClientMessage::TagUnsubscribe {
                    paths: vec![path.clone()],
                },
            )
            .await;
            tag_stream_barrier(reader).await;
        }
        tags.publish(&path, TagValue::Int(2050), Quality::Stale);
        for reader in &mut readers {
            tag_stream_barrier(reader).await;
            send_client(reader, subscribe.clone()).await;
            expect_pressure(reader, 2050, Quality::Stale).await;
        }
        tags.publish(&path, TagValue::Int(2051), Quality::Good);
        for reader in &mut readers {
            expect_pressure(reader, 2051, Quality::Good).await;
            tag_stream_barrier(reader).await;
        }
        shutdown.cancel();
        gateway.await.unwrap().unwrap();
    }
}

async fn tag_stream_barrier(reader: &mut TestWs) {
    send_client(reader, ClientMessage::Ping).await;
    assert_eq!(
        next_message(reader, Duration::from_secs(3)).await,
        ServerMessage::Pong
    );
}

async fn expect_pressure(reader: &mut TestWs, expected: i64, expected_quality: Quality) {
    assert_eq!(pressure(reader).await, (expected, expected_quality));
}

async fn pressure(reader: &mut TestWs) -> (i64, Quality) {
    match next_message(reader, Duration::from_secs(3)).await {
        ServerMessage::TagUpdate {
            path,
            value: TagValue::Int(value),
            quality,
            ..
        } if path.as_str() == "station/pressure" => (value, quality),
        unexpected => panic!("expected pressure, got {unexpected:?}"),
    }
}

#[tokio::test]
async fn websocket_gateway_handles_subscription_ping_parse_errors_and_unsubscribe() {
    let store = TagStore::new();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let server = tokio::spawn(server::serve(listener, store.clone()));

    let (mut ws, _) = connect_async(format!("ws://{addr}")).await.unwrap();

    send_client(
        &mut ws,
        ClientMessage::TagSubscribe {
            paths: vec![TagPath::new("system/sim/sin")],
        },
    )
    .await;
    send_client(&mut ws, ClientMessage::Ping).await;
    assert_eq!(
        next_message(&mut ws, Duration::from_millis(100)).await,
        ServerMessage::Pong
    );

    store.publish("system/sim/sin", TagValue::Real(0.5), Quality::Good);
    assert_valid_sin_update(next_message(&mut ws, Duration::from_millis(100)).await);

    send_client(&mut ws, ClientMessage::Ping).await;
    assert_eq!(
        next_message(&mut ws, Duration::from_millis(100)).await,
        ServerMessage::Pong
    );

    ws.send(Message::Text("not json".into())).await.unwrap();
    assert!(matches!(
        next_message(&mut ws, Duration::from_millis(100)).await,
        ServerMessage::Error { code, .. } if code == "protocol.parse"
    ));

    send_client(&mut ws, ClientMessage::Ping).await;
    assert_eq!(
        next_message(&mut ws, Duration::from_millis(100)).await,
        ServerMessage::Pong
    );

    ws.send(Message::Binary(vec![1, 2, 3].into()))
        .await
        .unwrap();
    assert!(matches!(
        next_message(&mut ws, Duration::from_millis(100)).await,
        ServerMessage::Error { code, .. } if code == "protocol.binary_unsupported"
    ));

    send_client(
        &mut ws,
        ClientMessage::TagUnsubscribe {
            paths: vec![TagPath::new("system/sim/sin")],
        },
    )
    .await;
    send_client(&mut ws, ClientMessage::Ping).await;
    assert_eq!(
        next_message(&mut ws, Duration::from_millis(100)).await,
        ServerMessage::Pong
    );

    store.publish("system/sim/sin", TagValue::Real(0.75), Quality::Good);
    assert!(
        timeout(Duration::from_millis(50), ws.next()).await.is_err(),
        "no further tag.update should arrive after unsubscribe"
    );

    server.abort();
}

#[tokio::test]
async fn preview_login_restricts_admin_and_preserves_the_operator_session() {
    let users = UserStore::memory().unwrap();
    users
        .create_user("admin", "admin-pass", vec![Role::Administrator])
        .unwrap();
    let sessions = SessionManager::new(b"test-secret".to_vec(), Duration::from_secs(60));
    let tags = TagStore::new();
    tags.publish("station/pressure", TagValue::Int(42), Quality::Good);
    let (address, shutdown, gateway) = start_limited_gateway(
        server::WebSocketLimits::default(),
        tags.clone(),
        None,
        Some(server::AuthContext::new(users, sessions)),
    )
    .await;
    let wait = Duration::from_secs(5);
    let login = || ClientMessage::AuthLogin {
        username: "admin".into(),
        password: "admin-pass".into(),
    };
    let subscribe = || ClientMessage::TagSubscribe {
        paths: vec![TagPath::new("station/pressure")],
    };
    let (mut operator, _) = connect_async(format!("ws://{address}")).await.unwrap();
    send_client(&mut operator, login()).await;
    let ServerMessage::AuthResult {
        session_token: Some(token),
        ..
    } = next_message(&mut operator, wait).await
    else {
        panic!("operator did not receive a session");
    };
    send_client(&mut operator, subscribe()).await;
    expect_pressure(&mut operator, 42, Quality::Good).await;
    let (mut preview, _) = connect_async(format!("ws://{address}/preview?token={token}"))
        .await
        .unwrap();
    send_client(&mut preview, subscribe()).await;
    assert!(
        matches!(next_message(&mut preview, wait).await, ServerMessage::Error {code, ..} if code == "auth.required")
    );
    send_client(&mut preview, login()).await;
    assert!(matches!(
        next_message(&mut preview, wait).await,
        ServerMessage::AuthResult {
            session_token: None,
            user_id: Some(_),
            error: None,
            ..
        }
    ));
    for message in [
        ClientMessage::TagWrite {
            path: TagPath::new("station/pressure"),
            value: TagValue::Int(99),
        },
        ClientMessage::CommandRequest(CommandRequest {
            request_id: "offer".into(),
            action: "pump.start".into(),
        }),
        ClientMessage::ScriptRun {
            request_id: None,
            script_id: "control".into(),
            trigger: "manual".into(),
            args: serde_json::json!({}),
        },
        ClientMessage::ProjectSaveArtifact {
            request_id: None,
            project_id: "pump".into(),
            artifact: ArtifactKind::View { id: "home".into() },
            body: serde_json::json!({}),
        },
    ] {
        send_client(&mut preview, message).await;
        assert!(
            matches!(next_message(&mut preview, wait).await, ServerMessage::Error {code, ..} if code == "auth.forbidden")
        );
    }
    send_client(
        &mut preview,
        ClientMessage::TagSubscribe {
            paths: vec![TagPath::new("unknown"), TagPath::new("station/pressure")],
        },
    )
    .await;
    expect_pressure(&mut preview, 42, Quality::Good).await;
    tag_stream_barrier(&mut preview).await;
    assert_eq!(tags.len(), 1, "draft typos should not allocate tag slots");
    send_client(
        &mut preview,
        ClientMessage::TagSubscribe {
            paths: (0..64)
                .map(|index| TagPath::new(format!("pump/{index}")))
                .collect(),
        },
    )
    .await;
    assert!(
        matches!(next_message(&mut preview, wait).await, ServerMessage::Error {code, ..} if code == "subscription.limit")
    );
    send_client(&mut preview, ClientMessage::AuthLogout).await;
    assert!(matches!(
        next_message(&mut preview, wait).await,
        ServerMessage::AuthResult { user_id: None, .. }
    ));
    tags.publish("station/pressure", TagValue::Int(43), Quality::Good);
    expect_pressure(&mut operator, 43, Quality::Good).await;
    send_client(&mut preview, subscribe()).await;
    assert!(
        matches!(next_message(&mut preview, wait).await, ServerMessage::Error {code, ..} if code == "auth.required")
    );
    preview.close(None).await.unwrap();
    let (mut fresh, _) = connect_async(format!("ws://{address}/preview"))
        .await
        .unwrap();
    send_client(&mut fresh, subscribe()).await;
    assert!(
        matches!(next_message(&mut fresh, wait).await, ServerMessage::Error {code, ..} if code == "auth.required")
    );
    send_client(&mut fresh, login()).await;
    assert!(matches!(
        next_message(&mut fresh, wait).await,
        ServerMessage::AuthResult {
            session_token: None,
            user_id: Some(_),
            error: None,
            ..
        }
    ));
    send_client(&mut fresh, subscribe()).await;
    expect_pressure(&mut fresh, 43, Quality::Good).await;
    tags.invalidate("station/pressure", Quality::Stale, "overdue");
    expect_pressure(&mut fresh, 43, Quality::Stale).await;
    send_client(
        &mut fresh,
        ClientMessage::TagUnsubscribe {
            paths: vec![TagPath::new("station/pressure")],
        },
    )
    .await;
    tag_stream_barrier(&mut fresh).await;
    tags.publish("station/pressure", TagValue::Int(44), Quality::Good);
    expect_pressure(&mut operator, 43, Quality::Stale).await;
    expect_pressure(&mut operator, 44, Quality::Good).await;
    tag_stream_barrier(&mut fresh).await;
    shutdown.cancel();
    gateway.await.unwrap().unwrap();
}

#[tokio::test]
async fn websocket_gateway_requires_auth_and_accepts_valid_session() {
    let store = TagStore::new();
    tokio::spawn(sim_provider::run(store.clone()));
    let users = UserStore::memory().unwrap();
    let admin = users
        .create_user("admin", "admin-pass", vec![Role::Administrator])
        .unwrap();
    let sessions = SessionManager::new(b"test-secret".to_vec(), Duration::from_secs(60));
    let token = sessions.issue_user(&admin).unwrap();
    let auth = server::AuthContext::new(users, sessions);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let server = tokio::spawn(server::serve_with_auth(listener, store, auth));

    let (mut anonymous, _) = connect_async(format!("ws://{addr}")).await.unwrap();
    send_client(
        &mut anonymous,
        ClientMessage::TagSubscribe {
            paths: vec![TagPath::new("system/sim/sin")],
        },
    )
    .await;
    assert!(matches!(
        next_message(&mut anonymous, Duration::from_millis(100)).await,
        ServerMessage::Error { code, .. } if code == "auth.required"
    ));

    send_client(
        &mut anonymous,
        ClientMessage::AuthLogin {
            username: "admin".into(),
            password: "admin-pass".into(),
        },
    )
    .await;
    match next_message(&mut anonymous, Duration::from_millis(2_500)).await {
        ServerMessage::AuthResult {
            session_token: Some(token),
            roles,
            ..
        } => {
            assert_eq!(roles, vec!["Administrator"]);
            assert!(!token.is_empty());
        }
        other => panic!("expected auth.result, got {other:?}"),
    };

    let (mut authorized, _) = connect_async(format!("ws://{addr}/?token={token}"))
        .await
        .unwrap();
    send_client(&mut authorized, ClientMessage::Ping).await;
    assert_eq!(
        next_message(&mut authorized, Duration::from_millis(1_000)).await,
        ServerMessage::Pong
    );
    send_client(
        &mut authorized,
        ClientMessage::TagSubscribe {
            paths: vec![TagPath::new("system/sim/sin")],
        },
    )
    .await;
    assert_valid_sin_update(next_message(&mut authorized, Duration::from_millis(2_500)).await);

    server.abort();
}

#[tokio::test]
async fn websocket_gateway_forwards_alarm_events_with_priority_filter() {
    let store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let engine = spawn_alarm_engine(
        store.clone(),
        journal,
        vec![AlarmDefinition {
            id: "pressure-high".into(),
            label: "High pressure".into(),
            priority: 2,
            tag_path: "rockwell-1/Pressure".into(),
            condition: AlarmCondition::HighLimit { threshold: 200.0 },
            message: "Pressure high: {value}".into(),
            enabled: true,
            require_ack: true,
        }],
    );
    server::set_default_alarm_engine(Arc::new(Mutex::new(engine)));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let server = tokio::spawn(server::serve(listener, store.clone()));

    let (mut ws, _) = connect_async(format!("ws://{addr}")).await.unwrap();
    send_client(
        &mut ws,
        ClientMessage::AlarmSubscribe {
            project_id: "phase1-demo".into(),
            priority_min: Some(1),
            priority_max: Some(2),
        },
    )
    .await;
    send_client(&mut ws, ClientMessage::Ping).await;
    assert_eq!(
        next_message(&mut ws, Duration::from_millis(100)).await,
        ServerMessage::Pong
    );
    store.publish("rockwell-1/Pressure", TagValue::Real(250.0), Quality::Good);

    match next_message(&mut ws, Duration::from_millis(500)).await {
        ServerMessage::AlarmEvent {
            alarm_id,
            occurrence_id: Some(occurrence_id),
            priority,
            state,
            ..
        } => {
            assert_eq!(alarm_id, "pressure-high");
            assert_eq!(priority, 2);
            assert_eq!(state, openwebhmi_protocol::AlarmState::Active);
            send_client(
                &mut ws,
                ClientMessage::AlarmAck {
                    alarm_id,
                    occurrence_id: Some(occurrence_id),
                    note: None,
                },
            )
            .await;
            assert!(
                matches!(next_message(&mut ws, Duration::from_millis(500)).await,
                ServerMessage::Error { code, .. } if code == "auth.required")
            );
        }
        other => panic!("expected alarm.event, got {other:?}"),
    }

    server.abort();
}

#[tokio::test]
async fn websocket_gateway_forwards_script_events_by_project() {
    let dir = TempDir::new().unwrap();
    let script_path = dir.path().join("logger.py");
    std::fs::write(
        &script_path,
        r#"
import system

@system.on_tag_change("rockwell-1/Pressure")
def pressure_changed(tag):
    system.util.log("pressure changed")
"#,
    )
    .unwrap();
    let store = TagStore::new();
    let host = ScriptHost::spawn(
        "phase1-demo",
        store.clone(),
        Arc::new(MemorySink::new(store.clone())),
        vec![ScriptConfig {
            id: "logger".into(),
            path: script_path.to_string_lossy().into_owned(),
            enabled: true,
            triggers: vec![ScriptTriggerConfig::OnTagChange {
                path: "rockwell-1/Pressure".into(),
            }],
            handler_timeout_ms: None,
        }],
        ScriptHostOptions::default(),
    );
    let mut host_events = host.subscribe_events();
    server::set_default_script_host(host);
    timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(ScriptEvent::Status {
                status: ScriptStatus::Ready,
                ..
            }) = host_events.recv().await
            {
                return;
            }
        }
    })
    .await
    .expect("script worker should become ready");

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let server = tokio::spawn(server::serve(listener, store.clone()));

    let (mut ws, _) = connect_async(format!("ws://{addr}")).await.unwrap();
    send_client(
        &mut ws,
        ClientMessage::ScriptSubscribe {
            project_id: "other-project".into(),
        },
    )
    .await;
    send_client(
        &mut ws,
        ClientMessage::ScriptSubscribe {
            project_id: "phase1-demo".into(),
        },
    )
    .await;
    send_client(&mut ws, ClientMessage::Ping).await;
    assert_eq!(
        next_message(&mut ws, Duration::from_millis(100)).await,
        ServerMessage::Pong
    );
    store.publish("rockwell-1/Pressure", TagValue::Real(250.0), Quality::Good);

    let event = timeout(Duration::from_millis(1_000), async {
        loop {
            if let ServerMessage::ScriptEvent {
                project_id,
                script_id,
                event_kind,
                message,
                ..
            } = next_message(&mut ws, Duration::from_millis(1_000)).await
                && event_kind == "log"
            {
                return (project_id, script_id, message);
            }
        }
    })
    .await
    .expect("script log event should be forwarded");
    assert_eq!(event.0, "phase1-demo");
    assert_eq!(event.1, "logger");
    assert_eq!(event.2.as_deref(), Some("pressure changed"));

    server.abort();
}

async fn send_client(ws: &mut TestWs, message: ClientMessage) {
    let json = serde_json::to_string(&message).unwrap();
    ws.send(Message::Text(json.into())).await.unwrap();
}

async fn next_non_ping(
    ws: &mut TestWs,
    wait: Duration,
) -> Option<Result<Message, tokio_tungstenite::tungstenite::Error>> {
    timeout(
        wait,
        ws.by_ref()
            .filter(|frame| std::future::ready(!matches!(frame, Ok(Message::Ping(_)))))
            .next(),
    )
    .await
    .expect("timed out waiting for message")
}

async fn next_message(ws: &mut TestWs, wait: Duration) -> ServerMessage {
    let frame = next_non_ping(ws, wait)
        .await
        .expect("socket closed")
        .expect("websocket error");
    let text = frame.into_text().expect("expected text frame");
    serde_json::from_str::<ServerMessage>(&text).expect("valid server message")
}

fn assert_valid_sin_update(message: ServerMessage) {
    match message {
        ServerMessage::TagUpdate {
            path,
            value,
            quality,
            ..
        } => {
            assert_eq!(path, TagPath::new("system/sim/sin"));
            assert_eq!(quality, Quality::Good);
            match value {
                TagValue::Real(value) => assert!((-1.0..=1.0).contains(&value)),
                other => panic!("expected real tag value, got {other:?}"),
            }
        }
        other => panic!("expected tag.update, got {other:?}"),
    }
}
