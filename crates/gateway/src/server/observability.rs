//! Optional pull-only HTTP probes on an independent listener.

use std::fmt::Write;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{RwLock, Semaphore};
use tokio::task::JoinSet;
use tokio::time::timeout;
use tracing::info;

use super::{
    LiveProject, ProjectStore, TagStore, WebSocketMetrics, WebSocketServerConfig, accept_socket,
    read_http_head, write_http_response,
};
use crate::project::DriverHealth;

/// Read-only observations of the running gateway.
pub struct Observability {
    tags: TagStore,
    projects: Option<ProjectStore>,
    live: Option<Arc<RwLock<LiveProject>>>,
    drivers: Vec<DriverHealth>,
    sockets: WebSocketMetrics,
    checks: Arc<Semaphore>,
}

impl Observability {
    /// Capture the gateway's health sources without retaining driver command handles.
    pub fn new(
        config: &WebSocketServerConfig,
        monitor: Option<DriverHealth>,
        sockets: WebSocketMetrics,
    ) -> Self {
        let mut handles: Vec<_> = config.driver_handles.iter().collect();
        handles.sort_unstable_by_key(|(id, _)| id.as_str());
        let drivers = handles
            .into_iter()
            .map(|(_, handle)| handle.health())
            .chain(monitor)
            .collect();
        Self {
            tags: config.store.clone(),
            projects: config.project_store.clone(),
            live: config.auth.as_ref().and_then(|auth| auth.live.clone()),
            drivers,
            sockets,
            checks: Arc::new(Semaphore::new(4)),
        }
    }

    async fn unavailable(&self) -> Option<&'static str> {
        if !self.tags.is_healthy() {
            return Some("tag_engine\n");
        }
        if self.drivers.iter().any(|driver| !driver.is_connected()) {
            return Some("driver\n");
        }
        let store = if let Some(live) = &self.live {
            let Ok(active) = live.try_read() else {
                return Some("project_store\n");
            };
            active.store.clone()
        } else if let Some(store) = &self.projects {
            store.clone()
        } else {
            return Some("project_store\n");
        };
        // A timed-out blocking read can still be waiting for SQLite.
        let Ok(permit) = self.checks.clone().try_acquire_owned() else {
            return Some("project_store\n");
        };
        let check = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            store.check_readable()
        });
        (!matches!(timeout(Duration::from_secs(2), check).await, Ok(Ok(Ok(())))))
            .then_some("project_store\n")
    }

    fn metrics(&self) -> String {
        let mut body = String::new();
        for (name, kind, help, value) in [
            (
                "websocket_connections",
                "gauge",
                "Active WebSocket connections.",
                self.sockets.connections(),
            ),
            (
                "subscriptions",
                "gauge",
                "Active WebSocket subscriptions.",
                self.sockets.subscriptions(),
            ),
            (
                "tag_updates_total",
                "counter",
                "Tag snapshots recorded including invalidations.",
                self.tags.updates_total(),
            ),
            (
                "tag_messages_dropped_total",
                "counter",
                "Full outbound queue events plus tag updates skipped due to broadcast lag.",
                self.sockets.dropped(),
            ),
        ] {
            let _ = writeln!(
                body,
                "# HELP openwebhmi_{name} {help}\n# TYPE openwebhmi_{name} {kind}\nopenwebhmi_{name} {value}"
            );
        }
        body.push_str("# HELP openwebhmi_driver_connected Driver connection state by anonymous slot.\n# TYPE openwebhmi_driver_connected gauge\n");
        for (slot, driver) in self.drivers.iter().enumerate() {
            let _ = writeln!(
                body,
                "openwebhmi_driver_connected{{slot=\"{slot}\"}} {}",
                u8::from(driver.is_connected())
            );
        }
        body
    }

    async fn handle(&self, stream: &mut TcpStream) {
        let (status, reason, body) = match read_http_head(stream).await {
            Err(_) => (400, "Bad Request", "bad request\n"),
            Ok((request, _)) if request.method != "GET" => {
                (405, "Method Not Allowed", "method not allowed\n")
            }
            Ok((request, _)) if request.body_length(0).is_err() => {
                (400, "Bad Request", "bad request\n")
            }
            Ok((request, _)) => match request.path.as_str() {
                "/health" => (200, "OK", "ok\n"),
                "/readyz" => match self.unavailable().await {
                    Some(name) => (503, "Service Unavailable", name),
                    None => (200, "OK", "ready\n"),
                },
                "/metrics" => {
                    return write_http_response(
                        stream,
                        200,
                        "OK",
                        "text/plain; version=0.0.4",
                        self.metrics().as_bytes(),
                    )
                    .await;
                }
                _ => (404, "Not Found", "not found\n"),
            },
        };
        write_http_response(stream, status, reason, "text/plain", body.as_bytes()).await;
    }
}

/// Serve unauthenticated probes until cancelled by the gateway.
pub async fn serve_observability_http(
    listener: TcpListener,
    state: Observability,
) -> anyhow::Result<()> {
    let local_addr = listener.local_addr()?;
    info!(%local_addr, "observability HTTP listening");
    let state = Arc::new(state);
    let mut requests = JoinSet::new();
    loop {
        let (mut stream, _) = accept_socket(local_addr, || listener.accept()).await?;
        while requests.try_join_next().is_some() {}
        if requests.len() >= 32 {
            continue;
        }
        let state = state.clone();
        requests.spawn(async move {
            let _ = timeout(Duration::from_secs(5), state.handle(&mut stream)).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project;
    use openwebhmi_protocol::{Quality, TagValue};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    async fn request(state: &Observability, method_path: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut stream, _) = listener.accept().await.unwrap();
        client
            .write_all(format!("{method_path} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes())
            .await
            .unwrap();
        state.handle(&mut stream).await;
        drop(stream);
        let mut response = String::new();
        client.read_to_string(&mut response).await.unwrap();
        response
    }

    #[tokio::test]
    async fn observability_distinguishes_liveness_from_store_and_driver_readiness() {
        let mut config = WebSocketServerConfig {
            store: TagStore::new(),
            project_store: None,
            driver_handles: Default::default(),
            auth: None,
            tls: None,
            limits: Default::default(),
        };
        let observe = |config: &WebSocketServerConfig| {
            Observability::new(config, None, WebSocketMetrics::default())
        };
        let state = observe(&config);
        let missing = request(&state, "GET /readyz").await;
        assert!(missing.starts_with("HTTP/1.1 503") && missing.ends_with("project_store\n"));
        assert!(
            request(&state, "GET /health")
                .await
                .starts_with("HTTP/1.1 200")
        );
        assert!(
            request(&state, "GET /backup")
                .await
                .starts_with("HTTP/1.1 404")
        );
        assert!(
            request(&state, "POST /metrics")
                .await
                .starts_with("HTTP/1.1 405")
        );
        let root = tempfile::tempdir().unwrap();
        let projects = ProjectStore::open(root.path()).unwrap();
        config.project_store = Some(projects.clone());
        let state = observe(&config);
        assert!(
            request(&state, "GET /readyz")
                .await
                .starts_with("HTTP/1.1 200")
        );
        let before = request(&state, "GET /metrics").await;
        assert!(before.contains("\nopenwebhmi_tag_updates_total 0\n"));
        config.store.publish(
            "private/path",
            TagValue::String("private-value".into()),
            Quality::Good,
        );
        let after = request(&state, "GET /metrics").await;
        assert!(after.contains("Content-Type: text/plain; version=0.0.4\r\n"));
        assert!(after.contains("\nopenwebhmi_tag_updates_total 1\n"));
        assert!(!after.contains("private"));
        for name in [
            "websocket_connections",
            "subscriptions",
            "tag_updates_total",
            "tag_messages_dropped_total",
            "driver_connected",
        ] {
            assert!(after.contains(&format!("# HELP openwebhmi_{name} ")));
            assert!(after.contains(&format!("# TYPE openwebhmi_{name} ")));
        }
        let directory = root.path().join("private-project");
        std::fs::create_dir_all(directory.join("views")).unwrap();
        std::fs::write(
            directory.join("project.toml"),
            r#"schema_version = 1
name = "private-project"
[[drivers]]
id = "private-driver"
type = "unsupported"
[drivers.config]
[[tags]]
path = "private-driver/Pressure"
driver = "private-driver"
address = "Pressure"
"#,
        )
        .unwrap();
        config.driver_handles = project::spawn_project(
            projects.load("private-project").unwrap(),
            config.store.clone(),
        )
        .unwrap();
        let offline = observe(&config);
        let response = request(&offline, "GET /readyz").await;
        assert!(response.starts_with("HTTP/1.1 503") && response.ends_with("driver\n"));
        let metrics = request(&offline, "GET /metrics").await;
        assert!(metrics.contains("openwebhmi_driver_connected{slot=\"0\"} 0\n"));
        assert!(!metrics.contains("private"));
        rusqlite::Connection::open(root.path().join("_index.sqlite"))
            .unwrap()
            .execute_batch("DROP TABLE projects")
            .unwrap();
        assert!(
            request(&state, "GET /readyz")
                .await
                .starts_with("HTTP/1.1 503")
        );
    }
}
