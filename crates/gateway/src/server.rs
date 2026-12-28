//! WebSocket server for the Phase 0 gateway.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::Context;
use futures_util::{SinkExt, StreamExt};
use openwebhmi_alarm_engine::{AckError, AlarmEngineHandle, AlarmEvent, AlarmJournal};
use openwebhmi_audit_log::{
    AuditEntry as StoredAuditEntry, AuditEvent, AuditLog, AuditQuery as StoredAuditQuery,
    UserAdminAction, WriteSource,
};
use openwebhmi_auth::{Permission, Role, SessionManager, UserPatch, UserStore, VerifiedSession};
use openwebhmi_backup::{BackupOptions, ImportMode, RestoreOptions};
use openwebhmi_historian::{Aggregation, HistorianStore};
use openwebhmi_project_store::{Component, Project, ProjectStore, RevisionAction};
use openwebhmi_protocol::{
    AlarmState, ArtifactKind, AuthUser, ClientMessage, ServerMessage, TagPath,
};
use openwebhmi_scripting::{ScriptEvent, ScriptHost, ScriptStatus};
use openwebhmi_tag_engine::{TagSnapshot, TagStore};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc::{self, error::TrySendError};
use tokio::sync::{Semaphore, oneshot};
use tokio::task::JoinSet;
use tokio::time::Instant as TokioInstant;
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::accept_hdr_async_with_config;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Error as WebSocketError, Message, error::CapacityError};
use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;
use tracing::{debug, info, warn};

use crate::project::{DriverHandle, DriverHandles, WriteCommand, WriteEnqueueError};

mod commands;
mod limits;

pub use limits::WebSocketLimits;
use limits::{LoginLimiter, LoginRejection};

type OutboundTx = mpsc::Sender<ServerMessage>;
type Forwarder = AbortOnDropHandle<()>;
const OUTBOUND_CAPACITY: usize = 256;
const CLOSE_TIMEOUT: Duration = Duration::from_secs(1);
const MAX_BACKUP_HEADER_BYTES: usize = 32 * 1024;
/// Maximum compressed restore request size when the gateway uses its default configuration.
pub const DEFAULT_BACKUP_MAX_BYTES: usize = 256 * 1024 * 1024;
static DEFAULT_HISTORIAN: OnceLock<HistorianStore> = OnceLock::new();
static DEFAULT_ALARM_JOURNAL: OnceLock<AlarmJournal> = OnceLock::new();
static DEFAULT_ALARM_ENGINE: OnceLock<Arc<Mutex<AlarmEngineHandle>>> = OnceLock::new();
static DEFAULT_SCRIPT_HOST: OnceLock<ScriptHost> = OnceLock::new();
static DEFAULT_AUDIT_LOG: OnceLock<AuditLog> = OnceLock::new();
static BACKUP_DOWNLOADS: OnceLock<Mutex<HashMap<String, BackupDownload>>> = OnceLock::new();

struct BackupDownload {
    project_id: String,
    archive: Vec<u8>,
    expires_at: Instant,
    peer_ip: IpAddr,
}

#[derive(Default)]
struct Subscriptions {
    commands: Option<Forwarder>,
    tags: HashMap<TagPath, Forwarder>,
    projects: HashMap<String, Forwarder>,
    alarms: HashMap<String, Forwarder>,
    scripts: HashMap<String, Forwarder>,
    audit: HashMap<String, Forwarder>,
}

impl Subscriptions {
    async fn clear(&mut self) {
        let tags = std::mem::take(&mut self.tags);
        *self = Self::default();
        stop_tag_forwarders(tags.into_values()).await;
    }

    fn len(&self) -> usize {
        self.tags.len()
            + usize::from(self.commands.is_some())
            + self.projects.len()
            + self.alarms.len()
            + self.scripts.len()
            + self.audit.len()
    }
}

/// Pinned source and report service selected together at Python cutover.
pub struct LiveProject {
    /// Active read-only release.
    pub store: ProjectStore,
    /// Optional calculation on the selected revision.
    pub reports: Vec<Arc<crate::reports::Reports>>,
}

/// Authentication state shared by websocket connections.
#[derive(Clone)]
pub struct AuthContext {
    users: UserStore,
    sessions: SessionManager,
    write_project: Option<String>,
    deployment_project: Option<String>,
    live: Option<Arc<tokio::sync::RwLock<LiveProject>>>,
    reports: Vec<Arc<crate::reports::Reports>>,
    commands: Option<Arc<commands::Policy>>,
}

/// Services and resource limits for a WebSocket listener.
#[derive(Clone)]
pub struct WebSocketServerConfig {
    /// Store used for live tag reads and subscriptions.
    pub store: TagStore,
    /// Optional project source used by project messages.
    pub project_store: Option<ProjectStore>,
    /// Write handles for the gateway's running drivers.
    pub driver_handles: DriverHandles,
    /// Authentication state, when enabled.
    pub auth: Option<AuthContext>,
    /// Optional TLS acceptor for incoming connections.
    pub tls: Option<TlsAcceptor>,
    /// Limits applied to this listener and its connections.
    pub limits: WebSocketLimits,
}

impl AuthContext {
    /// Route project reads and report requests through the active release.
    pub fn with_live_project(mut self, live: Arc<tokio::sync::RwLock<LiveProject>>) -> Self {
        self.live = Some(live);
        self
    }

    /// Attach the active release's report service.
    pub fn with_reports(mut self, reports: Arc<crate::reports::Reports>) -> Self {
        self.reports.push(reports);
        self
    }

    async fn report_session(&self, token: &str) -> Option<VerifiedSession> {
        let session = self.sessions.verify(token).ok()?;
        let users = self.users.clone();
        let name = session.username.clone();
        let user = tokio::task::spawn_blocking(move || users.find_by_username(&name))
            .await
            .ok()?
            .ok()??;
        (user.id == session.user_id && user.roles == session.roles).then_some(session)
    }

    /// Create a websocket auth context.
    pub fn new(users: UserStore, sessions: SessionManager) -> Self {
        Self {
            users,
            sessions,
            write_project: None,
            deployment_project: None,
            live: None,
            reports: Vec::new(),
            commands: None,
        }
    }

    /// Limit writes to views in the project that supplies the gateway's running drivers.
    pub fn with_write_project(mut self, project_id: String) -> Self {
        self.write_project = Some(project_id);
        self
    }

    /// Enable application revisions only for the project loaded from this store.
    pub fn with_deployment_project(mut self, project_id: String) -> Self {
        self.deployment_project = Some(project_id);
        self
    }
}

/// Set the process-wide historian used by websocket `history.read` handlers.
pub fn set_default_historian(historian: HistorianStore) {
    let _ = DEFAULT_HISTORIAN.set(historian);
}

/// Set the process-wide alarm journal used by backup export handlers.
pub fn set_default_alarm_journal(journal: AlarmJournal) {
    let _ = DEFAULT_ALARM_JOURNAL.set(journal);
}

/// Set the process-wide alarm engine used by websocket alarm handlers.
pub fn set_default_alarm_engine(engine: Arc<Mutex<AlarmEngineHandle>>) {
    let _ = DEFAULT_ALARM_ENGINE.set(engine);
}

/// Set the process-wide script host used by websocket script-event handlers.
pub fn set_default_script_host(host: ScriptHost) {
    let _ = DEFAULT_SCRIPT_HOST.set(host);
}

/// Set the process-wide audit log used by websocket audit handlers.
pub fn set_default_audit_log(audit_log: AuditLog) {
    let _ = DEFAULT_AUDIT_LOG.set(audit_log);
}

/// Bind `addr` and serve WebSocket clients forever.
pub async fn run(addr: SocketAddr, store: TagStore) -> anyhow::Result<()> {
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind gateway listener at {addr}"))?;
    serve(listener, store).await
}

/// Bind `addr` and serve WebSocket clients with driver write handles.
pub async fn run_with_driver_handles(
    addr: SocketAddr,
    store: TagStore,
    driver_handles: DriverHandles,
) -> anyhow::Result<()> {
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind gateway listener at {addr}"))?;
    serve_with_driver_handles(listener, store, driver_handles).await
}

/// Bind `addr` and serve WebSocket clients with project-store protocol support.
pub async fn run_with_project_store(
    addr: SocketAddr,
    store: TagStore,
    project_store: ProjectStore,
) -> anyhow::Result<()> {
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind gateway listener at {addr}"))?;
    serve_with_project_store(listener, store, project_store).await
}

/// Serve WebSocket clients from an already-bound listener.
pub async fn serve(listener: TcpListener, store: TagStore) -> anyhow::Result<()> {
    serve_inner(listener, store, None, DriverHandles::new(), None).await
}

/// Serve WebSocket clients with driver write handles.
pub async fn serve_with_driver_handles(
    listener: TcpListener,
    store: TagStore,
    driver_handles: DriverHandles,
) -> anyhow::Result<()> {
    serve_inner(listener, store, None, driver_handles, None).await
}

/// Serve WebSocket clients with project-store protocol support.
pub async fn serve_with_project_store(
    listener: TcpListener,
    store: TagStore,
    project_store: ProjectStore,
) -> anyhow::Result<()> {
    serve_inner(
        listener,
        store,
        Some(project_store),
        DriverHandles::new(),
        None,
    )
    .await
}

/// Serve WebSocket clients with project-store protocol and driver write handles.
pub async fn serve_with_project_store_and_driver_handles(
    listener: TcpListener,
    store: TagStore,
    project_store: ProjectStore,
    driver_handles: DriverHandles,
) -> anyhow::Result<()> {
    serve_inner(listener, store, Some(project_store), driver_handles, None).await
}

/// Serve WebSocket clients with auth enabled.
pub async fn serve_with_auth(
    listener: TcpListener,
    store: TagStore,
    auth: AuthContext,
) -> anyhow::Result<()> {
    serve_inner(listener, store, None, DriverHandles::new(), Some(auth)).await
}

/// Serve WebSocket clients with project-store protocol, driver handles, and auth.
pub async fn serve_with_project_store_driver_handles_and_auth(
    listener: TcpListener,
    store: TagStore,
    project_store: Option<ProjectStore>,
    driver_handles: DriverHandles,
    auth: AuthContext,
) -> anyhow::Result<()> {
    serve_inner(listener, store, project_store, driver_handles, Some(auth)).await
}

/// Serve WebSocket clients with shutdown-aware connection task registration.
///
/// Cancel-safe: dropping this future stops accepting new sockets; already
/// spawned handlers stay registered in the caller's JoinSet.
pub async fn serve_with_project_store_driver_handles_auth_and_shutdown(
    listener: TcpListener,
    store: TagStore,
    project_store: Option<ProjectStore>,
    driver_handles: DriverHandles,
    auth: AuthContext,
    shutdown: CancellationToken,
    tasks: &mut tokio::task::JoinSet<()>,
) -> anyhow::Result<()> {
    serve_websocket(
        listener,
        WebSocketServerConfig {
            store,
            project_store,
            driver_handles,
            auth: Some(auth),
            tls: None,
            limits: WebSocketLimits::default(),
        },
        shutdown,
        tasks,
    )
    .await
}

/// Serve backup/restore HTTP side-channel requests from an already-bound listener.
pub async fn serve_backup_http(
    listener: TcpListener,
    project_store: ProjectStore,
    auth: AuthContext,
    tls: Option<TlsAcceptor>,
    max_body_bytes: usize,
) -> anyhow::Result<()> {
    let local_addr = listener
        .local_addr()
        .context("failed to read backup listener local addr")?;
    info!(%local_addr, tls = tls.is_some(), "backup HTTP side-channel listening");

    loop {
        let (stream, peer_addr) = listener.accept().await.context("accept failed")?;
        let project_store = project_store.clone();
        let auth = auth.clone();
        let tls = tls.clone();
        tokio::spawn(async move {
            if let Some(acceptor) = tls {
                match acceptor.accept(stream).await {
                    Ok(stream) => {
                        serve_backup_connection(
                            stream,
                            peer_addr,
                            project_store,
                            auth,
                            max_body_bytes,
                        )
                        .await;
                    }
                    Err(err) => debug!(%peer_addr, error = %err, "backup TLS handshake failed"),
                }
            } else {
                serve_backup_connection(stream, peer_addr, project_store, auth, max_body_bytes)
                    .await;
            }
        });
    }
}

async fn serve_inner(
    listener: TcpListener,
    store: TagStore,
    project_store: Option<ProjectStore>,
    driver_handles: DriverHandles,
    auth: Option<AuthContext>,
) -> anyhow::Result<()> {
    let shutdown = CancellationToken::new();
    let mut tasks = JoinSet::new();
    serve_websocket(
        listener,
        WebSocketServerConfig {
            store,
            project_store,
            driver_handles,
            auth,
            tls: None,
            limits: WebSocketLimits::default(),
        },
        shutdown,
        &mut tasks,
    )
    .await
}

/// Serve WebSocket clients with optional TLS and configured resource limits.
///
/// Cancel-safe: dropping this future stops accepting sockets. Connection tasks
/// remain in the caller's JoinSet and observe the shared shutdown token.
pub async fn serve_websocket(
    listener: TcpListener,
    config: WebSocketServerConfig,
    shutdown: CancellationToken,
    tasks: &mut JoinSet<()>,
) -> anyhow::Result<()> {
    config.limits.validate()?;
    let admissions = Arc::new(Semaphore::new(config.limits.max_connections as usize));
    let logins = LoginLimiter::new(config.limits);
    let local_addr = listener
        .local_addr()
        .context("failed to read listener local addr")?;
    info!(%local_addr, tls = config.tls.is_some(), "gateway listening");

    loop {
        let (stream, peer_addr) = tokio::select! {
            _ = shutdown.cancelled() => return Ok(()),
            result = tasks.join_next(), if !tasks.is_empty() => {
                if let Some(Err(err)) = result {
                    warn!(error = %err, "connection task failed");
                }
                continue;
            }
            result = listener.accept() => result.context("accept failed")?,
        };
        let Ok(admission) = admissions.clone().try_acquire_owned() else {
            debug!(%peer_addr, "WebSocket connection limit reached");
            continue;
        };
        let deadline = TokioInstant::now() + config.limits.handshake_timeout();
        let config = config.clone();
        let logins = logins.clone();
        let shutdown = shutdown.clone();

        tasks.spawn(async move {
            let _admission = admission;
            let result = if let Some(acceptor) = config.tls.clone() {
                let stream = tokio::select! {
                    _ = shutdown.cancelled() => return,
                    result = tokio::time::timeout_at(deadline, acceptor.accept(stream)) => {
                        match result {
                            Ok(Ok(stream)) => stream,
                            Ok(Err(err)) => {
                                debug!(%peer_addr, error = %err, "TLS handshake failed");
                                return;
                            }
                            Err(_) => return,
                        }
                    }
                };
                handle_websocket(stream, peer_addr, config, logins, shutdown, deadline).await
            } else {
                handle_websocket(stream, peer_addr, config, logins, shutdown, deadline).await
            };
            if let Err(err) = result {
                debug!(%peer_addr, error = %err, "WebSocket connection failed");
            }
        });
    }
}

/// Handle one accepted websocket stream.
///
/// Cancel-safe: dropping this future closes the WebSocket; when the shutdown
/// token fires normally, the writer attempts a 1001 close frame first.
pub async fn handle_connection<S>(
    stream: S,
    peer_addr: SocketAddr,
    store: TagStore,
    project_store: Option<ProjectStore>,
    driver_handles: DriverHandles,
    auth: Option<AuthContext>,
    shutdown: CancellationToken,
) -> anyhow::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let limits = WebSocketLimits::default();
    handle_websocket(
        stream,
        peer_addr,
        WebSocketServerConfig {
            store,
            project_store,
            driver_handles,
            auth,
            tls: None,
            limits,
        },
        LoginLimiter::new(limits),
        shutdown,
        TokioInstant::now() + limits.handshake_timeout(),
    )
    .await
}

#[expect(
    clippy::result_large_err,
    reason = "WebSocket handshake callback uses the upstream HTTP response error type"
)]
async fn handle_websocket<S>(
    stream: S,
    peer_addr: SocketAddr,
    config: WebSocketServerConfig,
    logins: Arc<LoginLimiter>,
    shutdown: CancellationToken,
    deadline: TokioInstant,
) -> anyhow::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let WebSocketServerConfig {
        store,
        project_store,
        driver_handles,
        auth,
        limits,
        ..
    } = config;
    let token = Arc::new(Mutex::new(None::<String>));
    let token_for_callback = token.clone();
    let capture_token = move |request: &Request, response: Response| {
        if let Some(value) = query_token(request.uri().query())
            && let Ok(mut token) = token_for_callback.lock()
        {
            *token = Some(value.to_string());
        }
        Ok(response)
    };
    let max_bytes = Some(limits.max_message_bytes as usize);
    let websocket_config = WebSocketConfig::default()
        .max_message_size(max_bytes)
        .max_frame_size(max_bytes);
    let handshake = accept_hdr_async_with_config(stream, capture_token, Some(websocket_config));
    let ws = tokio::select! {
        biased;
        _ = shutdown.cancelled() => return Ok(()),
        _ = tokio::time::sleep_until(deadline) => return Ok(()),
        result = handshake => result.context("websocket handshake failed")?,
    };
    info!(%peer_addr, "websocket connected");

    let (mut sink, mut incoming) = ws.split();
    let (out_tx, mut out_rx) = mpsc::channel::<ServerMessage>(OUTBOUND_CAPACITY);
    let (close_tx, mut close_rx) = oneshot::channel::<(CloseFrame, Option<ServerMessage>)>();

    let writer_shutdown = shutdown.clone();
    let mut writer = AbortOnDropHandle::new(tokio::spawn(async move {
        let close = loop {
            tokio::select! {
                biased;
                _ = writer_shutdown.cancelled() => {
                    break Some(CloseFrame {
                        code: CloseCode::Away,
                        reason: "gateway shutting down".into(),
                    });
                }
                result = &mut close_rx => {
                    let Ok((frame, notice)) = result else { break None };
                    if let Some(notice) = notice && let Ok(json) = serde_json::to_string(&notice) {
                        let _ = sink.send(Message::Text(json.into())).await;
                    }
                    break Some(frame);
                }
                message = out_rx.recv() => {
                    let Some(message) = message else {
                        break None;
                    };
                    let json = match serde_json::to_string(&message) {
                        Ok(json) => json,
                        Err(err) => {
                            warn!(error = %err, "failed to serialize server message");
                            continue;
                        }
                    };

                    if let Err(err) = sink.send(Message::Text(json.into())).await {
                        debug!(error = %err, "failed to send websocket message");
                        break None;
                    }
                }
            }
        };
        if let Some(frame) = close {
            let _ =
                tokio::time::timeout(CLOSE_TIMEOUT, sink.send(Message::Close(Some(frame)))).await;
        }
    }));

    let token = token.lock().ok().and_then(|token| token.clone());
    let authentication_deadline = tokio::time::sleep_until(deadline);
    tokio::pin!(authentication_deadline);
    let mut session = match (&auth, token.as_deref()) {
        (Some(auth), Some(token)) => match auth.sessions.verify_with_lifetime(token) {
            Ok((session, lifetime)) => {
                let expires = TokioInstant::now()
                    .checked_add(lifetime)
                    .context("invalid session lifetime")?;
                authentication_deadline.as_mut().reset(expires);
                Some(session)
            }
            Err(err) => {
                debug!(error = %err, "websocket session token rejected");
                try_send_message(
                    &out_tx,
                    ServerMessage::Error {
                        code: "auth.required".to_string(),
                        message: "session token is invalid or expired".to_string(),
                    },
                );
                drop(out_tx);
                let _ = tokio::time::timeout_at(deadline, &mut writer).await;
                return Ok(());
            }
        },
        _ => None,
    };
    let mut command_token = token;
    let mut command_offer = None;
    let mut open_views: Option<OpenProjectViews> = None;
    let mut subscriptions = Subscriptions::default();
    let mut close_notice = None;
    let mut shutdown_requested = false;
    let mut close_frame = None;
    loop {
        let item = tokio::select! {
            biased;
            _ = shutdown.cancelled() => {
                shutdown_requested = true;
                break;
            }
            _ = &mut authentication_deadline, if auth.is_some() => {
                if session.is_some() {
                    close_notice = Some(ServerMessage::Error {
                        code: "auth.required".into(),
                        message: "session expired".into(),
                    });
                    close_frame = Some(CloseFrame {
                        code: CloseCode::Policy,
                        reason: "session expired".into(),
                    });
                }
                break;
            },
            item = incoming.next() => item,
        };
        let Some(item) = item else {
            break;
        };
        let message = match item {
            Ok(message) => message,
            Err(err) => {
                if matches!(
                    err,
                    WebSocketError::Capacity(CapacityError::MessageTooLong { .. })
                ) {
                    close_frame = Some(CloseFrame {
                        code: CloseCode::Size,
                        reason: "WebSocket message exceeds configured limit".into(),
                    });
                }
                info!(%peer_addr, error = %err, "websocket receive error");
                break;
            }
        };

        if message.is_close() {
            info!(%peer_addr, "websocket closed");
            break;
        }

        if message.is_binary() {
            try_send_message(
                &out_tx,
                ServerMessage::Error {
                    code: "protocol.binary_unsupported".to_string(),
                    message: "v1 uses JSON only".to_string(),
                },
            );
            continue;
        }

        if !message.is_text() {
            continue;
        }

        let text = message.into_text().context("text frame was not utf-8")?;
        let client_message = match serde_json::from_str::<ClientMessage>(&text) {
            Ok(message) => message,
            Err(err) => {
                try_send_message(
                    &out_tx,
                    ServerMessage::Error {
                        code: "protocol.parse".to_string(),
                        message: err.to_string(),
                    },
                );
                continue;
            }
        };

        let live = auth.as_ref().and_then(|context| context.live.as_ref());
        let project_store = match live {
            Some(current) => Some(current.read().await.store.clone()),
            None => project_store.clone(),
        };
        let remaining_subscriptions =
            limits.max_subscriptions_per_connection as usize - subscriptions.len();
        match client_message {
            ClientMessage::AuthLogin { username, password } => {
                let Some(auth) = auth.as_ref() else {
                    send_error(&out_tx, "auth.unavailable", "auth is not enabled".into());
                    continue;
                };
                // The user store accepts usernames of at most 64 bytes.
                if username.len() > 64 {
                    send_login_failure(&out_tx, "invalid username or password");
                    continue;
                }
                let attempt = match logins.begin(peer_addr.ip().to_canonical(), &username) {
                    Ok(attempt) => attempt,
                    Err(rejection) => {
                        let reason = match rejection {
                            LoginRejection::Locked => {
                                "too many failed login attempts; try again later"
                            }
                            LoginRejection::Busy => {
                                "login temporarily unavailable; try again later"
                            }
                        };
                        send_login_failure(&out_tx, reason);
                        continue;
                    }
                };
                let users = auth.users.clone();
                let verification = AbortOnDropHandle::new(tokio::task::spawn_blocking(move || {
                    let result = users.authenticate(&username, &password);
                    let success = matches!(result, Ok(Some(_)));
                    let locked = attempt.finish(success);
                    let reason = match &result {
                        _ if locked => Some("temporary login lockout started".into()),
                        Ok(Some(_)) => None,
                        Ok(None) => Some("invalid username or password".into()),
                        Err(err) => Some(err.to_string()),
                    };
                    append_audit(
                        None,
                        peer_addr,
                        AuditEvent::AuthLogin {
                            username,
                            success,
                            reason,
                        },
                    );
                    result
                }));
                let auth_result = tokio::select! {
                    biased;
                    _ = shutdown.cancelled() => {
                        shutdown_requested = true;
                        break;
                    }
                    _ = &mut authentication_deadline => continue,
                    result = verification => result,
                };
                let auth_result = match auth_result {
                    Ok(result) => result,
                    Err(err) => {
                        warn!(error = %err, "auth login task failed");
                        send_error(&out_tx, "auth.unavailable", "internal auth error".into());
                        continue;
                    }
                };
                match auth_result {
                    Ok(Some(user)) => {
                        let issued = auth
                            .sessions
                            .issue(&user.id, &user.username, &user.roles)
                            .and_then(|token| {
                                auth.sessions
                                    .verify_with_lifetime(&token)
                                    .map(|(session, lifetime)| (token, session, lifetime))
                            });
                        match issued {
                            Ok((token, verified, lifetime)) => {
                                let expires = TokioInstant::now()
                                    .checked_add(lifetime)
                                    .context("invalid session lifetime")?;
                                authentication_deadline.as_mut().reset(expires);
                                let roles = user
                                    .roles
                                    .iter()
                                    .map(ToString::to_string)
                                    .collect::<Vec<_>>();
                                let user_id = user.id.clone();
                                command_token = Some(token.clone());
                                command_offer = None;
                                subscriptions.commands = None;
                                open_views = None;
                                if session.as_ref().is_some_and(|current| {
                                    current.user_id != user_id || current.roles != user.roles
                                }) {
                                    subscriptions.clear().await;
                                }
                                session = Some(verified);
                                try_send_message(
                                    &out_tx,
                                    ServerMessage::AuthResult {
                                        session_token: Some(token),
                                        user_id: Some(user_id),
                                        roles,
                                        error: None,
                                    },
                                );
                            }
                            Err(err) => send_error(&out_tx, "auth.session", err.to_string()),
                        }
                    }
                    Ok(None) => {
                        send_login_failure(&out_tx, "invalid username or password");
                    }
                    Err(err) => send_error(&out_tx, "auth.login", err.to_string()),
                }
            }
            ClientMessage::AuthLogout => {
                if let Some(session) = session.take() {
                    append_audit(
                        Some(&session),
                        peer_addr,
                        AuditEvent::AuthLogout {
                            username: session.username.clone(),
                        },
                    );
                    authentication_deadline
                        .as_mut()
                        .reset(TokioInstant::now() + limits.handshake_timeout());
                }
                command_token = None;
                command_offer = None;
                open_views = None;
                if auth.is_some() {
                    subscriptions.clear().await;
                }
                try_send_message(
                    &out_tx,
                    ServerMessage::AuthResult {
                        session_token: None,
                        user_id: None,
                        roles: Vec::new(),
                        error: None,
                    },
                );
            }
            ClientMessage::AlarmSubscribe {
                project_id,
                priority_min,
                priority_max,
            } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::ReadTags,
                ) {
                    continue;
                }
                let Some(engine) = DEFAULT_ALARM_ENGINE.get() else {
                    send_error(
                        &out_tx,
                        "alarm.unavailable",
                        "alarm engine is not enabled".into(),
                    );
                    continue;
                };
                if subscriptions.alarms.contains_key(&project_id)
                    || !subscription_fits(&out_tx, remaining_subscriptions, 1).await?
                {
                    continue;
                }
                let engine = engine.clone();
                let requested = project_id.clone();
                let subscription = tokio::task::spawn_blocking(move || {
                    let engine = engine.lock().ok()?;
                    if !engine.project_id().is_empty() && engine.project_id() != requested {
                        return None;
                    }
                    engine.subscribe_with_snapshot().ok()
                })
                .await;
                let (initial, rx) = match subscription {
                    Ok(Some(subscription)) => subscription,
                    _ => {
                        send_error(
                            &out_tx,
                            "alarm.unavailable",
                            "alarm project unavailable".into(),
                        );
                        continue;
                    }
                };
                let handle = spawn_alarm_forwarder(
                    project_id.clone(),
                    initial,
                    rx,
                    priority_min.unwrap_or(1),
                    priority_max.unwrap_or(5),
                    out_tx.clone(),
                );
                subscriptions.alarms.insert(project_id, handle);
            }
            ClientMessage::AlarmAck {
                alarm_id,
                occurrence_id,
                note,
            } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::WriteTags,
                ) {
                    continue;
                }
                let Some(engine) = DEFAULT_ALARM_ENGINE.get() else {
                    send_error(
                        &out_tx,
                        "alarm.unavailable",
                        "alarm engine is not enabled".into(),
                    );
                    continue;
                };
                let Some(occurrence_id) = occurrence_id.filter(|id| !id.trim().is_empty()) else {
                    send_error(
                        &out_tx,
                        "alarm.occurrence_required",
                        "select an alarm occurrence before acknowledging".into(),
                    );
                    continue;
                };
                let engine = engine.clone();
                let Some(who) = session.as_ref().map(|session| session.username.clone()) else {
                    send_error(
                        &out_tx,
                        "auth.required",
                        "alarm acknowledgment requires a signed-in operator".into(),
                    );
                    continue;
                };
                let ack_result = tokio::task::spawn_blocking(move || match engine.lock() {
                    Ok(engine) => engine.ack_occurrence(&alarm_id, &occurrence_id, &who, note),
                    Err(_) => Err(AckError::Journal),
                })
                .await;
                match ack_result {
                    Ok(Ok(())) => {}
                    Ok(Err(err @ AckError::Stale)) => {
                        send_error(&out_tx, "alarm.stale", err.to_string())
                    }
                    Ok(Err(err @ AckError::Journal)) => {
                        send_error(&out_tx, "alarm.journal", err.to_string())
                    }
                    Err(err) => {
                        warn!(error = %err, "alarm ack task failed");
                        send_error(&out_tx, "alarm.ack", "internal alarm error".into());
                    }
                }
            }
            ClientMessage::ScriptSubscribe { project_id } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::AuthorProject,
                ) {
                    continue;
                }
                let Some(host) = DEFAULT_SCRIPT_HOST.get() else {
                    send_error(
                        &out_tx,
                        "script.unavailable",
                        "script host is not enabled".into(),
                    );
                    continue;
                };
                if subscriptions.scripts.contains_key(&project_id)
                    || !subscription_fits(&out_tx, remaining_subscriptions, 1).await?
                {
                    continue;
                }
                let handle = spawn_script_event_forwarder(
                    project_id.clone(),
                    host.subscribe_events(),
                    out_tx.clone(),
                );
                subscriptions.scripts.insert(project_id, handle);
            }
            ClientMessage::ScriptUnsubscribe { project_id } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::AuthorProject,
                ) {
                    continue;
                }
                subscriptions.scripts.remove(&project_id);
            }
            ClientMessage::TagSubscribe { paths } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::ReadTags,
                ) {
                    continue;
                }
                let mut distinct = HashSet::new();
                for path in &paths {
                    if !subscriptions.tags.contains_key(path) {
                        distinct.insert(path);
                    }
                    if distinct.len() > remaining_subscriptions {
                        break;
                    }
                }
                if !subscription_fits(&out_tx, remaining_subscriptions, distinct.len()).await? {
                    continue;
                }
                for path in paths {
                    if subscriptions.tags.contains_key(&path) {
                        continue;
                    }

                    let handle = spawn_forwarder(path.clone(), store.clone(), out_tx.clone());
                    subscriptions.tags.insert(path, handle);
                }
            }
            ClientMessage::TagUnsubscribe { paths } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::ReadTags,
                ) {
                    continue;
                }
                stop_tag_forwarders(
                    paths
                        .into_iter()
                        .filter_map(|path| subscriptions.tags.remove(&path)),
                )
                .await;
            }
            ClientMessage::ReportRequest(request) => {
                let result = async {
                    let denied = "Report access denied";
                    let context = auth.as_ref().ok_or(denied)?;

                    let caller = context
                        .report_session(command_token.as_deref().ok_or(denied)?)
                        .await
                        .ok_or(denied)?;
                    let selection;
                    let reports = if let Some(live) = live {
                        selection = live.read().await;
                        &selection.reports
                    } else {
                        &context.reports
                    };
                    crate::reports::Reports::route(
                        reports,
                        &caller,
                        &request.project_id,
                        request.job_id.as_deref(),
                        request.command,
                    )
                    .await
                }
                .await;
                let (report, error) = match result {
                    Ok(snapshot) => (Some(snapshot), None),
                    Err(reason) => (None, Some(reason.to_owned())),
                };
                try_send_message(
                    &out_tx,
                    ServerMessage::ReportResult {
                        request_id: request.request_id,
                        project_id: request.project_id,
                        report,
                        error,
                    },
                );
            }
            command @ (ClientMessage::CommandRequest(_)
            | ClientMessage::CommandSetpoint(_)
            | ClientMessage::CommandWatch(_)
            | ClientMessage::CommandLookup(_)) => {
                let Some(auth) = auth.as_ref().filter(|auth| auth.commands.is_some()) else {
                    if matches!(command, ClientMessage::CommandWatch(_)) {
                        continue;
                    }
                    send_error(
                        &out_tx,
                        "command.disabled",
                        "machine commands are disabled".into(),
                    );
                    continue;
                };
                let connection = commands::Connection {
                    auth,
                    session: session.as_ref(),
                    token: command_token.as_deref(),
                    peer: peer_addr,
                    store: project_store.as_ref(),
                    drivers: &driver_handles,
                    out: &out_tx,
                };
                match command {
                    ClientMessage::CommandWatch(request) => {
                        if subscriptions.commands.is_some()
                            || subscription_fits(&out_tx, remaining_subscriptions, 1).await?
                        {
                            subscriptions.commands =
                                connection.watch(command_offer.as_ref(), request).await;
                        }
                    }
                    ClientMessage::CommandLookup(request) => {
                        connection.lookup(command_offer.as_ref(), request).await
                    }
                    ClientMessage::CommandRequest(request) => {
                        connection.handle(&mut command_offer, request, None).await
                    }
                    ClientMessage::CommandSetpoint(input) => {
                        let request = openwebhmi_protocol::CommandRequest {
                            request_id: input.request_id.clone(),
                            action: input.action.clone(),
                        };
                        connection
                            .handle(&mut command_offer, request, Some(input))
                            .await;
                    }
                    _ => {}
                }
            }
            ClientMessage::TagWrite { path, value } => {
                if auth.as_ref().is_some_and(|auth| auth.commands.is_some()) {
                    send_error(
                        &out_tx,
                        "auth.forbidden",
                        "raw writes disabled by command policy".into(),
                    );
                    continue;
                }
                if !authorize_write(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    project_store.as_ref(),
                    &mut open_views,
                    &path,
                )
                .await
                {
                    continue;
                }
                handle_tag_write(
                    &out_tx,
                    &driver_handles,
                    session.as_ref(),
                    peer_addr,
                    path,
                    value,
                );
            }
            ClientMessage::Ping => {
                try_send_message(&out_tx, ServerMessage::Pong);
            }
            ClientMessage::ProjectSubscribe { project_id } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::ReadViews,
                ) {
                    continue;
                }
                let Some(project_store) = project_store.clone() else {
                    send_unavailable(&out_tx);
                    continue;
                };
                if subscriptions.projects.contains_key(&project_id)
                    || !subscription_fits(&out_tx, remaining_subscriptions, 1).await?
                {
                    continue;
                }
                let handle = spawn_project_change_forwarder(
                    project_id.clone(),
                    project_store,
                    out_tx.clone(),
                );
                subscriptions.projects.insert(project_id, handle);
            }
            ClientMessage::ProjectUnsubscribe { project_id } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::ReadViews,
                ) {
                    continue;
                }
                subscriptions.projects.remove(&project_id);
            }
            ClientMessage::ProjectLoad { project_id } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::ReadViews,
                ) {
                    continue;
                }
                let Some(project_store) = project_store.as_ref() else {
                    send_unavailable(&out_tx);
                    continue;
                };
                match load_project_view_source(project_store, &project_id).await {
                    Ok(project) => {
                        let version = project.version;
                        match serde_json::to_value(project) {
                            Ok(project) => try_send_message(
                                &out_tx,
                                ServerMessage::ProjectSnapshot { project, version },
                            ),
                            Err(err) => send_error(&out_tx, "project.serialize", err.to_string()),
                        }
                    }
                    Err(err) => send_error(&out_tx, "project.load", err.to_string()),
                }
            }
            ClientMessage::HistoryRead {
                request_id,
                tag_path,
                t_start_ms,
                t_end_ms,
                aggregation,
                max_points,
            } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::ReadTags,
                ) {
                    continue;
                }
                let Some(historian) = DEFAULT_HISTORIAN.get() else {
                    send_error(
                        &out_tx,
                        "history.unavailable",
                        "historian is not enabled".into(),
                    );
                    continue;
                };
                let aggregation = match Aggregation::from_str(&aggregation) {
                    Ok(aggregation) => aggregation,
                    Err(err) => {
                        send_error(&out_tx, "history.aggregation", err.to_string());
                        continue;
                    }
                };
                let historian = historian.clone();
                let read_tag_path = tag_path.clone();
                let read_result = tokio::task::spawn_blocking(move || {
                    historian.read(
                        &read_tag_path,
                        t_start_ms,
                        t_end_ms,
                        aggregation,
                        max_points,
                    )
                })
                .await;
                let read_result = match read_result {
                    Ok(result) => result,
                    Err(err) => {
                        warn!(error = %err, "history read task failed");
                        send_error(
                            &out_tx,
                            "history.unavailable",
                            "internal historian error".into(),
                        );
                        continue;
                    }
                };
                match read_result {
                    Ok(points) => try_send_message(
                        &out_tx,
                        ServerMessage::HistoryResult {
                            request_id,
                            tag_path,
                            points: points
                                .into_iter()
                                .map(|point| openwebhmi_protocol::HistoryPoint {
                                    ts_ms: point.ts_ms,
                                    value: point.value,
                                    quality: point.quality,
                                })
                                .collect(),
                        },
                    ),
                    Err(err) => send_error(&out_tx, "history.read", err.to_string()),
                }
            }
            ClientMessage::ProjectDeploy {
                request_id,
                project_id,
                action,
                version,
                generation,
                application,
            } => {
                let result = match (&session, &project_store, &auth) {
                    (Some(user), Some(store), Some(context))
                        if context.deployment_project.as_ref() == Some(&project_id)
                            && user.roles.contains(&Role::Administrator) =>
                    {
                        let store = store.clone();
                        let actor = user.username.clone();
                        let id = project_id.clone();
                        tokio::task::spawn_blocking(move || {
                            store.deploy(&id, &actor, action, version, generation, application)
                        })
                        .await
                        .map_err(|_| "Deployment task failed. Review before retrying".to_string())
                        .and_then(|result| result.map_err(|error| error.to_string()))
                    }
                    _ => Err("permission denied or inactive project".to_string()),
                };
                let (state, error) = match result {
                    Ok(state) => (Some(Box::new(state)), None),
                    Err(message) => (None, Some(message)),
                };
                try_send_message(
                    &out_tx,
                    ServerMessage::ProjectDeployResult {
                        request_id,
                        project_id,
                        state,
                        error,
                    },
                );
            }
            ClientMessage::ProjectRevision {
                request_id,
                project_id,
                action,
                version,
                generation,
                views,
            } => {
                let activation =
                    matches!(action, RevisionAction::Publish | RevisionAction::Rollback);
                let result = match (&session, &project_store) {
                    (Some(user), Some(store))
                        if auth.is_some()
                            && user
                                .roles
                                .iter()
                                .any(|role| role.allows(Permission::AuthorProject))
                            && (!activation || user.roles.contains(&Role::Administrator)) =>
                    {
                        let store = store.clone();
                        let actor = user.username.clone();
                        let id = project_id.clone();
                        tokio::task::spawn_blocking(move || {
                            store.revise(&id, &actor, action, version, generation, views)
                        })
                        .await
                        .map_err(|_| "Revision task failed. Review before retrying".to_string())
                        .and_then(|result| result.map_err(|err| err.to_string()))
                    }
                    _ => Err("permission denied".to_string()),
                };
                let (state, error) = match result {
                    Ok(state) => (Some(state), None),
                    Err(message) => (None, Some(message)),
                };
                try_send_message(
                    &out_tx,
                    ServerMessage::ProjectRevisionResult {
                        request_id,
                        project_id,
                        state,
                        error,
                    },
                );
            }
            ClientMessage::ProjectSaveView {
                request_id,
                project_id,
                base,
                view,
            } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::AuthorProject,
                ) {
                    continue;
                }
                let Some(store) = project_store.clone() else {
                    send_unavailable(&out_tx);
                    continue;
                };
                let artifact_kind = format!(
                    "{:?}",
                    ArtifactKind::View {
                        id: view.id.clone()
                    }
                );
                let sender = out_tx.clone();
                let id = project_id.clone();
                let receipt_id = request_id.clone();
                let result = tokio::task::spawn_blocking(move || {
                    store.save_view_with_receipt(&id, base.as_deref(), &view, |version| {
                        try_send_message(
                            &sender,
                            ServerMessage::ProjectSaveResult {
                                request_id: Some(receipt_id),
                                project_id: id.clone(),
                                version,
                            },
                        )
                    })
                })
                .await;
                match result {
                    Ok(Ok(_)) => append_audit(
                        session.as_ref(),
                        peer_addr,
                        AuditEvent::ProjectSave {
                            project_id,
                            artifact_kind,
                        },
                    ),
                    failure => try_send_message(
                        &out_tx,
                        ServerMessage::ProjectSaveRejected {
                            request_id,
                            message: match failure {
                                Ok(Err(error)) => error.to_string(),
                                _ => "Screen save interrupted. Reload before retrying.".into(),
                            },
                        },
                    ),
                }
            }
            ClientMessage::ProjectSaveArtifact {
                request_id,
                project_id,
                artifact,
                body,
            } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::AuthorProject,
                ) {
                    continue;
                }
                let Some(project_store) = project_store.as_ref() else {
                    send_unavailable(&out_tx);
                    continue;
                };
                let artifact_kind = format!("{artifact:?}");
                let conditional = matches!(artifact, ArtifactKind::ScriptSource { .. })
                    && body.get("base_source").is_some();
                let rejection_id = request_id.clone().filter(|_| conditional);
                let store = project_store.clone();
                let id = project_id.clone();
                let sender = out_tx.clone();
                let result = tokio::task::spawn_blocking(move || {
                    store.save_with_receipt(&id, artifact, body, |version| {
                        try_send_message(
                            &sender,
                            ServerMessage::ProjectSaveResult {
                                request_id,
                                project_id: id.clone(),
                                version,
                            },
                        )
                    })
                })
                .await;
                let Ok(result) = result else {
                    send_error(
                        &out_tx,
                        "project.task",
                        "Project operation interrupted. Reload before retrying".into(),
                    );
                    continue;
                };
                match result {
                    Ok(_) => append_audit(
                        session.as_ref(),
                        peer_addr,
                        AuditEvent::ProjectSave {
                            project_id,
                            artifact_kind,
                        },
                    ),
                    Err(err) => match rejection_id {
                        Some(request_id) => try_send_message(
                            &out_tx,
                            ServerMessage::ProjectSaveRejected {
                                request_id,
                                message: err.to_string(),
                            },
                        ),
                        None => send_error(&out_tx, "project.save_artifact", err.to_string()),
                    },
                }
            }
            ClientMessage::ProjectReadArtifact {
                request_id,
                project_id,
                artifact,
            } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::ReadViews,
                ) {
                    continue;
                }
                let Some(project_store) = project_store.as_ref() else {
                    send_unavailable(&out_tx);
                    continue;
                };
                let store = project_store.clone();
                let id = project_id.clone();
                let kind = artifact.clone();
                let result =
                    tokio::task::spawn_blocking(move || store.read_artifact(&id, kind)).await;
                let Ok(result) = result else {
                    send_error(
                        &out_tx,
                        "project.task",
                        "Project operation interrupted. Reload before retrying".into(),
                    );
                    continue;
                };
                match result {
                    Ok(body) => try_send_message(
                        &out_tx,
                        ServerMessage::ProjectArtifact {
                            request_id,
                            project_id,
                            artifact,
                            body: body.unwrap_or(serde_json::Value::Null),
                        },
                    ),
                    Err(err) => send_error(&out_tx, "project.read_artifact", err.to_string()),
                }
            }
            ClientMessage::ProjectDeleteArtifact {
                request_id,
                project_id,
                artifact,
            } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::AuthorProject,
                ) {
                    continue;
                }
                let Some(project_store) = project_store.as_ref() else {
                    send_unavailable(&out_tx);
                    continue;
                };
                let store = project_store.clone();
                let id = project_id.clone();
                let kind = artifact.clone();
                let result =
                    tokio::task::spawn_blocking(move || store.delete_artifact(&id, kind)).await;
                let Ok(result) = result else {
                    send_error(
                        &out_tx,
                        "project.task",
                        "Project operation interrupted. Reload before retrying".into(),
                    );
                    continue;
                };
                match result {
                    Ok(()) => try_send_message(
                        &out_tx,
                        ServerMessage::ProjectDeleteResult {
                            request_id,
                            project_id,
                            artifact,
                        },
                    ),
                    Err(err) => send_error(&out_tx, "project.delete_artifact", err.to_string()),
                }
            }
            ClientMessage::ProjectExport {
                request_id,
                project_id,
                include_historian,
                include_alarm_journal,
            } => {
                if !authorize_admin(&out_tx, auth.as_ref(), session.as_ref()) {
                    continue;
                }
                let Some(project_store) = project_store.as_ref() else {
                    send_unavailable(&out_tx);
                    continue;
                };
                let mut options = BackupOptions::default();
                options.historian_store = include_historian
                    .then(|| DEFAULT_HISTORIAN.get().cloned())
                    .flatten();
                options.alarm_journal = include_alarm_journal
                    .then(|| DEFAULT_ALARM_JOURNAL.get().cloned())
                    .flatten();
                options.audit_log = DEFAULT_AUDIT_LOG.get().cloned();
                options.user = session.as_ref().map(|session| session.username.clone());
                let export_project_store = project_store.clone();
                let export_project_id = project_id.clone();
                let export_result = tokio::task::spawn_blocking(move || {
                    openwebhmi_backup::export_project(
                        &export_project_store,
                        &export_project_id,
                        options,
                    )
                })
                .await;
                let export_result = match export_result {
                    Ok(result) => result,
                    Err(err) => {
                        warn!(error = %err, "project export task failed");
                        send_error(&out_tx, "project.export", "internal export error".into());
                        continue;
                    }
                };
                match export_result {
                    Ok(archive) => {
                        let token = uuid::Uuid::new_v4().to_string();
                        let size_bytes = archive.len() as u64;
                        let downloads = BACKUP_DOWNLOADS.get_or_init(|| Mutex::new(HashMap::new()));
                        match downloads.lock() {
                            Ok(mut downloads) => {
                                downloads.insert(
                                    token.clone(),
                                    BackupDownload {
                                        project_id: project_id.clone(),
                                        archive,
                                        expires_at: Instant::now() + Duration::from_secs(5 * 60),
                                        peer_ip: peer_addr.ip(),
                                    },
                                );
                                try_send_message(
                                    &out_tx,
                                    ServerMessage::ProjectExportReady {
                                        request_id,
                                        download_url: format!(
                                            "/api/projects/{project_id}/backup/{token}"
                                        ),
                                        size_bytes,
                                    },
                                );
                            }
                            Err(_) => send_error(
                                &out_tx,
                                "backup.registry",
                                "backup token registry lock poisoned".into(),
                            ),
                        }
                    }
                    Err(err) => send_error(&out_tx, "project.export", err.to_string()),
                }
            }
            ClientMessage::ProjectImport {
                request_id,
                project_id: _,
                mode: _,
            } => {
                if !authorize_admin(&out_tx, auth.as_ref(), session.as_ref()) {
                    continue;
                }
                try_send_message(
                    &out_tx,
                    ServerMessage::ProjectImportProgress {
                        request_id,
                        phase: "upload-ready".into(),
                        percent: 0,
                    },
                );
            }
            ClientMessage::ViewOpen {
                project_id,
                view_id,
            } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::ReadViews,
                ) {
                    continue;
                }
                let Some(project_store) = project_store.as_ref() else {
                    send_unavailable(&out_tx);
                    continue;
                };
                let revision = project_store.artifact_revision();
                match load_project_view_source(project_store, &project_id).await {
                    Ok(project) => match project.views.iter().find(|view| view.id == view_id) {
                        Some(view)
                            if auth.is_none()
                                || session.as_ref().is_some_and(|session| {
                                    view_allows_roles(view.allowed_roles.as_deref(), &session.roles)
                                }) =>
                        {
                            let opened = open_views
                                .get_or_insert_with(|| OpenProjectViews::new(project_id.clone()));
                            if opened.project_id != project_id {
                                *opened = OpenProjectViews::new(project_id.clone());
                            }
                            opened.views.entry(view_id.clone()).or_default();
                            opened.refresh(&project, revision);
                            subscriptions.commands = None;
                            command_offer = commands::Offer::issue(
                                auth.as_ref(),
                                session.as_ref(),
                                &project,
                                view,
                                revision,
                                &out_tx,
                            );
                            try_send_message(
                                &out_tx,
                                ServerMessage::ViewDefinition {
                                    project_id,
                                    view_id,
                                    version: project.version,
                                    view: view.clone(),
                                },
                            )
                        }
                        Some(_) => {
                            send_error(&out_tx, "auth.forbidden", "view ACL denies access".into())
                        }
                        None => send_error(&out_tx, "view.not_found", "view not found".into()),
                    },
                    Err(err) => send_error(&out_tx, "view.open", err.to_string()),
                }
            }
            ClientMessage::ViewClose {
                project_id,
                view_id,
            } => {
                if let Some(opened) = open_views.as_mut()
                    && opened.project_id == project_id
                {
                    command_offer = None;
                    subscriptions.commands = None;
                    opened.views.remove(&view_id);
                }
            }
            ClientMessage::UserList => {
                let Some(auth) = auth.as_ref() else {
                    send_error(&out_tx, "auth.unavailable", "auth is not enabled".into());
                    continue;
                };
                if !authorize(
                    &out_tx,
                    Some(auth),
                    session.as_ref(),
                    Permission::ManageUsers,
                ) {
                    continue;
                }
                send_user_list(&out_tx, auth);
            }
            ClientMessage::UserUpsert {
                username,
                password,
                roles,
            } => {
                let Some(auth) = auth.as_ref() else {
                    send_error(&out_tx, "auth.unavailable", "auth is not enabled".into());
                    continue;
                };
                if !authorize(
                    &out_tx,
                    Some(auth),
                    session.as_ref(),
                    Permission::ManageUsers,
                ) {
                    continue;
                }
                let roles = match parse_roles(&roles) {
                    Ok(roles) => roles,
                    Err(err) => {
                        send_error(&out_tx, "auth.roles", err);
                        continue;
                    }
                };
                let target_user = username.clone();
                match auth.users.upsert_user(UserPatch {
                    username,
                    password,
                    roles,
                }) {
                    Ok(_) => {
                        let actor = session
                            .as_ref()
                            .map(|session| session.username.clone())
                            .unwrap_or_else(|| "unknown".into());
                        append_audit(
                            session.as_ref(),
                            peer_addr,
                            AuditEvent::UserAdmin {
                                actor,
                                action: UserAdminAction::Created,
                                target_user,
                            },
                        );
                        send_user_list(&out_tx, auth)
                    }
                    Err(err) => send_error(&out_tx, "user.upsert", err.to_string()),
                }
            }
            ClientMessage::UserDelete { user_id } => {
                let Some(auth) = auth.as_ref() else {
                    send_error(&out_tx, "auth.unavailable", "auth is not enabled".into());
                    continue;
                };
                if !authorize(
                    &out_tx,
                    Some(auth),
                    session.as_ref(),
                    Permission::ManageUsers,
                ) {
                    continue;
                }
                match auth.users.delete_user(&user_id) {
                    Ok(()) => {
                        let actor = session
                            .as_ref()
                            .map(|session| session.username.clone())
                            .unwrap_or_else(|| "unknown".into());
                        append_audit(
                            session.as_ref(),
                            peer_addr,
                            AuditEvent::UserAdmin {
                                actor,
                                action: UserAdminAction::Deleted,
                                target_user: user_id,
                            },
                        );
                        send_user_list(&out_tx, auth)
                    }
                    Err(err) => send_error(&out_tx, "user.delete", err.to_string()),
                }
            }
            ClientMessage::AuditSubscribe { request_id } => {
                if !authorize_admin(&out_tx, auth.as_ref(), session.as_ref()) {
                    continue;
                }
                let Some(audit_log) = DEFAULT_AUDIT_LOG.get() else {
                    send_error(
                        &out_tx,
                        "audit.unavailable",
                        "audit log is not enabled".into(),
                    );
                    continue;
                };
                if subscriptions.audit.contains_key(&request_id)
                    || !subscription_fits(&out_tx, remaining_subscriptions, 1).await?
                {
                    continue;
                }
                let mut rx = audit_log.subscribe();
                let out = out_tx.clone();
                let handle = Forwarder::new(tokio::spawn(async move {
                    while let Ok(entry) = rx.recv().await {
                        try_send_message(
                            &out,
                            ServerMessage::AuditEvent {
                                entry: audit_entry_to_wire(entry),
                            },
                        );
                    }
                }));
                subscriptions.audit.insert(request_id, handle);
            }
            ClientMessage::AuditUnsubscribe { request_id } => {
                subscriptions.audit.remove(&request_id);
            }
            ClientMessage::AuditQuery { request_id, query } => {
                if !authorize_admin(&out_tx, auth.as_ref(), session.as_ref()) {
                    continue;
                }
                let Some(audit_log) = DEFAULT_AUDIT_LOG.get() else {
                    send_error(
                        &out_tx,
                        "audit.unavailable",
                        "audit log is not enabled".into(),
                    );
                    continue;
                };
                let mut stored_query = StoredAuditQuery::default();
                stored_query.from_ts_ms = query.from_ts_ms;
                stored_query.to_ts_ms = query.to_ts_ms;
                stored_query.user = query.user;
                stored_query.kinds = query.kinds;
                stored_query.limit = query.limit;
                stored_query.offset = query.offset;
                let audit_log = audit_log.clone();
                let query_result =
                    tokio::task::spawn_blocking(move || audit_log.query(&stored_query)).await;
                let query_result = match query_result {
                    Ok(result) => result,
                    Err(err) => {
                        warn!(error = %err, "audit query task failed");
                        send_error(&out_tx, "audit.unavailable", "internal audit error".into());
                        continue;
                    }
                };
                match query_result {
                    Ok((entries, total)) => try_send_message(
                        &out_tx,
                        ServerMessage::AuditQueryResult {
                            request_id,
                            entries: entries.into_iter().map(audit_entry_to_wire).collect(),
                            total,
                        },
                    ),
                    Err(err) => send_error(&out_tx, "audit.query", err.to_string()),
                }
            }
            ClientMessage::ScriptRun {
                request_id,
                script_id,
                ..
            } => {
                if !authorize(
                    &out_tx,
                    auth.as_ref(),
                    session.as_ref(),
                    Permission::AuthorProject,
                ) {
                    continue;
                }
                try_send_message(
                    &out_tx,
                    ServerMessage::ScriptError {
                        request_id,
                        script_id,
                        message: "script.run is reserved for CODEX-U designer integration".into(),
                    },
                );
            }
            _ => {
                warn!(message = ?client_message, "unhandled client message kind");
            }
        }
    }

    drop(subscriptions);
    let closing = close_frame.is_some() || shutdown_requested;
    if let Some(frame) = close_frame {
        let _ = close_tx.send((frame, close_notice));
    }
    if !closing
        || tokio::time::timeout(CLOSE_TIMEOUT, &mut writer)
            .await
            .is_err()
    {
        writer.abort();
        let _ = writer.await;
    }
    info!(%peer_addr, "connection cleanup complete");

    Ok(())
}

fn handle_tag_write(
    out_tx: &OutboundTx,
    driver_handles: &DriverHandles,
    session: Option<&VerifiedSession>,
    peer_addr: SocketAddr,
    path: TagPath,
    value: openwebhmi_protocol::TagValue,
) {
    let Some((driver_id, address)) = split_tag_path(&path) else {
        append_audit(
            session,
            peer_addr,
            AuditEvent::TagWrite {
                path: path.clone(),
                value,
                success: false,
                source: WriteSource::WebSocket,
                error: Some(format!("tag path '{path}' must be '<driver_id>/<address>'")),
            },
        );
        send_error(
            out_tx,
            "tag.write.failed",
            format!("tag path '{path}' must be '<driver_id>/<address>'"),
        );
        return;
    };

    let Some(driver) = driver_handles.get(driver_id) else {
        append_audit(
            session,
            peer_addr,
            AuditEvent::TagWrite {
                path: path.clone(),
                value,
                success: false,
                source: WriteSource::WebSocket,
                error: Some(format!("unknown driver '{driver_id}'")),
            },
        );
        send_error(
            out_tx,
            "tag.write.unknown_driver",
            format!("unknown driver '{driver_id}'"),
        );
        return;
    };

    match try_write(driver, address, value.clone()) {
        Ok(()) => append_audit(
            session,
            peer_addr,
            AuditEvent::TagWrite {
                path,
                value,
                success: true,
                source: WriteSource::WebSocket,
                error: None,
            },
        ),
        Err(WriteEnqueueError::Busy) => {
            let error = format!("driver '{driver_id}' write queue is full");
            append_audit(
                session,
                peer_addr,
                AuditEvent::TagWrite {
                    path,
                    value,
                    success: false,
                    source: WriteSource::WebSocket,
                    error: Some(error.clone()),
                },
            );
            send_error(out_tx, "tag.write.busy", error)
        }
        Err(WriteEnqueueError::Closed) => {
            let error = format!("driver '{driver_id}' write channel is closed");
            append_audit(
                session,
                peer_addr,
                AuditEvent::TagWrite {
                    path,
                    value,
                    success: false,
                    source: WriteSource::WebSocket,
                    error: Some(error.clone()),
                },
            );
            send_error(out_tx, "tag.write.failed", error)
        }
    }
}

fn authorize(
    out_tx: &OutboundTx,
    auth: Option<&AuthContext>,
    session: Option<&VerifiedSession>,
    permission: Permission,
) -> bool {
    if auth.is_none() {
        return true;
    }
    let Some(session) = session else {
        send_error(out_tx, "auth.required", "authentication required".into());
        return false;
    };
    if session
        .roles
        .iter()
        .copied()
        .any(|role| role.allows(permission))
    {
        true
    } else {
        send_error(out_tx, "auth.forbidden", "permission denied".into());
        false
    }
}

fn authorize_admin(
    out_tx: &OutboundTx,
    auth: Option<&AuthContext>,
    session: Option<&VerifiedSession>,
) -> bool {
    if auth.is_none() {
        return true;
    }
    let Some(session) = session else {
        send_error(out_tx, "auth.required", "authentication required".into());
        return false;
    };
    if session.roles.contains(&Role::Administrator) {
        true
    } else {
        send_error(out_tx, "forbidden", "permission denied".into());
        false
    }
}

fn append_audit(session: Option<&VerifiedSession>, peer_addr: SocketAddr, event: AuditEvent) {
    let Some(audit_log) = DEFAULT_AUDIT_LOG.get() else {
        return;
    };
    let user = session.map(|session| session.username.clone());
    let session_id = session.map(|session| session.user_id.clone());
    let audit_log = audit_log.clone();
    let source_ip = Some(peer_addr.ip().to_string());
    tokio::spawn(async move {
        let result = tokio::task::spawn_blocking(move || {
            audit_log.append(user, session_id, source_ip, event)
        })
        .await;
        match result {
            Ok(Ok(_)) => {}
            Ok(Err(err)) => warn!(error = %err, "failed to append audit event"),
            Err(err) => warn!(error = %err, "audit append task failed"),
        }
    });
}

fn audit_entry_to_wire(entry: StoredAuditEntry) -> openwebhmi_protocol::AuditEntry {
    openwebhmi_protocol::AuditEntry {
        id: entry.id,
        ts_ms: entry.ts_ms,
        user: entry.user,
        session_id: entry.session_id,
        source_ip: entry.source_ip,
        prev_hash: entry
            .prev_hash
            .as_ref()
            .map(openwebhmi_audit_log::encode_hash),
        hash: openwebhmi_audit_log::encode_hash(&entry.hash),
        kind: entry.kind.kind_name().to_string(),
        payload: serde_json::to_value(entry.kind).unwrap_or(serde_json::Value::Null),
    }
}

async fn serve_backup_connection(
    mut stream: impl AsyncRead + AsyncWrite + Unpin,
    peer_addr: SocketAddr,
    project_store: ProjectStore,
    auth: AuthContext,
    max_body_bytes: usize,
) {
    if let Err(err) =
        handle_backup_http(&mut stream, peer_addr, project_store, auth, max_body_bytes).await
    {
        warn!(%peer_addr, error = %err, "backup HTTP request failed");
        write_http_response(
            &mut stream,
            500,
            "Internal Server Error",
            "text/plain",
            b"backup request failed",
        )
        .await;
    }
}

async fn handle_backup_http<S>(
    stream: &mut S,
    peer_addr: SocketAddr,
    project_store: ProjectStore,
    auth: AuthContext,
    max_body_bytes: usize,
) -> anyhow::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (request, pending_body) = match read_http_head(stream).await {
        Ok(head) => head,
        Err(err) => {
            debug!(%peer_addr, error = %err, "invalid backup HTTP headers");
            write_http_response(
                stream,
                400,
                "Bad Request",
                "text/plain",
                b"invalid request headers",
            )
            .await;
            return Ok(());
        }
    };
    let content_length = match request.body_length(max_body_bytes) {
        Ok(length) => length,
        Err((status, reason)) => {
            write_http_response(stream, status, reason, "text/plain", reason.as_bytes()).await;
            return Ok(());
        }
    };
    match request.method.as_str() {
        "GET" => handle_backup_download(stream, peer_addr, &request).await,
        "POST" => {
            handle_backup_restore(
                stream,
                project_store,
                auth,
                request,
                pending_body,
                content_length,
            )
            .await
        }
        _ => {
            write_http_response(
                stream,
                405,
                "Method Not Allowed",
                "text/plain",
                b"method not allowed",
            )
            .await;
            Ok(())
        }
    }
}

async fn handle_backup_download<S>(
    stream: &mut S,
    peer_addr: SocketAddr,
    request: &HttpRequest,
) -> anyhow::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let Some((project_id, token)) = parse_backup_download_path(&request.path) else {
        write_http_response(stream, 404, "Not Found", "text/plain", b"not found").await;
        return Ok(());
    };
    let download = {
        let downloads = BACKUP_DOWNLOADS.get_or_init(|| Mutex::new(HashMap::new()));
        let mut downloads = downloads
            .lock()
            .map_err(|_| anyhow::anyhow!("backup download registry lock poisoned"))?;
        downloads.remove(token)
    };
    let Some(download) = download else {
        write_http_response(
            stream,
            404,
            "Not Found",
            "text/plain",
            b"backup token not found",
        )
        .await;
        return Ok(());
    };
    if download.project_id != project_id || download.expires_at <= Instant::now() {
        write_http_response(stream, 410, "Gone", "text/plain", b"backup token expired").await;
        return Ok(());
    }
    if download.peer_ip != peer_addr.ip() {
        write_http_response(
            stream,
            403,
            "Forbidden",
            "text/plain",
            b"backup token peer mismatch",
        )
        .await;
        return Ok(());
    }
    write_http_response(
        stream,
        200,
        "OK",
        "application/octet-stream",
        &download.archive,
    )
    .await;
    Ok(())
}

async fn handle_backup_restore<S>(
    stream: &mut S,
    project_store: ProjectStore,
    auth: AuthContext,
    request: HttpRequest,
    pending_body: Vec<u8>,
    content_length: usize,
) -> anyhow::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let Some(project_id) = parse_backup_restore_path(&request.path) else {
        write_http_response(stream, 404, "Not Found", "text/plain", b"not found").await;
        return Ok(());
    };
    let Some(session) = bearer_session(&auth, &request) else {
        write_http_response(
            stream,
            401,
            "Unauthorized",
            "text/plain",
            b"authentication required",
        )
        .await;
        return Ok(());
    };
    if !session.roles.contains(&Role::Administrator) {
        write_http_response(stream, 403, "Forbidden", "text/plain", b"permission denied").await;
        return Ok(());
    }
    let mode = if request
        .query
        .get("mode")
        .is_some_and(|mode| mode == "merge")
    {
        ImportMode::Merge
    } else {
        ImportMode::Replace
    };
    let project_id = project_id.to_owned();
    let import_body = match read_http_body(stream, pending_body, content_length).await {
        Ok(body) => body,
        Err(err) => {
            debug!(error = %err, "incomplete backup HTTP body");
            write_http_response(
                stream,
                400,
                "Bad Request",
                "text/plain",
                b"incomplete request body",
            )
            .await;
            return Ok(());
        }
    };
    let user = session.username;
    let mut options = RestoreOptions::default();
    options.mode = mode;
    options.historian_store = DEFAULT_HISTORIAN.get().cloned();
    options.alarm_journal = DEFAULT_ALARM_JOURNAL.get().cloned();
    options.audit_log = DEFAULT_AUDIT_LOG.get().cloned();
    options.user = Some(user);
    let import_result = tokio::task::spawn_blocking(move || {
        openwebhmi_backup::import_project_for(&project_store, &import_body, &project_id, options)
    })
    .await;
    let manifest = match import_result {
        Ok(result) => result?,
        Err(err) => {
            warn!(error = %err, "project import task failed");
            anyhow::bail!("internal import error");
        }
    };
    let Some(manifest) = manifest else {
        write_http_response(
            stream,
            400,
            "Bad Request",
            "text/plain",
            b"project id mismatch",
        )
        .await;
        return Ok(());
    };
    let body = serde_json::to_vec(&serde_json::json!({
        "ok": true,
        "project_id": manifest.project_id,
        "schema_version": manifest.schema_version
    }))?;
    write_http_response(stream, 200, "OK", "application/json", &body).await;
    Ok(())
}

struct HttpRequest {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
}

impl HttpRequest {
    fn body_length(&self, max_body_bytes: usize) -> Result<usize, (u16, &'static str)> {
        if self.headers.contains_key("transfer-encoding") {
            return Err((400, "Bad Request"));
        }
        let Some(length) = self.headers.get("content-length") else {
            return Ok(0);
        };
        if length.is_empty() || !length.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err((400, "Bad Request"));
        }
        length
            .parse::<usize>()
            .ok()
            .filter(|&length| length <= max_body_bytes)
            .ok_or((413, "Payload Too Large"))
    }
}

async fn read_http_head<S>(stream: &mut S) -> anyhow::Result<(HttpRequest, Vec<u8>)>
where
    S: AsyncRead + Unpin,
{
    let mut bytes = Vec::new();
    let header_end = loop {
        let mut chunk = [0u8; 1024];
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            anyhow::bail!("connection closed before HTTP headers");
        }
        bytes.extend_from_slice(&chunk[..read]);
        if let Some(pos) = find_header_end(&bytes) {
            if pos + 4 > MAX_BACKUP_HEADER_BYTES {
                anyhow::bail!("HTTP headers too large");
            }
            break pos;
        }
        if bytes.len() >= MAX_BACKUP_HEADER_BYTES {
            anyhow::bail!("HTTP headers too large");
        }
    };
    let header_text = std::str::from_utf8(&bytes[..header_end])?;
    let mut lines = header_text.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| anyhow::anyhow!("missing HTTP request line"))?;
    let mut request_parts = request_line.split_whitespace();
    let method = request_parts
        .next()
        .ok_or_else(|| anyhow::anyhow!("missing HTTP method"))?
        .to_string();
    let target = request_parts
        .next()
        .ok_or_else(|| anyhow::anyhow!("missing HTTP target"))?;
    let (path, query) = split_http_target(target);
    let mut headers = HashMap::new();
    for line in lines {
        let (key, value) = line.split_once(':').context("invalid HTTP header")?;
        let key = key.trim().to_ascii_lowercase();
        if matches!(
            key.as_str(),
            "authorization" | "content-length" | "transfer-encoding"
        ) && headers.contains_key(&key)
        {
            anyhow::bail!("duplicate request framing or authorization header");
        }
        headers.insert(key, value.trim().to_string());
    }
    Ok((
        HttpRequest {
            method,
            path,
            query,
            headers,
        },
        bytes.split_off(header_end + 4),
    ))
}

async fn read_http_body(
    stream: &mut (impl AsyncRead + Unpin),
    mut body: Vec<u8>,
    content_length: usize,
) -> anyhow::Result<Vec<u8>> {
    body.truncate(content_length);
    let mut chunk = [0u8; 8192];
    while body.len() < content_length {
        let remaining = (content_length - body.len()).min(chunk.len());
        let read = stream.read(&mut chunk[..remaining]).await?;
        if read == 0 {
            anyhow::bail!("connection closed before HTTP body completed");
        }
        let required = body.len() + read;
        if required > body.capacity() {
            let capacity = required
                .max(body.capacity().saturating_mul(2))
                .min(content_length);
            body.try_reserve_exact(capacity - body.len())?;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    Ok(body)
}

async fn write_http_response<S>(
    stream: &mut S,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
) where
    S: AsyncWrite + Unpin,
{
    let headers = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(headers.as_bytes()).await;
    let _ = stream.write_all(body).await;
    let _ = stream.flush().await;
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

fn split_http_target(target: &str) -> (String, HashMap<String, String>) {
    let (path, raw_query) = target.split_once('?').unwrap_or((target, ""));
    let query = raw_query
        .split('&')
        .filter_map(|part| part.split_once('='))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    (path.to_string(), query)
}

fn parse_backup_download_path(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("/api/projects/")?;
    let (project_id, rest) = rest.split_once("/backup/")?;
    (!project_id.is_empty() && !rest.is_empty()).then_some((project_id, rest))
}

fn parse_backup_restore_path(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/api/projects/")?;
    let project_id = rest.strip_suffix("/restore")?;
    (!project_id.is_empty()).then_some(project_id)
}

fn bearer_session(auth: &AuthContext, request: &HttpRequest) -> Option<VerifiedSession> {
    let header = request.headers.get("authorization")?;
    let token = header.strip_prefix("Bearer ")?;
    auth.sessions.verify(token).ok()
}

struct OpenProjectViews {
    project_id: String,
    revision: u64,
    views: HashMap<String, ViewWritePolicy>,
}

impl OpenProjectViews {
    fn new(project_id: String) -> Self {
        Self {
            project_id,
            revision: 0,
            views: HashMap::new(),
        }
    }

    fn refresh(&mut self, project: &Project, revision: u64) {
        let configured_tags = project
            .tags
            .iter()
            .map(|tag| tag.path.as_str())
            .collect::<HashSet<_>>();
        self.views.retain(|id, policy| {
            let Some(view) = project.views.iter().find(|view| view.id == *id) else {
                return false;
            };
            policy.allowed_roles.clone_from(&view.allowed_roles);
            policy.writable_tags.clear();
            collect_writable_tags(&view.root, &configured_tags, &mut policy.writable_tags);
            true
        });
        self.revision = revision;
    }
}

#[derive(Default)]
struct ViewWritePolicy {
    allowed_roles: Option<Vec<String>>,
    writable_tags: HashSet<TagPath>,
}

fn collect_writable_tags(
    component: &Component,
    configured_tags: &HashSet<&str>,
    writable_tags: &mut HashSet<TagPath>,
) {
    let keys: &[&str] = match component.kind.as_str() {
        "Button" => &["target"],
        "ToggleSwitch" | "NumericInput" | "Slider" | "Dropdown" => &["tagPath"],
        "Modal" => &["confirmTagPath", "cancelTagPath"],
        _ => &[],
    };
    for key in keys {
        if let Some(path) = component.props.get(key).and_then(serde_json::Value::as_str)
            && configured_tags.contains(path)
        {
            writable_tags.insert(path.into());
        }
    }
    for child in &component.children {
        collect_writable_tags(child, configured_tags, writable_tags);
    }
}

async fn load_project_view_source(
    store: &ProjectStore,
    project_id: &str,
) -> anyhow::Result<Project> {
    let store = store.clone();
    let project_id = project_id.to_owned();
    tokio::task::spawn_blocking(move || store.load(&project_id)).await?
}

fn view_allows_roles(allowed_roles: Option<&[String]>, roles: &[Role]) -> bool {
    allowed_roles.is_none_or(|allowed_roles| {
        roles
            .iter()
            .any(|role| allowed_roles.iter().any(|allowed| allowed == role.as_str()))
    })
}

async fn authorize_write(
    out_tx: &OutboundTx,
    auth: Option<&AuthContext>,
    session: Option<&VerifiedSession>,
    project_store: Option<&ProjectStore>,
    opened: &mut Option<OpenProjectViews>,
    path: &TagPath,
) -> bool {
    if !authorize(out_tx, auth, session, Permission::WriteTags) {
        return false;
    }
    let Some(auth) = auth else {
        return true;
    };
    if let (Some(session), Some(store), Some(opened)) = (session, project_store, opened.as_mut())
        && !opened.views.is_empty()
        && auth
            .write_project
            .as_ref()
            .is_none_or(|project_id| project_id == &opened.project_id)
    {
        let revision = store.artifact_revision();
        if opened.revision != revision
            && let Ok(project) = load_project_view_source(store, &opened.project_id).await
        {
            opened.refresh(&project, revision);
        }
        if opened.revision == store.artifact_revision()
            && opened.views.values().any(|policy| {
                policy.writable_tags.contains(path)
                    && view_allows_roles(policy.allowed_roles.as_deref(), &session.roles)
            })
        {
            return true;
        }
    }
    send_error(
        out_tx,
        "auth.forbidden",
        "no open view authorizes this tag write".into(),
    );
    false
}

fn parse_roles(values: &[String]) -> Result<Vec<Role>, String> {
    values
        .iter()
        .map(|value| Role::from_str(value).map_err(|err| err.to_string()))
        .collect()
}

fn send_user_list(out_tx: &OutboundTx, auth: &AuthContext) {
    match auth.users.list_users() {
        Ok(users) => try_send_message(
            out_tx,
            ServerMessage::UserList {
                users: users
                    .into_iter()
                    .map(|user| AuthUser {
                        id: user.id,
                        username: user.username,
                        roles: user
                            .roles
                            .into_iter()
                            .map(|role| role.to_string())
                            .collect(),
                    })
                    .collect(),
            },
        ),
        Err(err) => send_error(out_tx, "user.list", err.to_string()),
    }
}

fn query_token(query: Option<&str>) -> Option<&str> {
    query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == "token" && !value.is_empty()).then_some(value)
    })
}

fn try_write(
    driver: &DriverHandle,
    address: &str,
    value: openwebhmi_protocol::TagValue,
) -> Result<(), WriteEnqueueError> {
    driver.try_write(WriteCommand {
        address: openwebhmi_driver_api::TagAddress::new(address.to_string()),
        value,
    })
}

fn split_tag_path(path: &str) -> Option<(&str, &str)> {
    let (driver_id, address) = path.split_once('/')?;
    (!driver_id.is_empty() && !address.is_empty()).then_some((driver_id, address))
}

fn spawn_project_change_forwarder(
    project_id: String,
    project_store: ProjectStore,
    out_tx: OutboundTx,
) -> Forwarder {
    let mut rx = project_store.subscribe_changes(Some(&project_id));
    Forwarder::new(tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(change) if change.project_id == project_id => {
                    let is_view = matches!(change.artifact, ArtifactKind::View { .. });
                    try_send_message(
                        &out_tx,
                        ServerMessage::ProjectChanged {
                            project_id: change.project_id,
                            version: change.version,
                            artifact: change.artifact,
                            action: change.action,
                        },
                    );
                    if is_view {
                        // CODEX-L pushes refreshed view definitions to open views.
                    }
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    warn!(%project_id, skipped, "project subscriber lagged");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    }))
}

async fn stop_tag_forwarders(tasks: impl Iterator<Item = Forwarder>) {
    // Aborting is asynchronous. Finish cancellation before a replacement
    // subscription or session can queue its first snapshot on this socket.
    let tasks = tasks.inspect(|task| task.abort());
    futures_util::future::join_all(tasks).await;
}

fn spawn_forwarder(path: TagPath, store: TagStore, out_tx: OutboundTx) -> Forwarder {
    let (initial, mut rx) = store.subscribe_with_snapshot(&path);
    let mut refresh =
        initial.is_some_and(|snapshot| out_tx.try_send(snapshot_to_message(snapshot)).is_err());
    Forwarder::new(tokio::spawn(async move {
        loop {
            if refresh {
                // Wait only in this reader's task. Take a fresh snapshot after
                // capacity returns so the last update survives even on silence.
                let Ok(permit) = out_tx.reserve().await else {
                    break;
                };
                let (latest, next) = store.subscribe_with_snapshot(&path);
                rx = next;
                if let Some(snapshot) = latest {
                    permit.send(snapshot_to_message(snapshot));
                }
            }
            refresh = match rx.recv().await {
                Ok(snapshot) => out_tx.try_send(snapshot_to_message(snapshot)).is_err(),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    warn!(%path, skipped, "tag subscriber lagged, refreshing snapshot");
                    true
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            };
        }
    }))
}

fn spawn_alarm_forwarder(
    project_id: String,
    initial: Vec<AlarmEvent>,
    mut rx: tokio::sync::broadcast::Receiver<AlarmEvent>,
    priority_min: u8,
    priority_max: u8,
    out_tx: OutboundTx,
) -> Forwarder {
    Forwarder::new(tokio::spawn(async move {
        let visible = |event: &AlarmEvent| (priority_min..=priority_max).contains(&event.priority);
        for event in initial.into_iter().filter(visible) {
            if out_tx.send(alarm_event_to_message(event)).await.is_err() {
                return;
            }
        }
        loop {
            match rx.recv().await {
                Ok(event) if visible(&event) => {
                    if out_tx.send(alarm_event_to_message(event)).await.is_err() {
                        break;
                    }
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    warn!(%project_id, skipped, "alarm subscriber lagged");
                    let _ = out_tx
                        .send(ServerMessage::Error {
                            code: "alarm.resync_required".into(),
                            message: "alarm events missed, reconnect for a fresh snapshot".into(),
                        })
                        .await;
                    break;
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    }))
}

fn spawn_script_event_forwarder(
    project_id: String,
    mut rx: tokio::sync::broadcast::Receiver<ScriptEvent>,
    out_tx: OutboundTx,
) -> Forwarder {
    Forwarder::new(tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) if script_event_project_id(&event) == project_id => {
                    try_send_message(&out_tx, script_event_to_message(event));
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    warn!(%project_id, skipped, "script subscriber lagged");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    }))
}

fn script_event_project_id(event: &ScriptEvent) -> &str {
    match event {
        ScriptEvent::Status { project_id, .. }
        | ScriptEvent::Log { project_id, .. }
        | ScriptEvent::Error { project_id, .. } => project_id,
    }
}

fn script_event_to_message(event: ScriptEvent) -> ServerMessage {
    match event {
        ScriptEvent::Status {
            project_id,
            script_id,
            status,
        } => ServerMessage::ScriptEvent {
            project_id,
            script_id,
            event_kind: "status".to_string(),
            status: Some(script_status_wire(status).to_string()),
            message: None,
        },
        ScriptEvent::Log {
            project_id,
            script_id,
            message,
        } => ServerMessage::ScriptEvent {
            project_id,
            script_id,
            event_kind: "log".to_string(),
            status: None,
            message: Some(message),
        },
        ScriptEvent::Error {
            project_id,
            script_id,
            message,
        } => ServerMessage::ScriptEvent {
            project_id,
            script_id,
            event_kind: "error".to_string(),
            status: None,
            message: Some(message),
        },
    }
}

fn script_status_wire(status: ScriptStatus) -> &'static str {
    match status {
        ScriptStatus::Starting => "starting",
        ScriptStatus::Ready => "ready",
        ScriptStatus::Restarting => "restarting",
        ScriptStatus::Stopped => "stopped",
    }
}

fn alarm_event_to_message(event: AlarmEvent) -> ServerMessage {
    ServerMessage::AlarmEvent {
        occurrence_id: Some(event.occurrence_id),
        cleared_at_ms: event.cleared_at_ms,
        acknowledged_at_ms: event.acknowledged_at_ms,
        alarm_id: event.alarm_id,
        label: event.label,
        priority: event.priority,
        state: match event.state {
            openwebhmi_alarm_engine::AlarmState::Clear => AlarmState::Clear,
            openwebhmi_alarm_engine::AlarmState::Active => AlarmState::Active,
            openwebhmi_alarm_engine::AlarmState::Acked => AlarmState::Acked,
            openwebhmi_alarm_engine::AlarmState::Cleared => AlarmState::Cleared,
        },
        tag_path: event.tag_path,
        value: event.value,
        quality: event.quality,
        activated_at_ms: event.activated_at_ms,
        transitioned_at_ms: event.transitioned_at_ms,
        who: event.who,
        note: event.note,
        message: event.message,
    }
}

fn try_send_message(out_tx: &OutboundTx, message: ServerMessage) {
    match out_tx.try_send(message) {
        Ok(()) => {}
        Err(TrySendError::Full(_)) => {
            warn!("client outbound queue full; dropping server message");
        }
        Err(TrySendError::Closed(_)) => {}
    }
}

fn send_unavailable(out_tx: &OutboundTx) {
    send_error(
        out_tx,
        "project_store.unavailable",
        "project store is not enabled".to_string(),
    );
}

fn send_error(out_tx: &OutboundTx, code: &str, message: String) {
    try_send_message(
        out_tx,
        ServerMessage::Error {
            code: code.to_string(),
            message,
        },
    );
}

fn send_login_failure(out_tx: &OutboundTx, reason: &str) {
    try_send_message(
        out_tx,
        ServerMessage::AuthResult {
            session_token: None,
            user_id: None,
            roles: Vec::new(),
            error: Some(reason.to_owned()),
        },
    );
}

async fn subscription_fits(
    out_tx: &OutboundTx,
    remaining: usize,
    requested: usize,
) -> anyhow::Result<bool> {
    if requested <= remaining {
        return Ok(true);
    }
    let response = ServerMessage::Error {
        code: "subscription.limit".into(),
        message: "WebSocket subscription limit reached".into(),
    };
    tokio::time::timeout(CLOSE_TIMEOUT, out_tx.send(response))
        .await
        .context("subscription limit reply timed out")?
        .context("WebSocket writer stopped before subscription limit reply")?;
    Ok(false)
}

fn snapshot_to_message(snapshot: TagSnapshot) -> ServerMessage {
    ServerMessage::TagUpdate {
        path: snapshot.path,
        value: snapshot.value,
        quality: snapshot.quality,
        ts: snapshot.ts,
        // Browser decoders reject the entire sample for unsafe JSON integers.
        driver_ts_ms: snapshot.driver_ts_ms.filter(|time| *time < (1_u64 << 53)),
    }
}

#[cfg(test)]
mod tag_forwarding_tests {
    use super::*;
    use openwebhmi_protocol::{Quality, TagValue};
    use tokio::time::timeout;

    #[test]
    fn unsafe_driver_time_does_not_cost_the_browser_a_sample() {
        let store = TagStore::new();
        for timestamp in [(1_u64 << 53) - 1, 1_u64 << 53, u64::MAX] {
            store.publish_driver("level", TagValue::Int(0), Quality::Good, timestamp);
            let message = snapshot_to_message(store.get("level").unwrap());
            assert!(matches!(message, ServerMessage::TagUpdate {
                value: TagValue::Int(0), quality: Quality::Good, driver_ts_ms, ..
            } if driver_ts_ms == (timestamp < (1_u64 << 53)).then_some(timestamp)));
        }
    }

    async fn expect_update(reader: &mut mpsc::Receiver<ServerMessage>, expected: i64) {
        let message = timeout(Duration::from_secs(1), reader.recv())
            .await
            .expect("forwarder left the reader stale")
            .unwrap();
        assert!(
            matches!(message, ServerMessage::TagUpdate {
            value: TagValue::Int(value), quality: Quality::Good, ..
        } if value == expected),
            "{message:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn first_publish_before_the_forwarder_runs_is_delivered() {
        let store = TagStore::new();
        let (sender, mut reader) = mpsc::channel(2);
        let _task = spawn_forwarder("level".into(), store.clone(), sender);
        // This current-thread test has not yielded to the forwarding task.
        store.publish("level", TagValue::Int(1), Quality::Good);
        expect_update(&mut reader, 1).await;
        assert!(reader.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn broadcast_overflow_resumes_from_latest_then_only_newer_values() {
        let store = TagStore::new();
        let (sender, mut reader) = mpsc::channel(4);
        store.publish("level", TagValue::Int(0), Quality::Good);
        let _task = spawn_forwarder("level".into(), store.clone(), sender);
        expect_update(&mut reader, 0).await;
        for value in 1..=2048 {
            store.publish("level", TagValue::Int(value), Quality::Good);
        }
        expect_update(&mut reader, 2048).await;
        store.publish("level", TagValue::Int(2049), Quality::Good);
        expect_update(&mut reader, 2049).await;
        assert!(reader.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn full_reader_recovers_final_value_without_blocking_its_peer() {
        let store = TagStore::new();
        let (blocked, mut slow) = mpsc::channel(1);
        blocked.try_send(ServerMessage::Pong).unwrap();
        let (sender, mut healthy) = mpsc::channel(1);
        let _slow_task = spawn_forwarder("level".into(), store.clone(), blocked);
        let _healthy_task = spawn_forwarder("level".into(), store.clone(), sender);
        for value in 1..=4 {
            store.publish("level", TagValue::Int(value), Quality::Good);
            expect_update(&mut healthy, value).await;
        }
        assert!(matches!(slow.try_recv(), Ok(ServerMessage::Pong)));
        expect_update(&mut slow, 4).await;
        assert!(slow.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn cancelled_reader_releases_pending_refresh_before_resubscribe() {
        let store = TagStore::new();
        let (sender, mut reader) = mpsc::channel(1);
        store.publish("level", TagValue::Int(1), Quality::Good);
        sender.try_send(ServerMessage::Pong).unwrap();
        let previous = spawn_forwarder("level".into(), store.clone(), sender.clone());
        stop_tag_forwarders(std::iter::once(previous)).await;
        store.publish("level", TagValue::Int(2), Quality::Good);
        let _replacement = spawn_forwarder("level".into(), store.clone(), sender);
        assert!(matches!(reader.try_recv(), Ok(ServerMessage::Pong)));
        expect_update(&mut reader, 2).await;
        store.publish("level", TagValue::Int(3), Quality::Good);
        expect_update(&mut reader, 3).await;
        assert!(reader.is_empty());
    }
}
