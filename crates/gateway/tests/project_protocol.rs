use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use openwebhmi_auth::{Role, SessionManager, UserStore};
use openwebhmi_gateway::{project::DriverHandles, server};
use openwebhmi_project_store::{ArtifactKind, ProjectStore};
use openwebhmi_protocol::{ClientMessage, ServerMessage, TagValue};
use openwebhmi_tag_engine::TagStore;
use tempfile::tempdir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::timeout;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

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
    users
        .create_user("admin", "admin-pass", vec![Role::Administrator])
        .unwrap();
    let sessions = SessionManager::new(b"backup-test-secret".to_vec(), Duration::from_secs(60));
    let token = sessions
        .issue("admin-id", "admin", &[Role::Administrator])
        .unwrap();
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

#[tokio::test]
async fn backup_restore_checks_authorization_before_requiring_a_body() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let sessions = SessionManager::new(b"backup-test-secret".to_vec(), Duration::from_secs(60));
    let operator = sessions
        .issue("operator-id", "operator", &[Role::Operator])
        .unwrap();
    let auth = server::AuthContext::new(UserStore::memory().unwrap(), sessions);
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
    let token = sessions
        .issue("operator-id", "operator", &[Role::Operator])
        .unwrap();
    let auth = server::AuthContext::new(UserStore::memory().unwrap(), sessions)
        .with_write_project("demo".into());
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

async fn send(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    message: ClientMessage,
) {
    ws.send(Message::Text(
        serde_json::to_string(&message).unwrap().into(),
    ))
    .await
    .unwrap();
}

async fn next(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> ServerMessage {
    let frame = timeout(Duration::from_secs(2), ws.next())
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
async fn authenticated_view_revisions_isolate_drafts_and_reject_stale_publish() {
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
    let token = |role| sessions.issue("id", "test", &[role]).unwrap();
    let admin = token(Role::Administrator);
    let designer = token(Role::Designer);
    let operator = token(Role::Operator);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(server::serve_with_project_store_driver_handles_and_auth(
        listener,
        TagStore::new(),
        Some(store.clone()),
        DriverHandles::new(),
        server::AuthContext::new(UserStore::memory().unwrap(), sessions),
    ));
    let connect = |token: String| connect_async(format!("ws://{addr}/?token={token}"));
    let (mut author, _) = connect(designer).await.unwrap();
    let (mut publisher, _) = connect(admin).await.unwrap();
    let (mut runtime, _) = connect(operator).await.unwrap();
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
    assert!(revision!(author, "stage", version, 0, [views[0]])["error"].is_string());
    let staged = revision!(author, "stage", version, 0, views);
    assert_eq!(staged["state"]["generation"], 1, "{staged}");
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
        revision!(publisher, "rollback", version + 1, 2, null)["state"]["version"],
        version + 2
    );
    assert_eq!(reopened.load("demo").unwrap().views, original.views);
    server.abort();
}
