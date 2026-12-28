use std::fs;
use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use openwebhmi_auth::{Role, SessionManager, UserStore};
use openwebhmi_gateway::{project::DriverHandles, server};
use openwebhmi_project_store::{ArtifactKind, ProjectStore};
use openwebhmi_protocol::{ClientMessage, CommandRequest, RevisionAction, ServerMessage, TagValue};
use openwebhmi_tag_engine::TagStore;
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::time::timeout;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

#[tokio::test]
async fn guarded_view_write_checks_the_selected_screen_before_replacing_it() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    seed_project(&store);
    save_write_view(&store, "home", "operator", "rockwell-1/value");
    let artifact = ArtifactKind::View { id: "home".into() };
    let mut base = store
        .read_artifact("demo", artifact.clone())
        .unwrap()
        .unwrap();
    base["root"]["props"]["width"] = serde_json::json!(320.0);
    store
        .save_artifact("demo", artifact.clone(), base.clone())
        .unwrap();
    // Browser JSON.stringify sends an integer for this integral float.
    base["root"]["props"]["width"] = serde_json::json!(320);
    save_write_view(&store, "other", "operator", "rockwell-1/value");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(server::serve_with_project_store(
        listener,
        TagStore::new(),
        store.clone(),
    ));
    let (mut ws, _) = connect_async(format!("ws://{addr}")).await.unwrap();
    for name in ["agent", "local", "duplicate"] {
        let mut view = base.clone();
        view["title"] = name.into();
        let request = serde_json::json!({"kind":"project.save_view","request_id":name,"project_id":"demo",
            "base":if name=="duplicate" {None}else{Some(&base)},"view":view});
        ws.send(Message::Text(request.to_string().into()))
            .await
            .unwrap();
        let reply = serde_json::to_value(next(&mut ws).await).unwrap();
        assert_eq!(reply["request_id"], name);
        assert_eq!(
            reply["kind"],
            if name == "agent" {
                "project.save_result"
            } else {
                "project.save_rejected"
            }
        );
    }
    assert_eq!(
        store.read_artifact("demo", artifact).unwrap().unwrap()["title"],
        "agent"
    );
    server.abort();
}

#[tokio::test]
async fn script_autosave_rejects_stale_source_by_request_id() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    seed_project(&store);
    store
        .save_artifact(
            "demo",
            ArtifactKind::Script { id: "flow".into() },
            serde_json::json!({
                "id":"flow","path":"flow.py","enabled":false,"triggers":[]
            }),
        )
        .unwrap();
    let artifact = ArtifactKind::ScriptSource { id: "flow".into() };
    let version = store
        .save_artifact(
            "demo",
            artifact.clone(),
            serde_json::json!({"source":"base"}),
        )
        .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(server::serve_with_project_store(
        listener,
        TagStore::new(),
        store.clone(),
    ));
    let (mut ws, _) = connect_async(format!("ws://{addr}")).await.unwrap();
    for source in ["agent", "local"] {
        send(
            &mut ws,
            ClientMessage::ProjectSaveArtifact {
                request_id: Some(source.into()),
                project_id: "demo".into(),
                artifact: artifact.clone(),
                body: serde_json::json!({"base_source":"base","next_source":source}),
            },
        )
        .await;
        let reply = serde_json::to_value(next(&mut ws).await).unwrap();
        assert_eq!(reply["request_id"], source);
        if source == "agent" {
            assert_eq!(reply["version"], version + 1);
        } else {
            assert_eq!(reply["kind"], "project.save_rejected");
        }
    }
    assert_eq!(
        store.read_artifact("demo", artifact).unwrap().unwrap()["source"],
        "agent"
    );
    server.abort();
}

#[tokio::test]
async fn project_protocol_saves_broadcasts_and_loads() {
    let dir = tempdir().unwrap();
    let project_store = ProjectStore::open(dir.path()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    let server = tokio::spawn(server::serve_with_project_store(
        listener,
        TagStore::new(),
        project_store,
    ));

    let (mut ws, _) = connect_async(format!("ws://{addr}")).await.unwrap();
    send(
        &mut ws,
        ClientMessage::ProjectSubscribe {
            project_id: "demo".to_string(),
        },
    )
    .await;
    send(
        &mut ws,
        ClientMessage::ProjectSaveArtifact {
            request_id: Some("save-1".to_string()),
            project_id: "demo".to_string(),
            artifact: ArtifactKind::ProjectMeta,
            body: serde_json::json!({
                "schema_version": 1,
                "name": "Demo",
                "drivers": []
            }),
        },
    )
    .await;

    assert!(matches!(
        next(&mut ws).await,
        ServerMessage::ProjectSaveResult {
            request_id: Some(request_id),
            project_id,
            version: 1,
        } if request_id == "save-1" && project_id == "demo"
    ));
    assert!(matches!(
        next(&mut ws).await,
        ServerMessage::ProjectChanged {
            project_id,
            version: 1,
            artifact: ArtifactKind::ProjectMeta,
            ..
        } if project_id == "demo"
    ));

    send(
        &mut ws,
        ClientMessage::ProjectLoad {
            project_id: "demo".to_string(),
        },
    )
    .await;
    assert!(matches!(
        next(&mut ws).await,
        ServerMessage::ProjectSnapshot { version: 1, .. }
    ));

    server.abort();
}

#[tokio::test]
async fn project_backup_exports_downloads_restores_over_http_side_channel() {
    let source_dir = tempdir().unwrap();
    let target_dir = tempdir().unwrap();
    let source_store = ProjectStore::open(source_dir.path()).unwrap();
    let target_store = ProjectStore::open(target_dir.path()).unwrap();
    seed_project(&source_store);

    let users = UserStore::memory().unwrap();
    let admin = users
        .create_user("admin", "admin-pass", vec![Role::Administrator])
        .unwrap();
    let sessions = SessionManager::new(b"backup-test-secret".to_vec(), Duration::from_secs(60));
    let token = sessions.issue_user(&admin).unwrap();
    let auth = server::AuthContext::new(users, sessions);

    let ws_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ws_addr = ws_listener.local_addr().unwrap();
    let ws_server = tokio::spawn(server::serve_with_project_store_driver_handles_and_auth(
        ws_listener,
        TagStore::new(),
        Some(source_store.clone()),
        DriverHandles::new(),
        auth.clone(),
    ));

    let download_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let download_addr = download_listener.local_addr().unwrap();
    let download_server = tokio::spawn(server::serve_backup_http(
        download_listener,
        source_store.clone(),
        auth.clone(),
        None,
        server::DEFAULT_BACKUP_MAX_BYTES,
    ));

    let (mut ws, _) = connect_async(format!("ws://{ws_addr}/?token={token}"))
        .await
        .unwrap();
    send(
        &mut ws,
        ClientMessage::ProjectExport {
            request_id: "backup-r1".into(),
            project_id: "demo".into(),
            include_historian: false,
            include_alarm_journal: false,
        },
    )
    .await;
    let download_url = match next(&mut ws).await {
        ServerMessage::ProjectExportReady {
            request_id,
            download_url,
            size_bytes,
        } => {
            assert_eq!(request_id, "backup-r1");
            assert!(size_bytes > 0);
            download_url
        }
        other => panic!("expected project.export_ready, got {other:?}"),
    };
    let archive = http_get(download_addr, &download_url).await;

    let restore_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let restore_addr = restore_listener.local_addr().unwrap();
    let restore_server = tokio::spawn(server::serve_backup_http(
        restore_listener,
        target_store.clone(),
        auth,
        None,
        server::DEFAULT_BACKUP_MAX_BYTES,
    ));
    seed_project(&target_store);
    target_store
        .save_artifact("demo", ArtifactKind::Tags, serde_json::json!([]))
        .unwrap();
    let before_restore = target_store.load("demo").unwrap();
    let mismatch = http_post(
        restore_addr,
        "/api/projects/another-project/restore?mode=replace",
        &token,
        &archive,
        "400",
    )
    .await;
    assert_eq!(mismatch, b"project id mismatch");
    assert_eq!(target_store.load("demo").unwrap(), before_restore);
    assert!(target_store.load("another-project").is_err());

    let restore_body = http_post(
        restore_addr,
        "/api/projects/demo/restore?mode=replace",
        &token,
        &archive,
        "200",
    )
    .await;
    assert!(
        std::str::from_utf8(&restore_body)
            .unwrap()
            .contains("\"ok\":true")
    );

    assert_eq!(
        source_store.load("demo").unwrap(),
        target_store.load("demo").unwrap()
    );

    ws_server.abort();
    download_server.abort();
    restore_server.abort();
}

#[tokio::test]
async fn backup_restore_rejects_bodies_over_the_configured_limit() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let sessions = SessionManager::new(b"backup-test-secret".to_vec(), Duration::from_secs(60));
    let auth = server::AuthContext::new(UserStore::memory().unwrap(), sessions);
    let server = tokio::spawn(server::serve_backup_http(listener, store, auth, None, 4));

    let response = http_post(addr, "/api/projects/demo/restore", "", b"12345", "413").await;
    assert_eq!(response, b"Payload Too Large");
    server.abort();
}

fn role_token(users: &UserStore, sessions: &SessionManager, role: Role) -> String {
    let user = users
        .create_user(role.as_str(), "fixture-only", vec![role])
        .unwrap();
    sessions.issue_user(&user).unwrap()
}

#[tokio::test]
async fn backup_restore_checks_authorization_before_requiring_a_body() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let sessions = SessionManager::new(b"backup-test-secret".to_vec(), Duration::from_secs(60));
    let users = UserStore::memory().unwrap();
    let operator = role_token(&users, &sessions, Role::Operator);
    let auth = server::AuthContext::new(users, sessions);
    let server = tokio::spawn(server::serve_backup_http(listener, store, auth, None, 4));

    for (authorization, status, message) in [
        (String::new(), "401", "authentication required"),
        (
            format!("Authorization: Bearer {operator}\r\n"),
            "403",
            "permission denied",
        ),
    ] {
        let request = format!(
            "POST /api/projects/demo/restore HTTP/1.1\r\nHost: {addr}\r\n{authorization}Content-Length: 4\r\n\r\n"
        );
        let response = http_round_trip(addr, request.as_bytes(), status).await;
        assert_eq!(response, message.as_bytes());
    }
    server.abort();
}

#[tokio::test]
async fn authenticated_tag_writes_require_a_current_open_view_grant() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    seed_project(&store);
    store
        .save_artifact(
            "demo",
            ArtifactKind::Tags,
            serde_json::json!([
                { "path": "rockwell-1/first", "driver": "rockwell-1", "address": "first" },
                { "path": "rockwell-1/second", "driver": "rockwell-1", "address": "second" }
            ]),
        )
        .unwrap();
    save_write_view(&store, "first", "Operator", "rockwell-1/first");
    save_write_view(&store, "second", "Operator", "rockwell-1/second");
    save_write_view(&store, "restricted", "Administrator", "rockwell-1/second");

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let sessions = SessionManager::new(b"view-test-secret".to_vec(), Duration::from_secs(60));
    let users = UserStore::memory().unwrap();
    let token = role_token(&users, &sessions, Role::Operator);
    let auth = server::AuthContext::new(users, sessions).with_write_project("demo".into());
    let gateway = tokio::spawn(server::serve_with_project_store_driver_handles_and_auth(
        listener,
        TagStore::new(),
        Some(store.clone()),
        DriverHandles::new(),
        auth,
    ));
    let (mut ws, _) = connect_async(format!("ws://{addr}/?token={token}"))
        .await
        .unwrap();

    send(
        &mut ws,
        ClientMessage::TagWrite {
            path: "rockwell-1/first".into(),
            value: TagValue::Bool(true),
        },
    )
    .await;
    assert!(
        matches!(next(&mut ws).await, ServerMessage::Error { code, .. } if code == "auth.forbidden")
    );

    for (view, expected) in [("restricted", "auth.forbidden"), ("first", "")] {
        send(
            &mut ws,
            ClientMessage::ViewOpen {
                project_id: "demo".into(),
                view_id: view.into(),
            },
        )
        .await;
        match next(&mut ws).await {
            ServerMessage::Error { code, .. } => assert_eq!(code, expected),
            ServerMessage::ViewDefinition { view_id, .. } if expected.is_empty() => {
                assert_eq!(view_id, view)
            }
            response => panic!("unexpected view result: {response:?}"),
        }
    }
    for (path, expected) in [
        ("rockwell-1/second", "auth.forbidden"),
        ("rockwell-1/first", "tag.write.unknown_driver"),
    ] {
        send(
            &mut ws,
            ClientMessage::TagWrite {
                path: path.into(),
                value: TagValue::Bool(true),
            },
        )
        .await;
        assert!(
            matches!(next(&mut ws).await, ServerMessage::Error { code, .. } if code == expected)
        );
    }

    save_write_view(&store, "first", "Administrator", "rockwell-1/first");
    send(
        &mut ws,
        ClientMessage::TagWrite {
            path: "rockwell-1/first".into(),
            value: TagValue::Bool(true),
        },
    )
    .await;
    assert!(
        matches!(next(&mut ws).await, ServerMessage::Error { code, .. } if code == "auth.forbidden")
    );

    save_write_view(&store, "first", "Operator", "rockwell-1/first");
    send(
        &mut ws,
        ClientMessage::TagWrite {
            path: "rockwell-1/first".into(),
            value: TagValue::Bool(true),
        },
    )
    .await;
    assert!(
        matches!(next(&mut ws).await, ServerMessage::Error { code, .. } if code == "tag.write.unknown_driver")
    );

    send(
        &mut ws,
        ClientMessage::ViewClose {
            project_id: "demo".into(),
            view_id: "first".into(),
        },
    )
    .await;
    send(
        &mut ws,
        ClientMessage::TagWrite {
            path: "rockwell-1/first".into(),
            value: TagValue::Bool(true),
        },
    )
    .await;
    assert!(
        matches!(next(&mut ws).await, ServerMessage::Error { code, .. } if code == "auth.forbidden")
    );
    gateway.abort();
}

fn save_write_view(store: &ProjectStore, id: &str, role: &str, path: &str) {
    store.save_artifact("demo", ArtifactKind::View { id: id.into() }, serde_json::json!({
        "id": id,
        "title": id,
        "schema_version": 1,
        "allowedRoles": [role],
        "root": {
            "id": "layout", "kind": "Container", "props": {}, "bindings": [],
            "children": [
                { "id": "input", "kind": "NumericInput", "props": { "tagPath": path }, "bindings": [], "children": [] },
                { "id": "display", "kind": "ValueDisplay", "props": { "tagPath": "rockwell-1/second" }, "bindings": [], "children": [] }
            ]
        }
    })).unwrap();
}

type Client =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn send(ws: &mut Client, message: ClientMessage) {
    ws.send(Message::Text(
        serde_json::to_string(&message).unwrap().into(),
    ))
    .await
    .unwrap();
}

async fn next(ws: &mut Client) -> ServerMessage {
    next_with_deadline(ws, Duration::from_secs(2)).await
}

async fn account_result(ws: &mut Client) -> ServerMessage {
    // Debug builds of bcrypt can exceed the ordinary protocol watchdog on shared hosts.
    next_with_deadline(ws, Duration::from_secs(30)).await
}

async fn next_with_deadline(ws: &mut Client, limit: Duration) -> ServerMessage {
    let frame = timeout(limit, ws.next())
        .await
        .expect("timed out waiting for message")
        .expect("socket closed")
        .expect("websocket error");
    serde_json::from_str(&frame.into_text().unwrap()).unwrap()
}

fn seed_project(store: &ProjectStore) {
    store
        .save_artifact(
            "demo",
            ArtifactKind::ProjectMeta,
            serde_json::json!({
                "schema_version": 1,
                "name": "Demo",
                "drivers": [{
                    "id": "rockwell-1",
                    "type": "rockwell",
                    "config": { "host": "127.0.0.1", "slot": 0 }
                }]
            }),
        )
        .unwrap();
    store
        .save_artifact(
            "demo",
            ArtifactKind::Tags,
            serde_json::json!([{
                "path":"rockwell-1/value",
                "driver":"rockwell-1",
                "address":"value",
                "data_type":"real"
            }]),
        )
        .unwrap();
    store
        .save_artifact("demo", ArtifactKind::Alarms, serde_json::json!([]))
        .unwrap();
}

async fn http_get(addr: SocketAddr, path: &str) -> Vec<u8> {
    let request = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\n\r\n");
    http_round_trip(addr, request.as_bytes(), "200").await
}

async fn http_post(
    addr: SocketAddr,
    path: &str,
    token: &str,
    body: &[u8],
    status: &str,
) -> Vec<u8> {
    let mut request = format!(
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    request.extend_from_slice(body);
    http_round_trip(addr, &request, status).await
}

async fn http_round_trip(addr: SocketAddr, request: &[u8], expected_status: &str) -> Vec<u8> {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    stream.write_all(request).await.unwrap();
    stream.shutdown().await.unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await.unwrap();
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap();
    let status = std::str::from_utf8(&response[..split]).unwrap();
    assert_eq!(
        status.split_ascii_whitespace().nth(1),
        Some(expected_status),
        "{status}"
    );
    response[split + 4..].to_vec()
}

#[tokio::test]
#[ignore = "Requires OWHMI_TEST_CLI pointing to built owhmi"]
async fn authenticated_cli_stages_screens_for_admin_publication_and_rollback() {
    exercise_cli_publication(Role::Designer).await;
}

#[tokio::test]
#[ignore = "Requires OWHMI_TEST_CLI pointing to built owhmi"]
async fn draft_author_cli_stages_screens_for_admin_publication_and_rollback() {
    exercise_cli_publication(Role::DraftAuthor).await;
}

async fn exercise_cli_publication(role: Role) {
    let cli = fs::canonicalize(std::env::var_os("OWHMI_TEST_CLI").unwrap()).unwrap();
    let gateway = tempdir().unwrap();
    let checkout = tempdir().unwrap();
    let store = ProjectStore::open(gateway.path()).unwrap();
    seed_project(&store);
    store
        .save_artifact(
            "demo",
            ArtifactKind::View { id: "home".into() },
            serde_json::json!({
                "id":"home","title":"Original","schema_version":1,
                "root":{"id":"root","kind":"Label","props":{"text":"Before"},"bindings":[],"children":[]}
            }),
        )
        .unwrap();
    let original = store.load("demo").unwrap();
    let users = UserStore::memory().unwrap();
    let password = "test-only-screen-editor";
    let engineer = users.create_user("engineer", password, vec![role]).unwrap();
    let sessions = SessionManager::new(b"cli-revision-test".to_vec(), Duration::from_secs(120));
    let engineer_token = sessions.issue_user(&engineer).unwrap();
    let token = |role| role_token(&users, &sessions, role);
    let admin = token(Role::Administrator);
    let designer = token(Role::Designer);
    let operator = token(Role::Operator);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("ws://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(server::serve_with_project_store_driver_handles_and_auth(
        listener,
        TagStore::new(),
        Some(store.clone()),
        DriverHandles::new(),
        server::AuthContext::new(users, sessions).with_deployment_project("demo".into()),
    ));

    // The password login creates another JWT with the same header and a new payload.
    let (jwt_header, _) = designer.split_once('.').unwrap();
    let assert_private = |text: &str| {
        for secret in [
            password,
            jwt_header,
            &designer,
            &operator,
            &admin,
            &engineer_token,
        ] {
            assert!(!text.contains(secret), "Credential exposed by CLI");
        }
    };
    let run = async |args: &[&str], credentials: &[(&str, &str)], status: i32| {
        let mut command = Command::new(&cli);
        command
            .current_dir(checkout.path())
            .args(args)
            .env_clear()
            .kill_on_drop(true);
        // Windows locates its networking providers relative to SystemRoot.
        #[cfg(windows)]
        command.env("SystemRoot", std::env::var_os("SystemRoot").unwrap());
        if !credentials.is_empty() {
            command
                .env("OWHMI_GATEWAY", &endpoint)
                .envs(credentials.iter().copied());
        }
        let result = command.output().await.unwrap();
        assert_private(&String::from_utf8_lossy(&result.stdout));
        assert_private(&String::from_utf8_lossy(&result.stderr));
        let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(
            result.status.code(),
            Some(status),
            "{} returned {}",
            args[1],
            report["code"]
        );
        assert_eq!(report["ok"], status == 0);
        report
    };
    let diagnostics = [("OWHMI_TOKEN", designer.as_str())];
    let author = [("OWHMI_TOKEN", engineer_token.as_str())];
    let denied = [("OWHMI_TOKEN", operator.as_str())];
    let login = [("OWHMI_USER", "engineer"), ("OWHMI_PASSWORD", password)];
    let version = original.version.to_string();
    let mut collect = [
        "gateway",
        "diagnostics",
        "demo",
        "--version",
        &version,
        "--generation",
        "0",
    ];
    assert_eq!(run(&collect, &denied, 2).await["code"], "gateway_auth");
    let snapshot = run(&collect, &diagnostics, 0).await;
    assert_eq!(snapshot["version"], original.version);
    assert_eq!(snapshot["signals"].as_array().unwrap().len(), 1);
    assert!(snapshot["signals"][0]["quality"].is_null());
    for private in ["127.0.0.1", "rockwell-1", "Before"] {
        assert!(!snapshot.to_string().contains(private));
    }
    collect[6] = "1";
    assert_eq!(
        run(&collect, &diagnostics, 2).await["code"],
        "revision_conflict"
    );
    collect[2] = "other";
    assert_eq!(run(&collect, &diagnostics, 2).await["code"], "gateway_auth");
    assert_eq!(store.load("demo").unwrap().version, original.version);
    assert!(fs::read_dir(checkout.path()).unwrap().next().is_none());
    let pull = ["project", "pull", "demo", "--out", "draft.json"];
    run(&pull, &author, 0).await;
    let file = checkout.path().join("draft.json");
    let read = |name: &str| {
        let text = fs::read_to_string(checkout.path().join(name)).unwrap();
        assert_private(&text);
        serde_json::from_str::<serde_json::Value>(&text).unwrap()
    };
    let mut local = read("draft.json");
    assert_eq!(local["project_id"], "demo");
    assert_eq!(local["version"], original.version);
    assert_eq!(local["generation"], 0);
    assert_eq!(local["from_draft"], false);
    assert_eq!(local["base_views"], local["views"]);
    assert_eq!(local["published_views"], local["views"]);
    assert_eq!(local["views"][0]["title"], "Original");
    let changes = ["project", "changes", "draft.json"];
    assert_eq!(run(&changes, &[], 0).await["changed"], false);
    for (field, invalid) in [
        ("/views/0/root/kind", serde_json::json!("Button")),
        (
            "/base_views/0/title",
            serde_json::json!("Modified baseline"),
        ),
        ("/generation", serde_json::json!(1)),
    ] {
        let mut edited = local.clone();
        *edited.pointer_mut(field).unwrap() = invalid;
        fs::write(&file, serde_json::to_vec(&edited).unwrap()).unwrap();
        assert_eq!(
            run(&changes, &[], 2).await["code"],
            "screen_draft",
            "{field}"
        );
    }
    local["views"][0]["title"] = "Reviewed".into();
    fs::write(&file, serde_json::to_vec_pretty(&local).unwrap()).unwrap();
    assert_eq!(run(&pull, &author, 2).await["code"], "create");
    assert_eq!(read("draft.json"), local);
    let review = run(&changes, &[], 0).await;
    assert_eq!(review["changes"][0]["field"], "title");
    assert_eq!(review["changes"][0]["before"], "Original");
    assert_eq!(review["changes"][0]["after"], "Reviewed");
    let submit = [
        "project",
        "submit",
        "draft.json",
        "--reviewed",
        review["review_id"].as_str().unwrap(),
    ];
    assert_eq!(run(&submit, &denied, 2).await["code"], "gateway_auth");
    let mut reconcile = submit;
    reconcile[1] = "reconcile";
    assert_eq!(run(&reconcile, &denied, 2).await["code"], "gateway_auth");
    assert_eq!(
        run(&reconcile, &author, 0).await["status"],
        "baseline_unchanged"
    );
    let receipt = run(&submit, &author, 0).await;
    assert_eq!(receipt["action"], "stage");
    assert_eq!(receipt["published"], false);
    assert_eq!(receipt["version"], original.version);
    assert_eq!(receipt["generation"], 1);
    assert_eq!(receipt["review_id"], review["review_id"]);
    let observed = run(&reconcile, &author, 0).await;
    assert_eq!(observed["status"], "draft_matches");
    assert_eq!(observed["generation"], 1);
    assert_eq!(read("draft.json"), local);

    // A second edit of the original checkout must not replace the pending draft.
    local["views"][0]["title"] = "Stale".into();
    fs::write(&file, serde_json::to_vec_pretty(&local).unwrap()).unwrap();
    assert_eq!(run(&submit, &author, 2).await["code"], "review_mismatch");
    assert_eq!(run(&reconcile, &author, 2).await["code"], "review_mismatch");
    let stale = run(&changes, &[], 0).await;
    assert_ne!(stale["review_id"], review["review_id"]);
    let rejected = run(
        &[
            "project",
            "submit",
            "draft.json",
            "--reviewed",
            stale["review_id"].as_str().unwrap(),
        ],
        &author,
        2,
    )
    .await;
    assert_eq!(rejected["code"], "revision_conflict");
    let mut competing = reconcile;
    competing[4] = stale["review_id"].as_str().unwrap();
    assert_eq!(run(&competing, &author, 0).await["status"], "diverged");
    run(
        &["project", "pull", "demo", "--out", "review.json"],
        &login,
        0,
    )
    .await;
    let staged = read("review.json");
    assert_eq!(staged["from_draft"], true);
    assert_eq!(staged["views"][0]["title"], "Reviewed");
    assert_eq!(staged["published_views"][0]["title"], "Original");
    assert_eq!(staged["base_views"], staged["views"]);
    assert_eq!(staged["version"], original.version);
    assert_eq!(staged["generation"], 1);
    assert_eq!(fs::read_dir(checkout.path()).unwrap().count(), 2);
    assert_eq!(store.load("demo").unwrap().views, original.views);

    let (mut runtime, _) = connect_async(format!("{endpoint}/?token={operator}"))
        .await
        .unwrap();
    let (mut publisher, _) = connect_async(format!("{endpoint}/?token={admin}"))
        .await
        .unwrap();
    let mut runtime_title = async || {
        send(
            &mut runtime,
            ClientMessage::ViewOpen {
                project_id: "demo".into(),
                view_id: "home".into(),
            },
        )
        .await;
        let ServerMessage::ViewDefinition { view, .. } = next(&mut runtime).await else {
            panic!("Expected runtime screen")
        };
        view.title
    };
    assert_eq!(runtime_title().await, "Original");
    local["views"][0]["title"] = "Reviewed".into();
    fs::write(&file, serde_json::to_vec(&local).unwrap()).unwrap();
    let mut version = original.version;
    let mut generation = 1;
    for (action, title) in [
        (RevisionAction::Publish, "Reviewed"),
        (RevisionAction::Rollback, "Original"),
    ] {
        send(
            &mut publisher,
            ClientMessage::ProjectRevision {
                request_id: "admin".into(),
                project_id: "demo".into(),
                action,
                version,
                generation,
                views: None,
            },
        )
        .await;
        let ServerMessage::ProjectRevisionResult {
            state: Some(state),
            error: None,
            ..
        } = next(&mut publisher).await
        else {
            panic!("Expected administrator revision receipt")
        };
        version += 1;
        generation += 1;
        assert_eq!((state.version, state.generation), (version, generation));
        assert_eq!(runtime_title().await, title);
        assert_eq!(run(&reconcile, &author, 0).await["status"], "diverged");
    }
    assert_eq!(store.load("demo").unwrap().views, original.views);
    server.abort();
}

#[tokio::test]
async fn authenticated_view_revisions_isolate_drafts_and_reject_stale_publish() {
    exercise_view_revisions("Designer").await;
}

#[tokio::test]
async fn draft_author_stages_without_publishing_or_operating() {
    exercise_view_revisions("DraftAuthor").await;
}

async fn exercise_view_revisions(role: &str) {
    let root = tempdir().unwrap();
    let store = ProjectStore::open(root.path()).unwrap();
    seed_project(&store);
    for id in ["home", "line"] {
        store.save_artifact("demo",ArtifactKind::View{id:id.into()},serde_json::json!({
          "id":id,"title":"Original","schema_version":1,
          "root":{"id":"root","kind":"Label","props":{"text":"Before"},"bindings":[],"children":[]}
        })).unwrap();
    }
    let original = store.load("demo").unwrap();
    let version = original.version;
    let mut views = original.views.clone();
    for view in &mut views {
        view.title = "Updated".into();
        view.root.props["text"] = serde_json::json!("After");
    }
    let sessions = SessionManager::new(b"revision-test".to_vec(), Duration::from_secs(60));
    let users = UserStore::memory().unwrap();
    let token = |role| role_token(&users, &sessions, role);
    let admin = token(Role::Administrator);
    let operator = token(Role::Operator);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(server::serve_with_project_store_driver_handles_and_auth(
        listener,
        TagStore::new(),
        Some(store.clone()),
        DriverHandles::new(),
        server::AuthContext::new(users, sessions).with_deployment_project("demo".into()),
    ));
    let connect = |token: String| connect_async(format!("ws://{addr}/?token={token}"));
    let (mut publisher, _) = connect(admin).await.unwrap();
    let (mut runtime, _) = connect(operator).await.unwrap();
    let password = "test-only-screen-author";
    send(
        &mut publisher,
        ClientMessage::UserUpsert {
            username: "author".into(),
            password: Some(password.into()),
            roles: vec![role.into()],
        },
    )
    .await;
    let response = account_result(&mut publisher).await;
    assert!(
        matches!(response, ServerMessage::UserList { .. }),
        "{response:?}"
    );
    let (mut author, _) = connect_async(format!("ws://{addr}")).await.unwrap();
    let login = || ClientMessage::AuthLogin {
        username: "author".into(),
        password: password.into(),
    };
    send(&mut author, login()).await;
    assert!(matches!(account_result(&mut author).await,
        ServerMessage::AuthResult { roles, session_token: Some(_), .. } if roles == [role]
    ));
    let request = |action: &str, version: u64, generation: u64, body: serde_json::Value| {
        serde_json::from_value::<ClientMessage>(serde_json::json!({
            "kind":"project.revision","request_id":"review","project_id":"demo","action":action,
            "version":version,"generation":generation,"views":body
        }))
        .unwrap()
    };
    macro_rules! revision {
        ($client:expr,$action:expr,$version:expr,$generation:expr,$views:tt) => {{
            send(
                &mut $client,
                request($action, $version, $generation, serde_json::json!($views)),
            )
            .await;
            let result = serde_json::to_value(next(&mut $client).await).unwrap();
            assert_eq!(result["kind"], "project.revision_result", "{result}");
            result
        }};
    }
    assert_eq!(
        revision!(runtime, "review", version, 0, null)["error"],
        "permission denied"
    );
    if role == "DraftAuthor" {
        send(
            &mut publisher,
            ClientMessage::UserUpsert {
                username: "author".into(),
                password: None,
                roles: vec![role.into(), "Operator".into()],
            },
        )
        .await;
        assert!(matches!(next(&mut publisher).await,
            ServerMessage::Error { code, .. } if code == "user.upsert"));
        let (mut preview, _) = connect_async(format!("ws://{addr}/preview")).await.unwrap();
        send(&mut preview, login()).await;
        assert!(matches!(account_result(&mut preview).await,
            ServerMessage::AuthResult { roles, session_token: None, error: None, .. } if roles == [role]));
        send(
            &mut preview,
            ClientMessage::TagSubscribe {
                paths: vec!["rockwell-1/value".into()],
            },
        )
        .await;
        assert!(matches!(next(&mut preview).await,
            ServerMessage::Error { code, .. } if code == "auth.forbidden"));
        send(
            &mut author,
            ClientMessage::ProjectLoad {
                project_id: "demo".into(),
            },
        )
        .await;
        let ServerMessage::ProjectSnapshot { project, .. } = next(&mut author).await else {
            panic!("Expected a screen-only snapshot");
        };
        assert_eq!(
            project,
            serde_json::json!({
                "id":"demo", "version":version, "schema_version":1, "scripts":[], "views":original.views
            })
        );
        for message in [
            ClientMessage::ProjectLoad {
                project_id: "other".into(),
            },
            ClientMessage::ProjectSaveView {
                request_id: "direct".into(),
                project_id: "demo".into(),
                base: Some(Box::new(original.views[0].clone())),
                view: Box::new(views[0].clone()),
            },
            ClientMessage::ProjectSaveArtifact {
                request_id: Some("replace".into()),
                project_id: "demo".into(),
                artifact: ArtifactKind::View {
                    id: views[0].id.clone(),
                },
                body: serde_json::json!(views[0]),
            },
            ClientMessage::ProjectDeleteArtifact {
                request_id: Some("delete".into()),
                project_id: "demo".into(),
                artifact: ArtifactKind::View {
                    id: views[0].id.clone(),
                },
            },
            ClientMessage::TagWrite {
                path: "rockwell-1/value".into(),
                value: TagValue::Bool(true),
            },
            ClientMessage::CommandRequest(CommandRequest {
                request_id: "start".into(),
                action: "machine.start".into(),
            }),
            ClientMessage::AlarmAck {
                alarm_id: "trip".into(),
                occurrence_id: Some("first".into()),
                note: None,
            },
            ClientMessage::ProjectDiagnostics {
                request_id: "diagnose".into(),
                project_id: "demo".into(),
                version,
                generation: 0,
            },
            ClientMessage::ProjectDeploy {
                request_id: "activate".into(),
                project_id: "demo".into(),
                action: RevisionAction::Publish,
                version,
                generation: 0,
                application: None,
            },
        ] {
            send(&mut author, message).await;
            let reply = next(&mut author).await;
            assert!(
                matches!(&reply, ServerMessage::Error { code, .. } if code == "auth.forbidden"),
                "{reply:?}"
            );
        }
        for action in [RevisionAction::Review, RevisionAction::Stage] {
            send(
                &mut author,
                ClientMessage::ProjectRevision {
                    request_id: "other".into(),
                    project_id: "other".into(),
                    action,
                    version,
                    generation: 0,
                    views: (action == RevisionAction::Stage).then(|| views.clone()),
                },
            )
            .await;
            assert!(
                matches!(next(&mut author).await, ServerMessage::ProjectRevisionResult {
                state: None, error: Some(error), ..
            } if error == "permission denied")
            );
        }
        assert_eq!(store.load("demo").unwrap().version, version);
    }
    assert!(revision!(author, "stage", version, 0, [views[0]])["error"].is_string());
    let staged = revision!(author, "stage", version, 0, views);
    assert_eq!(staged["state"]["generation"], 1, "{staged}");
    if role == "DraftAuthor" {
        assert_eq!(
            revision!(author, "discard", version, 1, null)["error"],
            "permission denied"
        );
        assert!(
            revision!(author, "stage", version, 0, views)["error"]
                .as_str()
                .unwrap()
                .contains("conflict")
        );
    }
    assert_eq!(store.load("demo").unwrap().views, original.views);
    assert_eq!(
        ProjectStore::open(root.path())
            .unwrap()
            .load("demo")
            .unwrap()
            .views,
        original.views
    );
    assert!(
        revision!(publisher, "stage", version, 0, views)["error"]
            .as_str()
            .unwrap()
            .contains("conflict")
    );
    assert_eq!(
        revision!(author, "publish", version, 1, null)["error"],
        "permission denied"
    );
    assert_eq!(
        revision!(publisher, "review", version, 0, null)["state"]["draft"],
        serde_json::json!(views)
    );
    send(
        &mut runtime,
        ClientMessage::ProjectSubscribe {
            project_id: "demo".into(),
        },
    )
    .await;
    let open = || ClientMessage::ViewOpen {
        project_id: "demo".into(),
        view_id: "home".into(),
    };
    send(&mut runtime, open()).await;
    assert!(
        matches!(next(&mut runtime).await,ServerMessage::ViewDefinition{view,..} if view.title=="Original")
    );
    let published = revision!(publisher, "publish", version, 1, null);
    assert_eq!(published["state"]["version"], version + 1, "{published}");
    for _ in 0..2 {
        assert!(
            matches!(next(&mut runtime).await,ServerMessage::ProjectChanged{version:current,..} if current==version+1)
        );
    }
    send(&mut runtime, open()).await;
    assert!(
        matches!(next(&mut runtime).await,ServerMessage::ViewDefinition{view,..} if view.title=="Updated")
    );
    let reopened = ProjectStore::open(root.path()).unwrap();
    assert_eq!(reopened.load("demo").unwrap().views, views);
    assert!(
        store
            .delete_artifact("demo", ArtifactKind::View { id: "home".into() })
            .is_err()
    );
    assert!(revision!(publisher, "rollback", version, 1, null)["error"].is_string());
    assert_eq!(
        revision!(author, "rollback", version + 1, 2, null)["error"],
        "permission denied"
    );
    assert_eq!(
        revision!(publisher, "rollback", version + 1, 2, null)["state"]["version"],
        version + 2
    );
    assert_eq!(reopened.load("demo").unwrap().views, original.views);
    server.abort();
}
