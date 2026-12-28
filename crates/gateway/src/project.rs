//! Project loading, driver selection and supervised tag publishing.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use openwebhmi_alarm_engine::{AlarmCondition, AlarmDefinition};
use openwebhmi_driver_ads::AdsDriver;
use openwebhmi_driver_api::{
    Driver, DriverError, DriverEvent, DriverUpdate, TagAddress,
    supervisor::{INITIAL_BACKOFF, sleep_backoff},
};
use openwebhmi_driver_modbus::{ModbusAddress, ModbusConfig, ModbusDriver};
use openwebhmi_driver_mqtt::MqttDriver;
use openwebhmi_driver_opcua::OpcUaDriver;
use openwebhmi_driver_rockwell::RockwellDriver;
use openwebhmi_historian::HistoryTagConfig;
use openwebhmi_project_store::{
    AlarmConditionConfig, ArtifactKind, DriverConfig, Project, ProjectStore, TagConfig,
};
use openwebhmi_protocol::{DriverId, Quality, TagPath, TagValue};
use openwebhmi_tag_engine::TagStore;
use std::panic::AssertUnwindSafe;
use tokio::sync::{broadcast::error::RecvError, mpsc, oneshot, watch};
use tokio::time;
use tracing::{info, warn};

const STATUS_PREFIX: &str = "system/drivers";
const WRITE_QUEUE_CAPACITY: usize = 64;

/// Handles for project drivers keyed by project-local driver id.
pub type DriverHandles = HashMap<DriverId, DriverHandle>;

/// Lightweight command handle for a running project driver.
#[derive(Debug, Clone)]
pub struct DriverHandle {
    online: watch::Receiver<Option<Connection>>,
}

/// Read-only observer of a supervised driver session.
#[derive(Clone)]
pub struct DriverHealth {
    online: watch::Receiver<Option<Connection>>,
}

impl DriverHealth {
    /// Whether the supervisor and both session channels are still live.
    pub fn is_connected(&self) -> bool {
        session_connected(&self.online)
    }
}

fn session_connected(online: &watch::Receiver<Option<Connection>>) -> bool {
    // A closed watch retains its last session even after the supervisor exits.
    online.has_changed().is_ok()
        && online
            .borrow()
            .as_ref()
            .is_some_and(|session| !session.commands.is_closed() && !session.writes.is_closed())
}

#[derive(Debug)]
struct Connection {
    commands: mpsc::Sender<Dispatch>,
    writes: mpsc::Sender<PendingWrite>,
    runtime: tokio::runtime::Handle,
}

impl Connection {
    fn new(commands: mpsc::Sender<Dispatch>, writes: mpsc::Sender<PendingWrite>) -> Self {
        Self {
            commands,
            writes,
            runtime: tokio::runtime::Handle::current(),
        }
    }
}

struct PendingWrite {
    command: WriteCommand,
    started: Arc<AtomicBool>,
    reply: oneshot::Sender<Result<(), &'static str>>,
}

#[derive(Clone)]
pub(crate) struct MachineWrite {
    pub request: TagAddress,
    pub permissive: TagAddress,
    pub feedback: TagAddress,
    pub remote_mode: Option<TagAddress>,
    pub setpoint: Option<f64>,
    pub guard: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
    pub timeout: Duration,
}

struct Dispatch {
    write: MachineWrite,
    deadline: time::Instant,
    reply: oneshot::Sender<&'static str>,
    started: Arc<AtomicBool>,
}

impl MachineWrite {
    async fn preflight(&self, driver: &dyn Driver) -> Result<TagValue, &'static str> {
        if self.setpoint.is_some_and(|value| !value.is_finite()) {
            return Err("invalid_setpoint");
        }
        let value = match (self.setpoint, driver.read(&self.request).await) {
            (None, Ok(TagValue::Bool(false))) => TagValue::Bool(true),
            (None, Ok(TagValue::Bool(true))) => return Err("already_asserted"),
            (Some(target), Ok(TagValue::Real(current))) if current.is_finite() => {
                TagValue::Real(target)
            }
            _ => return Err("invalid_request_tag"),
        };
        match (self.setpoint, driver.read(&self.feedback).await) {
            (None, Ok(TagValue::Bool(_))) => {}
            (Some(_), Ok(TagValue::Real(actual))) if actual.is_finite() => {}
            _ => return Err("feedback_unavailable"),
        }
        if let Some(mode) = &self.remote_mode
            && !matches!(driver.read(mode).await, Ok(TagValue::Bool(true)))
        {
            return Err("remote_mode_required");
        }
        if !matches!(
            driver.read(&self.permissive).await,
            Ok(TagValue::Bool(true))
        ) {
            return Err("not_permitted");
        }
        Ok(value)
    }
}

impl Dispatch {
    async fn execute(&self, driver: &dyn Driver) -> &'static str {
        let value = match self.write.preflight(driver).await {
            Ok(value) => value,
            Err(reason) => return reason,
        };
        if self.write.guard.as_ref().is_some_and(|guard| !guard()) {
            return "authorization_changed";
        }
        if self.reply.is_closed() || time::Instant::now() >= self.deadline {
            return "timeout";
        }
        // Neither a lost protocol reply nor cancellation of this task proves
        // that the device ignored a write once it crossed this boundary.
        self.started.store(true, Ordering::Release);
        match driver.write(&self.write.request, value).await {
            Ok(()) => "accepted",
            Err(_) => "timeout",
        }
    }

    async fn run(self, driver: &dyn Driver) {
        if self.reply.is_closed() {
            return;
        }
        let result = if time::Instant::now() >= self.deadline {
            "timeout"
        } else {
            time::timeout_at(self.deadline, self.execute(driver))
                .await
                .unwrap_or("timeout")
        };
        let _ = self.reply.send(result);
    }
}

/// One operator write command routed from a websocket client to a driver task.
#[derive(Debug, Clone)]
pub struct WriteCommand {
    /// Driver-native address.
    pub address: TagAddress,
    /// Value to write.
    pub value: TagValue,
}

/// Result of trying to enqueue a write command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteEnqueueError {
    /// The per-driver queue is full.
    Busy,
    /// The driver has no active subscription.
    Closed,
}

impl DriverHandle {
    /// Observe the session without granting write access.
    pub fn health(&self) -> DriverHealth {
        DriverHealth {
            online: self.online.clone(),
        }
    }

    /// Whether the supervisor and both session channels are still live.
    pub fn is_connected(&self) -> bool {
        session_connected(&self.online)
    }

    // Pin the connection and deadline before audit I/O. Only polling the
    // returned future after authorization can enqueue the command.
    pub(crate) fn dispatch(
        &self,
        write: MachineWrite,
    ) -> impl Future<Output = &'static str> + use<> {
        let connection = self
            .online
            .borrow()
            .as_ref()
            .map(|active| active.commands.clone());
        let deadline = time::Instant::now() + write.timeout;
        async move {
            let Some(sender) = connection else {
                return "offline";
            };
            if time::Instant::now() >= deadline {
                return "timeout";
            }
            let (reply, response) = oneshot::channel();
            let started = Arc::new(AtomicBool::new(false));
            if sender
                .try_send(Dispatch {
                    write,
                    deadline,
                    reply,
                    started: started.clone(),
                })
                .is_err()
            {
                return "busy_or_offline";
            }
            match time::timeout_at(deadline, response).await {
                Ok(Ok(result)) => result,
                Ok(Err(_)) if started.load(Ordering::Acquire) => "timeout",
                Ok(Err(_)) => "offline",
                Err(_) => "timeout",
            }
        }
    }

    /// Try to enqueue a write without blocking the websocket handler.
    pub fn try_write(&self, command: WriteCommand) -> Result<(), WriteEnqueueError> {
        self.try_write_reporting(command, |result| {
            if let Err(reason) = result {
                warn!(reason, "raw write did not complete");
            }
        })
    }

    pub(crate) fn try_write_reporting(
        &self,
        command: WriteCommand,
        report: impl FnOnce(Result<(), &'static str>) + Send + 'static,
    ) -> Result<(), WriteEnqueueError> {
        let active = self.online.borrow();
        let connection = active.as_ref().ok_or(WriteEnqueueError::Closed)?;
        let (reply, response) = oneshot::channel();
        let started = Arc::new(AtomicBool::new(false));
        connection
            .writes
            .try_send(PendingWrite {
                command,
                started: started.clone(),
                reply,
            })
            .map_err(|err| match err {
                mpsc::error::TrySendError::Full(_) => WriteEnqueueError::Busy,
                mpsc::error::TrySendError::Closed(_) => WriteEnqueueError::Closed,
            })?;
        // Script callers may be outside Tokio. Follow the owning subscription's
        // runtime so a dropped receiver also produces a terminal audit result.
        connection.runtime.spawn(async move {
            report(response.await.unwrap_or_else(|_| {
                if started.load(Ordering::Acquire) {
                    Err("connection lost during dispatch, outcome unknown")
                } else {
                    Err("connection lost before dispatch, write discarded")
                }
            }));
        });
        Ok(())
    }
}

/// Load and validate a Phase 1 project file.
pub fn load(path: impl AsRef<Path>) -> anyhow::Result<Project> {
    let path = path.as_ref();
    let root = path
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."));
    let project_id = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .unwrap_or("phase1-demo");
    ProjectStore::open(root)?.load(project_id)
}

fn freshness_timeout(driver: &DriverConfig) -> anyhow::Result<Option<Duration>> {
    let Some(value) = driver.config.get("freshness_timeout_ms") else {
        return Ok(None);
    };
    let Some(milliseconds) = value.as_u64().filter(|value| *value > 0) else {
        anyhow::bail!(
            "driver {} requires a positive integer freshness_timeout_ms",
            driver.id
        )
    };
    let timeout = Duration::from_millis(milliseconds);
    anyhow::ensure!(
        time::Instant::now().checked_add(timeout).is_some(),
        "driver {} freshness_timeout_ms exceeds the timer range",
        driver.id
    );
    Ok(Some(timeout))
}

/// Build the startup allowlist with the same parser used by the Modbus driver.
/// Group numbers are local to this process and never supplied by a client.
pub fn monitor_inputs(project: &Project) -> anyhow::Result<Option<HashMap<String, usize>>> {
    // Validate every driver before spawning any tasks, including normal projects.
    for driver in &project.drivers {
        freshness_timeout(driver)?;
    }
    if !project.drivers.iter().any(|driver| {
        driver
            .config
            .get("monitor_only")
            .is_some_and(|value| value != false)
    }) {
        return Ok(None);
    }
    let [driver] = project.drivers.as_slice() else {
        anyhow::bail!("An input monitor requires a single driver")
    };
    anyhow::ensure!(
        driver.driver_type == "modbus"
            && driver.config["monitor_only"] == true
            && driver.config["transport"] == "tcp"
            && driver.config["poll_rate_ms"]
                .as_u64()
                .is_some_and(|rate| (50..=60000).contains(&rate))
            && project.scripts.is_empty()
            && !project.tags.is_empty(),
        "Expected a script-free Modbus TCP input monitor with explicit polling"
    );
    ModbusConfig::from_value(driver.config.clone())?;
    let mut groups = HashMap::new();
    let mut inputs = HashMap::new();
    let mut parsed = HashSet::new();
    let mut paths = HashSet::new();
    for tag in &project.tags {
        let address = ModbusAddress::parse(&tag.address)?;
        anyhow::ensure!(
            !address.area.is_writable()
                && parsed.insert(address.clone())
                && paths.insert(&tag.path),
            "Expected unique read-only Modbus inputs"
        );
        let index = groups.len();
        let group = groups
            .entry((
                address.unit_id,
                address.area,
                address.count,
                address.data_type,
            ))
            .or_insert(index);
        inputs.insert(tag.address.clone(), *group);
    }
    Ok(Some(inputs))
}

// Never adopt a file-side endpoint edit during an application refresh.
fn same_monitor(current: &Project, next: &Project) -> bool {
    let ([driver], [replacement]) = (current.drivers.as_slice(), next.drivers.as_slice()) else {
        return false;
    };
    let mut expected = driver.clone();
    expected.config["poll_rate_ms"] = replacement.config["poll_rate_ms"].clone();
    expected == *replacement && matches!(monitor_inputs(next), Ok(Some(_)))
}

/// Construct the read-only service before accepting clients so no activation is missed.
/// Cancel-safe: the service owns the driver future and exposes neither write sender.
pub fn input_monitor(
    project: Project,
    store: TagStore,
    projects: ProjectStore,
) -> impl Future<Output = ()> {
    input_monitor_observed(project, store, projects).0
}

/// Construct a read-only monitor and a session observer that follows reloads.
pub fn input_monitor_observed(
    mut project: Project,
    store: TagStore,
    projects: ProjectStore,
) -> (impl Future<Output = ()>, DriverHealth) {
    let mut changes = projects.subscribe_changes(Some(&project.id));
    let (connection, online) = watch::channel(None);
    let health = DriverHealth {
        online: online.clone(),
    };
    let service = async move {
        // The supervisor stops when the last receiver drops, even without an observer.
        let _online = online;
        loop {
            let [driver] = project.drivers.as_slice() else {
                return;
            };

            let running = run_driver(
                driver.clone(),
                project.tags.clone(),
                store.clone(),
                connection.clone(),
            );
            tokio::pin!(running);
            loop {
                let change = tokio::select! {
                    _ = &mut running => return,
                    change = changes.recv() => change,
                };
                match change {
                    Ok(event)
                        if event.project_id == project.id
                            && event.artifact == ArtifactKind::Tags => {}
                    Ok(_) => continue,
                    Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return,
                }
                let source = projects.clone();
                let id = project.id.clone();
                let loaded = tokio::task::spawn_blocking(move || source.load(&id)).await;
                let Ok(Ok(next)) = loaded else {
                    publish_bad_for_tags(&project.tags, &store, "monitor reload failed".into());
                    warn!(project_id=%project.id,"monitor reload failed; restart required");
                    return;
                };
                if !same_monitor(&project, &next) {
                    publish_bad_for_tags(
                        &project.tags,
                        &store,
                        "monitor configuration changed outside deployment".into(),
                    );
                    warn!(project_id=%project.id,"unexpected monitor configuration; restart required");
                    return;
                }
                if next.drivers == project.drivers
                    && next
                        .tags
                        .iter()
                        .map(|tag| &tag.address)
                        .eq(project.tags.iter().map(|tag| &tag.address))
                {
                    continue;
                }
                // Stop polling the old future before invalidating cached Good readings.
                connection.send_replace(None);
                publish_bad_for_tags(&project.tags, &store, "monitor reconfigured".into());
                project = next;
                break;
            }
        }
    };
    (service, health)
}

/// Start all project drivers and tag publishers.
pub fn spawn_project(project: Project, store: TagStore) -> anyhow::Result<DriverHandles> {
    anyhow::ensure!(
        monitor_inputs(&project)?.is_none(),
        "Use the input monitor service for a read-only project"
    );
    let tags_by_driver = group_tags_by_driver(&project);
    let mut handles = DriverHandles::new();

    for driver in project.drivers {
        let driver_id = DriverId::from(&driver.id);
        let tags = tags_by_driver.get(&driver_id).cloned().unwrap_or_default();
        if tags.is_empty() {
            continue;
        }

        let (connection, online) = watch::channel(None);
        handles.insert(driver_id, DriverHandle { online });
        let store = store.clone();
        tokio::spawn(async move {
            run_driver(driver, tags, store, connection).await;
        });
    }

    Ok(handles)
}

/// Extract historian configs from project tags.
pub fn history_configs(project: &Project) -> Vec<HistoryTagConfig> {
    project
        .tags
        .iter()
        .filter_map(|tag| {
            tag.history.as_ref().map(|history| HistoryTagConfig {
                path: TagPath::from(&tag.path),
                rate_ms: history.rate_ms.unwrap_or(1_000),
                deadband: history.deadband.unwrap_or(0.0),
            })
        })
        .collect()
}

/// Extract alarm definitions from project alarms.
pub fn alarm_definitions(project: &Project) -> anyhow::Result<Vec<AlarmDefinition>> {
    project
        .alarms
        .iter()
        .map(|alarm| {
            Ok(AlarmDefinition {
                id: alarm.id.clone(),
                label: alarm.label.clone(),
                priority: alarm.priority,
                tag_path: TagPath::from(&alarm.tag_path),
                condition: alarm_condition(&alarm.condition)?,
                message: alarm.message.clone(),
                enabled: alarm.enabled,
                require_ack: alarm.require_ack,
            })
        })
        .collect()
}

fn alarm_condition(condition: &AlarmConditionConfig) -> anyhow::Result<AlarmCondition> {
    Ok(match condition {
        AlarmConditionConfig::HighLimit { threshold } => AlarmCondition::HighLimit {
            threshold: *threshold,
        },
        AlarmConditionConfig::LowLimit { threshold } => AlarmCondition::LowLimit {
            threshold: *threshold,
        },
        AlarmConditionConfig::Equals { value } => AlarmCondition::Equals {
            value: serde_json::from_value(value.clone())?,
        },
        AlarmConditionConfig::Deviation {
            setpoint,
            tolerance,
        } => AlarmCondition::Deviation {
            setpoint: *setpoint,
            tolerance: *tolerance,
        },
        AlarmConditionConfig::Digital { active_when } => AlarmCondition::Digital {
            active_when: *active_when,
        },
    })
}

fn group_tags_by_driver(project: &Project) -> HashMap<DriverId, Vec<TagConfig>> {
    let mut grouped: HashMap<DriverId, Vec<TagConfig>> = HashMap::new();
    for tag in &project.tags {
        grouped
            .entry(DriverId::from(&tag.driver))
            .or_default()
            .push(tag.clone());
    }
    grouped
}

async fn run_driver(
    driver: DriverConfig,
    tags: Vec<TagConfig>,
    store: TagStore,
    connection: watch::Sender<Option<Connection>>,
) {
    let status_path = status_path(&driver.id);
    let mut backoff = INITIAL_BACKOFF;
    loop {
        let Ok(mut device) = build_driver(&driver.driver_type) else {
            let message = format!("error: unknown driver type '{}'", driver.driver_type);
            publish_status(&store, &status_path, &message);
            publish_bad_for_tags(&tags, &store, message);
            return;
        };
        publish_status(&store, &status_path, "connecting");
        let attempt = async {
            let mut config = driver.config.clone();
            if let Some(fields) = config.as_object_mut() {
                fields.remove("freshness_timeout_ms");
            }
            device.connect(config).await?;
            run_subscription_until_disconnect(
                &driver,
                &tags,
                &store,
                device.as_ref(),
                &connection,
                &mut backoff,
            )
            .await
        };
        let outcome = tokio::select! {
            _ = connection.closed() => return,
            result = AssertUnwindSafe(attempt).catch_unwind() => result,
        };
        connection.send_replace(None);
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                warn!(driver_id=%driver.id,%error,"driver connection or subscription failed")
            }
            Err(_) => warn!(driver_id=%driver.id,"driver panicked during streaming"),
        }
        publish_status(&store, &status_path, "disconnected");
        publish_bad_for_tags(&tags, &store, "disconnected".to_string());
        let _ = AssertUnwindSafe(device.disconnect()).catch_unwind().await;
        drop(device);
        tokio::select! {
            _ = connection.closed() => return,
            _ = sleep_backoff(&mut backoff) => {}
        }
    }
}

fn build_driver(kind: &str) -> anyhow::Result<Box<dyn Driver>> {
    Ok(match kind {
        "rockwell" => Box::new(RockwellDriver::new()),
        "modbus" => Box::new(ModbusDriver::new()),
        "mqtt" => Box::new(MqttDriver::new()),
        "ads" => Box::new(AdsDriver::new()),
        "opcua" => Box::new(OpcUaDriver::new()),
        _ => anyhow::bail!("unknown driver type '{kind}'"),
    })
}

// One deadline per sampled address, shared by its aliases. Change-only
// subscriptions leave the policy disabled unless configured for refresh.
struct Signals<'a> {
    store: &'a TagStore,
    paths: HashMap<&'a str, Vec<&'a str>>,
    timeout: Option<Duration>,
    pending: HashMap<&'a str, time::Instant>,
    deadlines: BTreeSet<(time::Instant, &'a str)>,
}

impl Signals<'_> {
    fn write_failed(&self, address: &TagAddress, error: &DriverError) {
        // Even a transient Connecting error ends this write attempt.
        let diagnostic = error.to_string();
        if let Some(destinations) = self.paths.get(address.raw.as_str()) {
            for path in destinations {
                self.store.invalidate(*path, Quality::Bad, &diagnostic);
            }
        } else {
            self.store
                .invalidate(&address.raw, Quality::Bad, &diagnostic);
        }
    }

    fn observe(&mut self, update: DriverUpdate) {
        let Some((&address, destinations)) = self.paths.get_key_value(update.address.raw.as_str())
        else {
            return;
        };
        if let Some(timeout) = self.timeout {
            if let Some(previous) = self.pending.remove(address) {
                self.deadlines.remove(&(previous, address));
            }
            if update.quality == Quality::Good {
                let received = time::Instant::now();
                let deadline = received.checked_add(timeout).unwrap_or(received);
                self.pending.insert(address, deadline);
                self.deadlines.insert((deadline, address));
            }
        }
        if let Some((first, aliases)) = destinations.split_first() {
            for path in aliases {
                self.store.publish_driver(
                    *path,
                    update.value.clone(),
                    update.quality,
                    update.ts_ms,
                );
            }
            self.store
                .publish_driver(*first, update.value, update.quality, update.ts_ms);
        }
    }

    // Keep checking deadlines while waiting for a sample or a slow write.
    // No detached timers survive subscription replacement or reconnect.
    async fn watch<T>(&mut self, work: impl Future<Output = T>) -> T {
        tokio::pin!(work);
        while let Some(&(deadline, address)) = self.deadlines.first() {
            tokio::select! {
                biased;
                _ = time::sleep_until(deadline) => {
                    self.deadlines.pop_first();
                    self.pending.remove(address);
                    if let Some(destinations) = self.paths.get(address) {
                        for path in destinations {
                            self.store.invalidate(*path, Quality::Stale, "refresh overdue");
                        }
                    }
                }
                result = &mut work => return result,
            }
        }
        work.await
    }
}

/// A dropped subscription discards pending writes. An in-flight write
/// may still complete at the device after cancellation.
async fn run_subscription_until_disconnect(
    configuration: &DriverConfig,
    tags: &[TagConfig],
    store: &TagStore,
    driver: &dyn Driver,
    connection: &watch::Sender<Option<Connection>>,
    backoff: &mut Duration,
) -> openwebhmi_driver_api::DriverResult<()> {
    let driver_id = &configuration.id;
    let mut paths = HashMap::<&str, Vec<&str>>::new();
    let mut addresses = Vec::new();
    for tag in tags {
        let destinations = paths.entry(&tag.address).or_default();
        if destinations.is_empty() {
            addresses.push(TagAddress::new(tag.address.clone()));
        }
        destinations.push(&tag.path);
    }
    let mut signals = Signals {
        store,
        paths,
        timeout: freshness_timeout(configuration)?,
        pending: HashMap::new(),
        deadlines: BTreeSet::new(),
    };
    let mut stream = driver.subscribe_events(addresses).await?;
    info!(%driver_id,"driver subscribed");

    // A new receiver per subscription prevents queued actions crossing a reconnect.
    let (sender, mut commands) = mpsc::channel(1);
    let (writes, mut write_rx) = mpsc::channel(WRITE_QUEUE_CAPACITY);
    connection.send_replace(Some(Connection::new(sender, writes)));
    publish_status(store, &status_path(driver_id), "connected");
    loop {
        tokio::select! {
            Some(command) = commands.recv() => signals.watch(command.run(driver)).await,
            update = signals.watch(stream.next()) => {
                let Some(DriverEvent::Tag(update)) = update else { return Ok(()); };
                if update.quality == Quality::Good { *backoff = INITIAL_BACKOFF; }
                signals.observe(update);
            }
            Some(PendingWrite { command, started, reply }) = write_rx.recv() => {
                started.store(true, Ordering::Release);
                let result = signals.watch(driver.write(&command.address, command.value)).await;
                if let Err(err) = result {
                    warn!(
                        %driver_id,
                        address = %command.address.raw,
                        error = %err,
                        "driver write failed"
                    );
                    signals.write_failed(&command.address, &err);
                    let _ = reply.send(Err("driver write failed, outcome unknown"));
                } else {
                    let _ = reply.send(Ok(()));
                }
            }
        }
    }
}

fn publish_bad_for_tags(tags: &[TagConfig], store: &TagStore, message: String) {
    for tag in tags {
        store.invalidate(&tag.path, Quality::Bad, &message);
    }
}

fn publish_status(store: &TagStore, path: &str, status: &str) {
    store.publish(path, TagValue::String(status.to_string()), Quality::Good);
}

fn status_path(driver_id: &str) -> String {
    format!("{STATUS_PREFIX}/{driver_id}/status")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script_writes::GatewayTagWriteSink;
    use crate::server::{AuthContext, serve_with_project_store_driver_handles_and_auth};
    use futures_util::SinkExt;
    use openwebhmi_audit_log::{AuditEvent, AuditLog, WriteSource};
    use openwebhmi_auth::{Role, SessionManager, UserStore};
    use openwebhmi_backup::{BackupOptions, RestoreOptions, export_project, import_project};
    use openwebhmi_driver_api::MockDriver;
    use openwebhmi_project_store::{RevisionAction, ScriptConfig, ScriptTriggerConfig};
    use openwebhmi_protocol::{CommandOutcome, ServerMessage};
    use openwebhmi_scripting::{
        ScriptEvent, ScriptHost, ScriptHostOptions, ScriptStatus, TagWriteSink,
    };
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;
    use tokio_tungstenite::{connect_async, tungstenite::Message};

    use openwebhmi_project_store::store::validate_project;

    #[tokio::test]
    async fn driver_health_requires_live_connection_and_both_channels() {
        let (connection, online) = watch::channel(None);
        let handle = DriverHandle { online };
        let health = handle.health();
        assert!(!health.is_connected());
        for close_commands in [true, false] {
            let (commands, pending_commands) = mpsc::channel(1);
            let (writes, pending_writes) = mpsc::channel(1);
            connection.send_replace(Some(Connection::new(commands, writes)));
            assert!(handle.is_connected());
            assert!(health.is_connected());
            if close_commands {
                drop(pending_commands);
            } else {
                drop(pending_writes);
            }
            assert!(!health.is_connected());
            assert!(!handle.is_connected());
        }
        let (commands, _pending_commands) = mpsc::channel(1);
        let (writes, _pending_writes) = mpsc::channel(1);
        connection.send_replace(Some(Connection::new(commands, writes)));
        let active = connection.send_replace(None);
        assert!(!health.is_connected());
        connection.send_replace(active);
        assert!(health.is_connected());
        drop(connection);
        assert!(!health.is_connected());
    }

    #[cfg(feature = "sim-tests")]
    #[tokio::test]
    async fn raw_writes_do_not_cross_modbus_reconnect() {
        let (listener, endpoint) = sim_modbus::bind_ephemeral().await.unwrap();
        let store = TagStore::new();
        let mut status = store.subscribe(status_path("mb"));
        let mut fresh = store.subscribe("mb/fresh");
        let project = Project {
            id: "test".into(),
            schema_version: 1,
            name: "test".into(),
            version: 0,
            drivers: vec![DriverConfig {
                id: "mb".into(),
                driver_type: "modbus".into(),
                config: json!({
                    "transport": "tcp", "host": endpoint.ip().to_string(),
                    "port": endpoint.port(), "poll_rate_ms": 50
                }),
            }],
            tags: [("mb/stale", "1/coils/1"), ("mb/fresh", "1/coils/2")]
                .map(|(path, address)| TagConfig {
                    path: path.into(),
                    driver: "mb".into(),
                    address: address.into(),
                    history: None,
                })
                .into(),
            views: vec![],
            alarms: vec![],
            theme: None,
            scripts: vec![],
        };
        let handles = spawn_project(project, store).unwrap();
        let handle = &handles[&DriverId::from("mb")];
        let set = |address| WriteCommand {
            address: TagAddress::new(address),
            value: TagValue::Bool(true),
        };
        time::timeout(Duration::from_secs(5), async {
            let (socket, _) = listener.accept().await.unwrap();
            socket.readable().await.unwrap();
            drop(socket);
            while status.recv().await.unwrap().value != TagValue::String("disconnected".into()) {}
            let offline = handle.try_write(set("1/coils/1"));
            let state = sim_modbus::default_state();
            let server = tokio::spawn(sim_modbus::serve(listener, state.clone()));
            while fresh.recv().await.unwrap().quality != Quality::Good {}
            handle.try_write(set("1/coils/2")).unwrap();
            // Seeing the later write establishes a FIFO barrier for any replay.
            while fresh.recv().await.unwrap().value != TagValue::Bool(true) {}
            server.abort();
            assert_eq!(state.lock().await.coil(1).await, Some(false));
            assert_eq!(offline, Err(WriteEnqueueError::Closed));
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn raw_write_socket_reports_busy_then_discarded_and_offline() {
        let (writes, pending) = mpsc::channel(1);
        let (connection, online) =
            watch::channel(Some(Connection::new(mpsc::channel(1).0, writes)));
        let handles = HashMap::from([(DriverId::from("cell"), DriverHandle { online })]);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let gateway = tokio::spawn(crate::server::serve_with_driver_handles(
            listener,
            TagStore::new(),
            handles,
        ));
        let (mut socket, _) = connect_async(format!("ws://{address}")).await.unwrap();
        let write = |path: &str| {
            Message::Text(
                serde_json::to_string(&openwebhmi_protocol::ClientMessage::TagWrite {
                    path: TagPath::new(path),
                    value: TagValue::Real(17.0),
                })
                .unwrap()
                .into(),
            )
        };
        macro_rules! expect_failure {
            ($code:literal, $path:literal, $reason:literal) => {{
                let frame = time::timeout(Duration::from_secs(5), socket.next())
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap()
                    .into_text()
                    .unwrap();
                let ServerMessage::Error { code, message } = serde_json::from_str(&frame).unwrap()
                else {
                    panic!("expected write failure, received {frame}");
                };
                assert_eq!(code, $code);
                assert!(
                    message.contains($path) && message.contains($reason),
                    "{message}"
                );
            }};
        }

        socket.send(write("cell/queued")).await.unwrap();
        socket.send(write("cell/full")).await.unwrap();
        expect_failure!("tag.write.busy", "cell/full", "full");
        connection.send_replace(None);
        drop(pending);
        expect_failure!("tag.write.failed", "cell/queued", "before dispatch");
        socket.send(write("cell/offline")).await.unwrap();
        expect_failure!("tag.write.failed", "cell/offline", "offline");
        gateway.abort();
    }

    #[tokio::test]
    async fn known_script_write_waits_for_driver_result_without_publishing() {
        for result in [Ok(()), Err("driver write failed, outcome unknown")] {
            let (writes, mut pending) = mpsc::channel(1);
            let (_connection, online) =
                watch::channel(Some(Connection::new(mpsc::channel(1).0, writes)));
            let handles = HashMap::from([(DriverId::from("cell"), DriverHandle { online })]);
            let audit = AuditLog::memory().unwrap();
            let mut events = audit.subscribe();
            let store = TagStore::new();
            let path = TagPath::new("cell/1/coils/3");
            store.publish(&path, TagValue::Bool(false), Quality::Good);
            let feedback = store.subscribe(&path);
            let sink = GatewayTagWriteSink::with_audit_log(handles, store.clone(), Some(audit));
            sink.enqueue(&path, TagValue::Bool(true)).unwrap();
            let write = pending.try_recv().unwrap();
            assert_eq!(write.command.address, TagAddress::new("1/coils/3"));
            assert_eq!(write.command.value, TagValue::Bool(true));
            assert!(events.is_empty(), "enqueue cannot prove driver success");
            assert!(feedback.is_empty());

            write.reply.send(result).unwrap();
            drop(sink);
            let entry = events.recv().await.unwrap();
            assert!(matches!(entry.kind, AuditEvent::TagWrite {
                path: recorded, value: TagValue::Bool(true), source: WriteSource::Script,
                success, error,
            } if recorded == path && success == result.is_ok() && error.as_deref() == result.err()));
            assert!(matches!(events.recv().await, Err(RecvError::Closed)));
            assert!(feedback.is_empty());
            assert_eq!(store.get(&path).unwrap().value, TagValue::Bool(false));
        }
    }

    #[tokio::test]
    async fn raw_write_dropped_before_dispatch_is_audited_as_failed() {
        let (writes, pending) = mpsc::channel(1);
        let (_connection, online) =
            watch::channel(Some(Connection::new(mpsc::channel(1).0, writes)));
        let handles = HashMap::from([(DriverId::from("cell"), DriverHandle { online })]);
        let audit = AuditLog::memory().unwrap();
        let mut events = audit.subscribe();
        let sink = GatewayTagWriteSink::with_audit_log(handles, TagStore::new(), Some(audit));
        let path = TagPath::new("cell/speed");
        sink.enqueue(&path, TagValue::Real(17.0)).unwrap();
        drop(pending);
        let entry = time::timeout(Duration::from_secs(5), events.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(entry.kind, AuditEvent::TagWrite {
            path: recorded, success: false, error: Some(reason), ..
        } if recorded == path && reason.contains("before dispatch")));
        assert!(events.is_empty());
    }

    #[tokio::test]
    async fn script_namespace_rejection_reaches_python_and_preserves_feedback() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("route.py");
        std::fs::write(
            &file,
            r#"
import system

@system.on_tag_change("cell/trigger")
def route(tag):
    try:
        system.tag.write("cel/speed", 9)
    except RuntimeError as error:
        system.tag.write("mem/result", str(error))
    else:
        system.tag.write("mem/result", "unexpected success")
"#,
        )
        .unwrap();
        let store = TagStore::new();
        store.publish("cel/speed", TagValue::Int(3), Quality::Bad);
        let mut result = store.subscribe("mem/result");
        let sink = GatewayTagWriteSink::new(DriverHandles::new(), store.clone());
        let host = ScriptHost::spawn(
            "routing",
            store.clone(),
            Arc::new(sink),
            vec![ScriptConfig {
                id: "route".into(),
                path: file.to_string_lossy().into_owned(),
                enabled: true,
                triggers: vec![ScriptTriggerConfig::OnTagChange {
                    path: "cell/trigger".into(),
                }],
                handler_timeout_ms: None,
            }],
            ScriptHostOptions::default(),
        );
        let mut events = host.subscribe_events();
        let observed = time::timeout(Duration::from_secs(10), async {
            while !matches!(
                events.recv().await.unwrap(),
                ScriptEvent::Status {
                    status: ScriptStatus::Ready,
                    ..
                }
            ) {}
            store.publish("cell/trigger", TagValue::Bool(true), Quality::Good);
            result.recv().await.unwrap()
        })
        .await;
        host.shutdown().await;
        let observed = observed.unwrap();
        assert_eq!(
            observed.value,
            TagValue::String("unknown driver 'cel'".into())
        );
        assert_eq!(observed.quality, Quality::Good);
        let untouched = store.get("cel/speed").unwrap();
        assert_eq!(untouched.value, TagValue::Int(3));
        assert_eq!(untouched.quality, Quality::Bad);
    }

    #[test]
    fn script_namespace_rejects_ambiguous_driver_ids() {
        let mut project = load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/projects/phase1-demo/project.toml"
        ))
        .unwrap();
        assert!(!project.scripts.is_empty());
        for id in ["mem", "mem/cell"] {
            project.drivers.push(DriverConfig {
                id: id.into(),
                driver_type: "rockwell".into(),
                config: json!({}),
            });
            assert!(
                validate_project(&project)
                    .unwrap_err()
                    .to_string()
                    .contains("mem/")
            );
            let scripts = std::mem::take(&mut project.scripts);
            validate_project(&project).unwrap();
            project.scripts = scripts;
            project.drivers.pop();
        }
    }

    #[test]
    fn validates_driver_references_and_path_prefixes() {
        let project = Project {
            id: "test".to_string(),
            schema_version: 1,
            name: "test".to_string(),
            version: 0,
            drivers: vec![DriverConfig {
                id: "rockwell-1".to_string(),
                driver_type: "rockwell".to_string(),
                config: serde_json::json!({}),
            }],
            tags: vec![TagConfig {
                path: "other/Pressure".to_string(),
                driver: "rockwell-1".to_string(),
                address: "Pressure".to_string(),
                history: None,
            }],
            alarms: Vec::new(),
            theme: None,
            scripts: Vec::new(),
            views: Vec::new(),
        };

        assert!(validate_project(&project).is_err());
    }

    #[tokio::test]
    async fn monitor_configuration_is_bounded_and_survives_reopen_and_backup() {
        let (listener, endpoint) = sim_modbus::bind_ephemeral().await.unwrap();
        let directory = tempfile::tempdir().unwrap();
        let source = ProjectStore::open(directory.path()).unwrap();
        let meta = json!({"name":"Inputs","schema_version":1,"drivers":[{"id":"mb","type":"modbus",
            "config":{"monitor_only":true,"transport":"tcp","host":endpoint.ip().to_string(),
                "port":endpoint.port(),"poll_rate_ms":100,"freshness_timeout_ms":1000}}],
            "tags":[{"path":"mb/a","driver":"mb","address":"1/input/0"},
                    {"path":"mb/b","driver":"mb","address":"1/input/1"},
                    {"path":"mb/c","driver":"mb","address":"1/discrete/0"}]});
        source
            .save_artifact("demo", ArtifactKind::ProjectMeta, meta)
            .unwrap();
        source.save_artifact("demo",ArtifactKind::View{id:"home".into()},json!({
            "id":"home","title":"Inputs","schema_version":1,"root":{"id":"monitor","kind":"IoMonitor","props":{}}
        })).unwrap();
        let project = source.load("demo").unwrap();
        assert!(spawn_project(project.clone(), TagStore::new()).is_err());
        for address in ["1/holding/0", "1/coils/0", "1/input/1", "broken"] {
            let mut invalid = project.clone();
            invalid.tags[0].address = address.into();
            assert!(monitor_inputs(&invalid).is_err());
        }
        let mut redirected = project.clone();
        redirected.drivers[0].config["host"] = json!("other");
        assert!(!same_monitor(&project, &redirected));
        let groups = monitor_inputs(&project).unwrap().unwrap();
        let source = source.with_input_monitor(project.id.clone(), groups);
        assert!(
            source
                .save_artifact("demo", ArtifactKind::Tags, json!([]))
                .is_err()
        );
        let mut candidate = json!({"schema_version":1,"project_id":"demo","modbus_poll_ms":200,
            "tags":project.tags,"views":project.views,"alarms":[]});
        let version = project.version;
        for rate in [json!(0), json!(49), json!(60001), json!(null)] {
            let mut invalid = candidate.clone();
            invalid["modbus_poll_ms"] = rate;
            assert!(
                source
                    .deploy(
                        "demo",
                        "admin",
                        RevisionAction::Review,
                        version,
                        0,
                        Some(invalid)
                    )
                    .is_err()
            );
        }
        for (first, second) in [
            ("1/input/1", "1/input/1"),
            ("1/input/2", "1/input/1"),
            ("1/discrete/0", "1/input/0"),
        ] {
            let mut invalid = candidate.clone();
            invalid["tags"][0]["address"] = json!(first);
            invalid["tags"][if first == "1/discrete/0" { 2 } else { 1 }]["address"] = json!(second);
            assert!(
                source
                    .deploy(
                        "demo",
                        "admin",
                        RevisionAction::Review,
                        version,
                        0,
                        Some(invalid)
                    )
                    .is_err()
            );
        }
        let server = tokio::spawn(sim_modbus::serve(listener, sim_modbus::default_state()));
        let store = TagStore::new();
        let mut status = store.subscribe(status_path("mb"));
        let (service, health) = input_monitor_observed(project.clone(), store, source.clone());
        assert!(!health.is_connected());
        let monitor = tokio::spawn(service);
        time::timeout(Duration::from_secs(5), async {
            while status.recv().await.unwrap().value != TagValue::String("connected".into()) {}
        })
        .await
        .unwrap();
        assert!(health.is_connected());
        let mut events = source.subscribe_changes(Some("demo"));
        source
            .deploy(
                "demo",
                "admin",
                RevisionAction::Stage,
                version,
                0,
                Some(candidate.clone()),
            )
            .unwrap();
        assert!(events.try_recv().is_err());
        source
            .deploy("demo", "admin", RevisionAction::Publish, version, 1, None)
            .unwrap();
        assert_eq!(events.try_recv().unwrap().artifact, ArtifactKind::Tags);
        time::timeout(Duration::from_secs(5), async {
            while status.recv().await.unwrap().value != TagValue::String("connected".into()) {}
        })
        .await
        .unwrap();
        assert!(health.is_connected());
        monitor.abort();
        assert!(monitor.await.unwrap_err().is_cancelled());
        assert!(!health.is_connected());
        server.abort();
        candidate["tags"][0]["address"] = json!("1/input/1");
        candidate["tags"][1]["address"] = json!("1/input/0");
        source
            .deploy(
                "demo",
                "admin",
                RevisionAction::Stage,
                version + 1,
                2,
                Some(candidate),
            )
            .unwrap();
        source
            .deploy(
                "demo",
                "admin",
                RevisionAction::Publish,
                version + 1,
                3,
                None,
            )
            .unwrap();
        let reopened = ProjectStore::open(directory.path()).unwrap();
        let active = reopened.load("demo").unwrap();
        assert_eq!(active.drivers[0].config["poll_rate_ms"], 200);
        assert_eq!(active.drivers[0].config["freshness_timeout_ms"], 1000);
        assert!(same_monitor(&project, &active));
        let mut changed = active.clone();
        changed.drivers[0].config["freshness_timeout_ms"] = json!(500);
        assert!(!same_monitor(&project, &changed));
        assert_eq!(active.tags[0].address, "1/input/1");
        let archive = export_project(&reopened, "demo", BackupOptions::default()).unwrap();
        let target = tempfile::tempdir().unwrap();
        let restored = ProjectStore::open(target.path()).unwrap();
        import_project(&restored, &archive, RestoreOptions::default()).unwrap();
        let recovered = restored.load("demo").unwrap();
        assert_eq!(recovered.drivers, active.drivers);
        assert_eq!(recovered.tags, active.tags);
        assert!(monitor_inputs(&recovered).unwrap().is_some());
    }

    #[test]
    fn loads_phase1_demo_through_project_store() {
        let project =
            load("../../examples/projects/phase1-demo/project.toml").unwrap_or_else(|_| {
                load("examples/projects/phase1-demo/project.toml").expect("phase1 demo loads")
            });

        assert_eq!(project.id, "phase1-demo");
        assert_eq!(project.drivers[0].id, "rockwell-1");
        assert!(
            project
                .tags
                .iter()
                .any(|tag| tag.path == "rockwell-1/Pressure")
        );
    }

    #[test]
    fn freshness_configuration_is_checked_before_driver_start() {
        let mut project = load("../../examples/projects/phase1-demo/project.toml")
            .or_else(|_| load("examples/projects/phase1-demo/project.toml"))
            .unwrap();
        for invalid in [json!(0), json!(-5), json!(1.5), json!("100"), json!(null)] {
            project.drivers[0].config["freshness_timeout_ms"] = invalid;
            assert!(monitor_inputs(&project).is_err());
        }
    }

    #[test]
    fn rejected_write_and_disconnect_keep_last_numeric_sample_for_every_alias() {
        let store = TagStore::new();
        let paths = ["mock/speed", "mock/speedAlias"];
        let tags = paths.map(|path| TagConfig {
            path: path.into(),
            driver: "mock".into(),
            address: "speed".into(),
            history: None,
        });
        let mut signals = Signals {
            store: &store,
            paths: HashMap::from([("speed", paths.to_vec())]),
            timeout: None,
            pending: HashMap::new(),
            deadlines: BTreeSet::new(),
        };
        let address = TagAddress::new("speed");
        signals.observe(DriverUpdate {
            address: address.clone(),
            value: TagValue::Real(13.5),
            quality: Quality::Good,
            ts_ms: 123,
        });
        let check_fault = || {
            for path in paths {
                let sample = store.get(path).unwrap();
                assert_eq!(sample.value, TagValue::Real(13.5));
                assert_eq!(sample.driver_ts_ms, Some(123));
                assert_eq!(sample.quality, Quality::Bad);
            }
        };
        signals.write_failed(&address, &DriverError::Connecting);
        check_fault();
        publish_bad_for_tags(&tags, &store, "disconnected".into());
        check_fault();
    }

    #[test]
    fn freshness_disconnect_preserves_typed_value_once() {
        let store = TagStore::new();
        let tags = [TagConfig {
            path: "mock/a".into(),
            driver: "mock".into(),
            address: "sensor".into(),
            history: None,
        }];
        store.publish("mock/a", TagValue::Int(0), Quality::Good);
        let mut updates = store.subscribe("mock/a");
        for _ in 0..2 {
            publish_bad_for_tags(&tags, &store, "disconnected".into());
        }
        let lost = updates.try_recv().unwrap();
        assert_eq!(lost.quality, Quality::Bad);
        assert_eq!(lost.value, TagValue::Int(0));
        assert!(updates.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn freshness_uses_per_address_receipt_time_and_stops_with_the_subscription() {
        let store = TagStore::new();
        let mut configuration = DriverConfig {
            id: "mock".into(),
            driver_type: "mock".into(),
            config: json!({}),
        };
        let open = |configuration: &DriverConfig| Signals {
            store: &store,
            paths: HashMap::from([("A", vec!["mock/a"]), ("B", vec!["mock/b"])]),
            timeout: freshness_timeout(configuration).unwrap(),
            pending: HashMap::new(),
            deadlines: BTreeSet::new(),
        };
        let sample = |address, ts_ms| DriverUpdate {
            address: TagAddress::new(address),
            value: TagValue::Int(7),
            quality: Quality::Good,
            ts_ms,
        };
        configuration.config["freshness_timeout_ms"] = json!(100);
        let mut periodic = open(&configuration);
        periodic.observe(sample("A", u64::MAX));
        periodic.observe(sample("B", 2));
        time::advance(Duration::from_millis(75)).await;
        periodic.observe(sample("A", 1));
        let mut updates = store.subscribe("mock/b");
        let lost = time::timeout(Duration::from_millis(50), periodic.watch(updates.recv()))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(lost.quality, Quality::Stale);
        assert_eq!(lost.driver_ts_ms, Some(2));
        let (initial, reader) = store.subscribe_with_snapshot("mock/b");
        assert_eq!(initial, Some(lost));
        assert!(reader.is_empty());
        let current = store.get("mock/a").unwrap();
        assert_eq!(current.quality, Quality::Good);
        assert_eq!(current.driver_ts_ms, Some(1));
        drop(periodic);
        configuration.config = json!({});
        let mut change_only = open(&configuration);
        change_only.observe(sample("A", 5));
        time::advance(Duration::from_secs(3600)).await;
        change_only.watch(std::future::ready(())).await;
        let still_current = store.get("mock/a").unwrap();
        assert_eq!(still_current.quality, Quality::Good);
        assert_eq!(still_current.driver_ts_ms, Some(5));
    }

    #[tokio::test(start_paused = true)]
    async fn freshness_expires_once_and_identical_zero_recovers_for_aliases() {
        // Restart acquisition from a cold cache while the old sample is stale.
        for expected in [
            &[Quality::Good, Quality::Stale][..],
            &[Quality::Good, Quality::Stale, Quality::Good][..],
        ] {
            let store = TagStore::new();
            let (initial, mut updates) = store.subscribe_with_snapshot("mock/a");
            assert!(initial.is_none());
            let driver = MockDriver::new(HashMap::from([(
                TagAddress::new("sensor"),
                TagValue::Int(0),
            )]));
            let configuration = DriverConfig {
                id: "mock".into(),
                driver_type: "mock".into(),
                config: json!({"freshness_timeout_ms": 200}),
            };
            let tags = ["mock/a", "mock/b"].map(|path| TagConfig {
                path: path.into(),
                driver: "mock".into(),
                address: "sensor".into(),
                history: None,
            });

            let (connection, _online) = watch::channel(None);
            let mut backoff = INITIAL_BACKOFF;
            let run = run_subscription_until_disconnect(
                &configuration,
                &tags,
                &store,
                &driver,
                &connection,
                &mut backoff,
            );
            let observe = async {
                for &quality in expected {
                    let snapshot = updates.recv().await.unwrap();
                    assert_eq!(snapshot.quality, quality);
                    assert_eq!(snapshot.value, TagValue::Int(0));
                    assert_eq!(store.get("mock/b").unwrap().quality, quality);
                }
            };
            tokio::select! {
                result = run => panic!("subscription ended early: {result:?}"),
                result = time::timeout(Duration::from_secs(2), observe) => result.unwrap(),
            }
        }
    }

    impl MachineWrite {
        async fn execute(&self, driver: &dyn Driver, deadline: time::Instant) -> &'static str {
            let (reply, response) = oneshot::channel();
            Dispatch {
                write: self.clone(),
                deadline,
                reply,
                started: Arc::new(AtomicBool::new(false)),
            }
            .run(driver)
            .await;
            response.await.unwrap()
        }
    }

    fn signals() -> MachineWrite {
        MachineWrite {
            request: TagAddress::new("startRequest"),
            feedback: TagAddress::new("running"),
            permissive: TagAddress::new("startAllowed"),
            timeout: Duration::from_secs(1),
            remote_mode: None,
            setpoint: None,
            guard: None,
        }
    }

    fn boolean_driver() -> MockDriver {
        let command = signals();
        MockDriver::new(HashMap::from([
            (command.request, TagValue::Bool(false)),
            (command.feedback, TagValue::Bool(false)),
            (command.permissive, TagValue::Bool(true)),
        ]))
    }

    #[tokio::test(start_paused = true)]
    async fn machine_dispatch_expires_and_does_not_cross_connections() {
        let (connection, online) = watch::channel(None);
        let handle = DriverHandle { online };
        assert_eq!(handle.dispatch(signals()).await, "offline");
        let (sender, mut pending) = mpsc::channel(1);
        connection.send_replace(Some(Connection::new(sender, mpsc::channel(1).0)));
        let driver = boolean_driver();
        assert_eq!(handle.dispatch(signals()).await, "timeout");
        pending.recv().await.unwrap().run(&driver).await;
        assert_eq!(
            driver.read(&signals().request).await.unwrap(),
            TagValue::Bool(false)
        );
        let delayed = handle.dispatch(signals());
        time::advance(Duration::from_secs(2)).await;
        assert_eq!(delayed.await, "timeout");
        assert!(pending.try_recv().is_err());
        let (replacement, mut next) = mpsc::channel(1);
        let (outcome, ()) = tokio::join!(handle.dispatch(signals()), async {
            let old = pending.recv().await.unwrap();
            connection.send_replace(Some(Connection::new(replacement, mpsc::channel(1).0)));
            drop(old);
        });
        assert_eq!(outcome, "offline");
        assert!(next.try_recv().is_err());
        driver
            .write(&signals().request, TagValue::Int(0))
            .await
            .unwrap();
        assert_eq!(
            signals()
                .execute(&driver, time::Instant::now() + Duration::from_secs(1))
                .await,
            "invalid_request_tag"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn machine_dispatch_cancelled_during_final_authority_check_does_not_write() {
        let driver = boolean_driver();
        let (reply, response) = oneshot::channel();
        let response = std::sync::Mutex::new(Some(response));
        let write = MachineWrite {
            guard: Some(Arc::new(move || {
                drop(response.lock().unwrap().take());
                true
            })),
            ..signals()
        };
        let started = Arc::new(AtomicBool::new(false));
        let dispatch = Dispatch {
            write,
            deadline: time::Instant::now() + Duration::from_secs(5),
            reply,
            started: started.clone(),
        };
        dispatch.run(&driver).await;
        assert!(!started.load(Ordering::Acquire));
        assert_eq!(
            driver.read(&signals().request).await.unwrap(),
            TagValue::Bool(false)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn machine_dispatch_rechecks_authority_before_writing() {
        let command = MachineWrite {
            guard: Some(Arc::new(|| false)),
            ..signals()
        };
        let driver = boolean_driver();
        let deadline = time::Instant::now() + Duration::from_secs(5);
        driver
            .write(&command.permissive, TagValue::Bool(false))
            .await
            .unwrap();
        assert_eq!(command.execute(&driver, deadline).await, "not_permitted");
        driver
            .write(&command.permissive, TagValue::Bool(true))
            .await
            .unwrap();
        assert_eq!(
            command.execute(&driver, deadline).await,
            "authorization_changed"
        );
        assert_eq!(
            driver.read(&command.request).await.unwrap(),
            TagValue::Bool(false)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn machine_dispatch_requires_remote_mode() {
        let mode = TagAddress::new("remote");
        let mut command = MachineWrite {
            remote_mode: Some(mode.clone()),
            ..signals()
        };
        let driver = boolean_driver();
        let deadline = time::Instant::now() + Duration::from_secs(5);
        assert_eq!(
            command.execute(&driver, deadline).await,
            "remote_mode_required"
        );
        for value in [TagValue::Bool(false), TagValue::Int(1)] {
            driver.write(&mode, value).await.unwrap();
            assert_eq!(
                command.execute(&driver, deadline).await,
                "remote_mode_required"
            );
        }
        driver.write(&mode, TagValue::Bool(true)).await.unwrap();
        assert_eq!(
            driver.read(&command.request).await.unwrap(),
            TagValue::Bool(false)
        );
        command.guard = Some(Arc::new(|| true));
        assert_eq!(command.execute(&driver, deadline).await, "accepted");
    }

    #[tokio::test(start_paused = true)]
    async fn machine_dispatch_setpoint_checks_real_signals_and_preserves_observed_feedback() {
        let mut command = MachineWrite {
            setpoint: Some(17.25),
            ..signals()
        };
        let driver = MockDriver::new(HashMap::from([
            (command.request.clone(), TagValue::Real(7.0)),
            (command.feedback.clone(), TagValue::Real(4.0)),
            (command.permissive.clone(), TagValue::Bool(true)),
        ]));
        let deadline = time::Instant::now() + Duration::from_secs(5);
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            command.setpoint = Some(value);
            assert_eq!(command.execute(&driver, deadline).await, "invalid_setpoint");
        }
        command.setpoint = Some(17.25);
        for invalid in [
            TagValue::Bool(false),
            TagValue::Int(2),
            TagValue::Real(f64::NAN),
        ] {
            driver
                .write(&command.request, invalid.clone())
                .await
                .unwrap();
            assert_eq!(
                command.execute(&driver, deadline).await,
                "invalid_request_tag"
            );
            driver
                .write(&command.request, TagValue::Real(7.0))
                .await
                .unwrap();
            driver.write(&command.feedback, invalid).await.unwrap();
            assert_eq!(
                command.execute(&driver, deadline).await,
                "feedback_unavailable"
            );
        }
        driver
            .write(&command.feedback, TagValue::Real(4.0))
            .await
            .unwrap();
        driver
            .write(&command.permissive, TagValue::Bool(false))
            .await
            .unwrap();
        assert_eq!(command.execute(&driver, deadline).await, "not_permitted");
        assert_eq!(
            driver.read(&command.request).await.unwrap(),
            TagValue::Real(7.0)
        );
        driver
            .write(&command.permissive, TagValue::Bool(true))
            .await
            .unwrap();
        assert_eq!(command.execute(&driver, deadline).await, "accepted");
        assert_eq!(
            driver.read(&command.request).await.unwrap(),
            TagValue::Real(17.25)
        );
        assert_eq!(
            driver.read(&command.feedback).await.unwrap(),
            TagValue::Real(4.0)
        );
    }

    #[tokio::test]
    async fn machine_dispatch_lost_modbus_reply_leaves_outcome_unknown() {
        lost_modbus_reply(false).await;
    }

    #[tokio::test]
    async fn machine_dispatch_interrupted_after_modbus_write_leaves_outcome_unknown() {
        lost_modbus_reply(true).await;
    }

    async fn lost_modbus_reply(interrupt: bool) {
        let (listener, endpoint) = sim_modbus::bind_ephemeral().await.unwrap();
        let state = sim_modbus::default_state();
        let server = tokio::spawn(sim_modbus::serve(listener, state.clone()));
        let (proxy, address) = sim_modbus::bind_ephemeral().await.unwrap();
        let mut driver = ModbusDriver::new();
        driver
            .connect(json!({"transport":"tcp","host":address.ip().to_string(),
            "port":address.port()}))
            .await
            .unwrap();
        // Relay reads to the simulator, then lose the response *after* the
        // simulator has applied and acknowledged the single-coil write.
        let relay = async {
            let (mut client, _) = proxy.accept().await.unwrap();
            let mut device = TcpStream::connect(endpoint).await.unwrap();
            for function in [1, 1, 1, 5] {
                let mut frame = [0; 12];
                client.read_exact(&mut frame).await.unwrap();
                assert_eq!(frame[7], function);
                device.write_all(&frame).await.unwrap();
                if function == 5 {
                    let mut reply = [0; 12];
                    device.read_exact(&mut reply).await.unwrap();
                    assert_eq!(reply, frame);
                    break;
                }
                let mut reply = [0; 10];
                device.read_exact(&mut reply).await.unwrap();
                client.write_all(&reply).await.unwrap();
            }
        };
        let command = MachineWrite {
            request: TagAddress::new("1/coils/1"),
            permissive: TagAddress::new("1/coils/0"),
            feedback: TagAddress::new("1/coils/2"),
            timeout: Duration::from_secs(5),
            ..signals()
        };
        let (sender, mut pending) = mpsc::channel::<Dispatch>(1);
        let (_connection, online) =
            watch::channel(Some(Connection::new(sender, mpsc::channel(1).0)));
        let handle = DriverHandle { online };
        let worker = async {
            let dispatch = pending.recv().await.unwrap();
            if interrupt {
                tokio::select! {
                    () = relay => {}
                    () = dispatch.run(&driver) => panic!("driver finished before simulator reply"),
                }
            } else {
                tokio::join!(dispatch.run(&driver), relay);
            }
        };
        let (outcome, ()) = time::timeout(Duration::from_secs(6), async {
            tokio::join!(handle.dispatch(command), worker)
        })
        .await
        .unwrap();
        server.abort();
        assert_eq!(state.lock().await.coil(1).await, Some(true));
        assert_eq!(outcome, "timeout");
    }

    #[tokio::test]
    async fn machine_actions_use_authenticated_socket_and_audited_driver_result() {
        let directory = tempfile::tempdir().unwrap();
        let store = ProjectStore::open(directory.path()).unwrap();
        let project_id = "automated-cell-1";
        store.save_artifact(project_id,ArtifactKind::ProjectMeta,json!({
            "schema_version":1,"name":"Test","drivers":[{"id":"cell","type":"rockwell","config":{"host":"127.0.0.1","slot":0}}]
        })).unwrap();
        let tags = [
            "startRequest",
            "startAllowed",
            "running",
            "stopRequest",
            "stopAllowed",
            "stopped",
        ]
        .map(|name| json!({"path":format!("cell/{name}"),"driver":"cell","address":name}));
        store
            .save_artifact(project_id, ArtifactKind::Tags, json!(tags))
            .unwrap();
        let view = serde_json::from_str(include_str!(
            "../../../examples/projects/automated-cell-1/views/machine.json"
        ))
        .unwrap();
        store
            .save_artifact(
                project_id,
                ArtifactKind::View {
                    id: "machine".into(),
                },
                view,
            )
            .unwrap();
        let project = store.load(project_id).unwrap();
        let audit = AuditLog::memory().unwrap();
        let mut entries = audit.subscribe();
        let users = UserStore::memory().unwrap();
        let operator = users
            .create_user("operator", "simulation-only", vec![Role::Operator])
            .unwrap();
        let sessions = SessionManager::new(b"command-test".to_vec(), Duration::from_secs(120));
        let token = sessions
            .issue(&operator.id, &operator.username, &operator.roles)
            .unwrap();
        let viewer = sessions
            .issue("observer", "observer", &[Role::Viewer])
            .unwrap();
        let policy =
            include_str!("../../../examples/projects/automated-cell-1/commands.example.json");
        let auth = AuthContext::new(users.clone(), sessions);
        for invalid in [
            policy.replace("1500", "0"),
            policy.replace("cell/stopRequest", "cell/startAllowed"),
            policy.replace("cell/stopRequest", "cell/running"),
            policy.replace("1500", "5001"),
            policy.replace("cell/startRequest", "cell/other"),
            policy.replace("Operator", "Viewer"),
            policy.replace(project_id, "other"),
        ] {
            assert!(
                auth.clone()
                    .with_machine_commands(&project, &invalid, audit.clone())
                    .is_err()
            );
        }
        let auth = auth
            .with_machine_commands(&project, policy, audit.clone())
            .unwrap();
        let (sender, mut commands) = mpsc::channel::<Dispatch>(1);
        let (_connection, online) =
            watch::channel(Some(Connection::new(sender, mpsc::channel(1).0)));
        let handles = HashMap::from([(DriverId::from("cell"), DriverHandle { online })]);
        let driver = MockDriver::new(HashMap::from([
            (signals().request, TagValue::Bool(false)),
            (signals().feedback, TagValue::Bool(false)),
            (signals().permissive, TagValue::Bool(false)),
            (TagAddress::new("stopRequest"), TagValue::Bool(false)),
            (TagAddress::new("stopAllowed"), TagValue::Bool(true)),
            (TagAddress::new("stopped"), TagValue::Bool(false)),
        ]));
        let worker = driver.clone();
        let consumer = tokio::spawn(async move {
            while let Some(dispatch) = commands.recv().await {
                if dispatch.write.request.raw == "stopRequest" {
                    // Drop the driver task's reply after the device accepted the write.
                    assert_eq!(dispatch.execute(&worker).await, "accepted");
                    continue;
                }
                dispatch.run(&worker).await;
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let gateway = tokio::spawn(serve_with_project_store_driver_handles_and_auth(
            listener,
            TagStore::new(),
            Some(store.clone()),
            handles,
            auth,
        ));
        let open = json!({"kind":"view.open","project_id":project_id,"view_id":"machine"});
        let request = |id: &str, action: &str| json!({"kind":"command.request","request_id":id,"action":action});
        let (mut socket, _) = connect_async(format!("ws://{address}/?token={token}"))
            .await
            .unwrap();
        macro_rules! send {
            ($frame:expr) => {
                socket
                    .send(Message::Text($frame.to_string().into()))
                    .await
                    .unwrap()
            };
        }
        macro_rules! receive {
            () => {
                serde_json::from_str::<ServerMessage>(
                    &socket.next().await.unwrap().unwrap().into_text().unwrap(),
                )
                .unwrap()
            };
        }
        macro_rules! ready {
            () => {
                match receive!() {
                    ServerMessage::CommandReady { request_id, .. } => request_id,
                    other => panic!("expected command offer, got {other:?}"),
                }
            };
        }
        send!(open);
        let first = ready!();
        assert!(matches!(receive!(), ServerMessage::ViewDefinition { .. }));
        send!(
            json!({"kind":"tag.write","path":"cell/startRequest","value":{"type":"bool","value":true}})
        );
        assert!(matches!(receive!(),ServerMessage::Error{code,..} if code=="auth.forbidden"));
        send!(request(&first, "machine.start"));
        assert!(
            matches!(receive!(),ServerMessage::CommandResult{reason,..} if reason=="not_permitted")
        );
        let second = ready!();
        driver
            .write(&signals().permissive, TagValue::Bool(true))
            .await
            .unwrap();
        send!(request(&first, "machine.start"));
        assert!(
            matches!(receive!(),ServerMessage::CommandResult{reason,..} if reason=="not_authorized")
        );
        assert_eq!(
            driver.read(&signals().request).await.unwrap(),
            TagValue::Bool(false)
        );
        send!(request(&second, "machine.start"));
        assert!(
            matches!(receive!(),ServerMessage::CommandResult{request_id,outcome:CommandOutcome::Accepted,..} if request_id==second)
        );
        assert_eq!(
            driver.read(&signals().request).await.unwrap(),
            TagValue::Bool(true)
        );
        assert_eq!(
            driver.read(&signals().feedback).await.unwrap(),
            TagValue::Bool(false)
        );
        let third = ready!();
        send!(request(&third, "other.start"));
        assert!(
            matches!(receive!(),ServerMessage::CommandResult{reason,..} if reason=="not_authorized")
        );
        let interrupted = ready!();
        send!(request(&interrupted, "machine.stop"));
        assert!(matches!(
            receive!(),
            ServerMessage::CommandResult {
                outcome: CommandOutcome::Timeout,
                ..
            }
        ));
        drop(socket);
        (socket, _) = connect_async(format!("ws://{address}/?token={token}"))
            .await
            .unwrap();
        send!(open);
        let closed = ready!();
        assert!(matches!(receive!(), ServerMessage::ViewDefinition { .. }));
        let lookup =
            json!({"kind":"command.lookup","request_id":interrupted,"action":"machine.stop"});
        send!(lookup);
        assert!(matches!(receive!(),ServerMessage::CommandStatus(status)
            if status.request_id == interrupted && status.outcome == CommandOutcome::Timeout));
        assert_eq!(
            driver.read(&TagAddress::new("stopRequest")).await.unwrap(),
            TagValue::Bool(true)
        );
        assert_eq!(
            driver.read(&TagAddress::new("stopped")).await.unwrap(),
            TagValue::Bool(false)
        );
        send!(request(&interrupted, "machine.stop"));
        assert!(
            matches!(receive!(),ServerMessage::CommandResult{reason,..} if reason=="not_authorized")
        );
        send!(lookup);
        assert!(matches!(receive!(),ServerMessage::CommandStatus(status)
            if status.request_id == interrupted && status.outcome == CommandOutcome::Timeout));
        send!(json!({"kind":"command.lookup","request_id":interrupted,"action":"machine.start"}));
        assert!(matches!(receive!(),ServerMessage::CommandStatus(status)
            if status.reason=="unknown_request" && status.outcome==CommandOutcome::Timeout));
        send!(json!({"kind":"view.close","project_id":project_id,"view_id":"machine"}));
        send!(request(&closed, "machine.start"));
        assert!(
            matches!(receive!(),ServerMessage::CommandResult{reason,..} if reason=="not_authorized")
        );
        send!(open);
        let last = ready!();
        assert!(matches!(receive!(), ServerMessage::ViewDefinition { .. }));
        users.delete_user(&operator.id).unwrap();
        send!(request(&last, "machine.start"));
        assert!(
            matches!(receive!(),ServerMessage::CommandResult{reason,..} if reason=="authorization_changed")
        );
        drop(socket);
        let (new_socket, _) = connect_async(format!("ws://{address}/?token={viewer}"))
            .await
            .unwrap();
        socket = new_socket;
        socket
            .send(Message::Text(open.to_string().into()))
            .await
            .unwrap();
        assert!(matches!(receive!(), ServerMessage::ViewDefinition { .. }));
        socket
            .send(Message::Text(
                request(&last, "machine.start").to_string().into(),
            ))
            .await
            .unwrap();
        assert!(
            matches!(receive!(),ServerMessage::CommandResult{reason,..} if reason=="not_authorized")
        );
        for attempt in 0..9 {
            for expected in ["request", "authorization", "result"] {
                let entry = entries.try_recv().unwrap();
                assert_eq!(
                    entry.user.as_deref(),
                    Some(if attempt == 8 { "observer" } else { "operator" })
                );
                let AuditEvent::MachineCommand {
                    stage,
                    dispatch_intent,
                    ..
                } = entry.kind
                else {
                    panic!("expected a machine command");
                };
                assert_eq!(stage, expected);
                assert_eq!(
                    dispatch_intent.is_some(),
                    stage == "authorization" && matches!(attempt, 0 | 2 | 4)
                );
            }
        }
        gateway.abort();
        consumer.abort();
    }

    #[test]
    fn routes_each_project_driver_by_type() {
        for (kind, family) in [
            ("modbus", "Modbus TCP/RTU"),
            ("opcua", "OPC UA"),
            ("mqtt", "MQTT + Sparkplug B"),
            ("ads", "TwinCAT ADS"),
            ("rockwell", "EtherNet/IP-CIP"),
        ] {
            assert_eq!(build_driver(kind).unwrap().metadata().family, family);
        }
        assert!(build_driver("nonexistent").is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn unsupported_driver_exits_without_retry() {
        let store = TagStore::new();

        let (connection, _online) = watch::channel(None);
        let config = DriverConfig {
            id: "unknown".into(),
            driver_type: "nonexistent".into(),
            config: json!({"host":false}),
        };
        time::timeout(
            Duration::from_secs(1),
            run_driver(config, vec![], store.clone(), connection),
        )
        .await
        .unwrap();
        assert!(
            matches!(store.get(status_path("unknown")).unwrap().value,TagValue::String(message) if message.contains("unknown driver type"))
        );
    }

    #[cfg(feature = "sim-tests")]
    #[tokio::test]
    async fn modbus_silent_socket_marks_bad_then_resubscribes() {
        let (listener, endpoint) = sim_modbus::bind_ephemeral().await.unwrap();
        let store = TagStore::new();
        let mut ready = store.subscribe("mb/ready");

        let (connection, _online) = watch::channel(None);
        let driver = DriverConfig {
            id: "mb".into(),
            driver_type: "modbus".into(),
            config: json!({
                "transport": "tcp", "host": endpoint.ip().to_string(), "port": endpoint.port(),
                "request_timeout_ms": 250
            }),
        };
        let tag = TagConfig {
            path: "mb/ready".into(),
            driver: "mb".into(),
            address: "1/coils/0".into(),
            history: None,
        };
        let task = tokio::spawn(run_driver(driver, vec![tag], store, connection));
        time::timeout(Duration::from_secs(5), async {
            // Keep the first socket open without responding. Only a new connection
            // can reach the simulator, so a successful update proves resubscription.
            let (silent, _) = listener.accept().await.unwrap();
            silent.readable().await.unwrap();
            let server = tokio::spawn(sim_modbus::serve(listener, sim_modbus::default_state()));
            assert_eq!(ready.recv().await.unwrap().quality, Quality::Bad);
            let recovered = ready.recv().await.unwrap();
            assert_eq!(recovered.quality, Quality::Good);
            assert_eq!(recovered.value, TagValue::Bool(true));
            server.abort();
        })
        .await
        .unwrap();
        task.abort();
    }

    #[cfg(feature = "sim-tests")]
    #[tokio::test]
    async fn opcua_project_keeps_healthy_node_live_and_marks_loss() {
        let (listener, address) = sim_modbus::bind_ephemeral().await.unwrap();
        let modbus = tokio::spawn(sim_modbus::serve(listener, sim_modbus::default_state()));
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = socket.local_addr().unwrap();
        let sim = sim_opcua::start_with_listener(socket).await.unwrap();
        let directory = tempfile::tempdir().unwrap();
        let source = ProjectStore::open(directory.path()).unwrap();
        let metadata = json!({
            "schema_version":1,
            "name":"Mixed simulator project",
            "drivers":[
                {"id":"ua","type":"opcua","config":{
                    "security_policy":"None","message_security_mode":"None",
                    "endpoint":sim.endpoint(),"sampling_interval_ms":50,
                    "pki_dir":directory.path().join("pki")
                }},
                {"id":"mb","type":"modbus","config":{
                    "transport":"tcp","host":address.ip().to_string(),"port":address.port(),
                    "poll_rate_ms":50
                }}
            ]
        });
        let node = format!("ns={};s=Pressure", sim.namespace_index());
        let tags = json!([
            {"path":"ua/pressure","driver":"ua","address":node},
            {"path":"ua/explicit","driver":"ua","address":"ns=0;i=2259"},
            {"path":"ua/short","driver":"ua","address":"i=2259"},
            {"path":"ua/alias","driver":"ua","address":node},
            {"path":"ua/missing","driver":"ua","address":"malformed"},
            {"path":"mb/ready","driver":"mb","address":"1/coils/0"}
        ]);
        source
            .save_artifact("demo", ArtifactKind::ProjectMeta, metadata)
            .unwrap();
        source
            .save_artifact("demo", ArtifactKind::Tags, tags)
            .unwrap();
        let store = TagStore::new();
        let mut pressure = store.subscribe("ua/pressure");
        let mut alias = store.subscribe("ua/alias");
        let mut missing = store.subscribe("ua/missing");
        let mut explicit = store.subscribe("ua/explicit");
        let mut short = store.subscribe("ua/short");
        let handles = spawn_project(source.load("demo").unwrap(), store.clone()).unwrap();
        // First use creates a client keypair in the fresh PKI directory. Keep
        // that variable setup cost outside the subscription recovery deadline.
        let first = time::timeout(Duration::from_secs(60), pressure.recv())
            .await
            .expect("initial OPC UA fixture connection timed out")
            .unwrap();
        time::timeout(Duration::from_secs(12), async {
            assert_eq!(first.quality, Quality::Good, "{first:?}");
            assert_eq!(first.value, TagValue::Real(12.5));
            assert_eq!(missing.recv().await.unwrap().quality, Quality::Bad);
            assert_eq!(alias.recv().await.unwrap().value, first.value);
            for subscription in [&mut short, &mut explicit] {
                let sample = subscription.recv().await.unwrap();
                assert_eq!(sample.quality, Quality::Good, "{sample:?}");
                assert_eq!(sample.value, TagValue::Int(0));
            }
            sim.set_pressure(8.25).unwrap();
            loop {
                let next = pressure.recv().await.unwrap();
                assert_eq!(next.quality, Quality::Good);
                if next.value == TagValue::Real(8.25) {
                    break;
                }
            }
            let mut status = store.subscribe(status_path("ua"));
            sim.stop_and_wait().await.unwrap();
            while pressure.recv().await.unwrap().quality != Quality::Bad {}
            assert_eq!(
                status.recv().await.unwrap().value,
                TagValue::String("disconnected".into())
            );
            let ready = store.subscribe("mb/ready").recv().await.unwrap();
            assert_eq!(ready.quality, Quality::Good);
            assert_eq!(ready.value, TagValue::Bool(true));
            assert_eq!(
                status.recv().await.unwrap().value,
                TagValue::String("connecting".into())
            );
            let listener = tokio::net::TcpListener::bind(endpoint).await.unwrap();
            let restarted = sim_opcua::start_with_listener(listener).await.unwrap();
            restarted.set_pressure(6.75).unwrap();
            while status.recv().await.unwrap().value != TagValue::String("connected".into()) {}
            for subscription in [&mut pressure, &mut alias] {
                loop {
                    let sample = subscription.recv().await.unwrap();
                    if sample.quality == Quality::Good && sample.value == TagValue::Real(6.75) {
                        break;
                    }
                }
            }
            restarted.stop_and_wait().await.unwrap();
        })
        .await
        .unwrap();
        drop(handles);
        modbus.abort();
    }
}
