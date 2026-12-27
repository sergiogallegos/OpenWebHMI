//! Script host orchestration.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use openwebhmi_project_store::{ScriptConfig, types::ScheduledJob};
use openwebhmi_protocol::TagPath;
use openwebhmi_tag_engine::{TagSnapshot, TagStore};
use rand::RngExt;
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::task::JoinSet;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;
use tokio_stream::{StreamExt, StreamMap};
use tracing::{info, warn};

use crate::TagWriteSink;
use crate::schedule::{Change, Outcome, Schedule};
use crate::triggers::TriggerRegistration;
use crate::worker::WorkerProc;

const INITIAL_BACKOFF: Duration = Duration::from_millis(250);
const MAX_BACKOFF: Duration = Duration::from_secs(8);

/// Default per-handler timeout.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

/// Script host runtime options.
#[derive(Debug, Clone)]
pub struct ScriptHostOptions {
    /// Durable scheduled worker context for verified releases.
    pub schedule: Option<Schedule>,
    /// Optional script grants scoped to a verified release.
    #[cfg(feature = "project-db")]
    pub databases: Option<crate::database::Databases>,
    /// Default per-handler timeout.
    pub handler_timeout: Duration,
    /// Verified project interpreter reused by every worker restart.
    pub interpreter: Option<PathBuf>,
}

impl Default for ScriptHostOptions {
    fn default() -> Self {
        Self {
            schedule: None,
            handler_timeout: DEFAULT_TIMEOUT,
            interpreter: None,
            #[cfg(feature = "project-db")]
            databases: None,
        }
    }
}

/// Current script lifecycle status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptStatus {
    /// Worker is starting.
    Starting,
    /// Worker is ready.
    Ready,
    /// Worker is backing off before restart.
    Restarting,
    /// Worker has stopped because the host is shutting down.
    Stopped,
}

/// Script host event stream item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptEvent {
    /// Script status changed.
    Status {
        /// Project id.
        project_id: String,
        /// Script id.
        script_id: String,
        /// New status.
        status: ScriptStatus,
    },
    /// Script wrote `system.util.log`.
    Log {
        /// Project id.
        project_id: String,
        /// Script id.
        script_id: String,
        /// Log message.
        message: String,
    },
    /// Script produced an error.
    Error {
        /// Project id.
        project_id: String,
        /// Script id.
        script_id: String,
        /// Error message.
        message: String,
    },
}

/// Running host for project scripts.
#[derive(Clone)]
pub struct ScriptHost {
    inner: Arc<ScriptHostInner>,
}

struct ScriptHostInner {
    control: mpsc::Sender<ControlMessage>,
    events: broadcast::Sender<ScriptEvent>,
    task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

/// Cloneable handle to a running script host.
#[derive(Clone)]
pub struct ScriptHostHandle {
    control: mpsc::Sender<ControlMessage>,
    events: broadcast::Sender<ScriptEvent>,
}

/// Workers that completed module initialization without subscribing to live tags.
pub struct PreparedScripts {
    workers: Vec<(ScriptConfig, Option<WorkerProc>)>,
    options: ScriptHostOptions,
}

impl PreparedScripts {
    /// Attach the database grants from this same verified release.
    #[cfg(feature = "project-db")]
    pub fn with_databases(mut self, databases: Option<crate::database::Databases>) -> Self {
        self.options.databases = databases;
        self
    }

    /// Start trusted managed workers and require all ready handshakes before cutover.
    pub async fn prepare(scripts: &[ScriptConfig], interpreter: PathBuf) -> anyhow::Result<Self> {
        Self::prepare_managed(scripts, interpreter, None).await
    }

    /// Check all entry points with the selected scheduled worker limits.
    pub async fn prepare_managed(
        scripts: &[ScriptConfig],
        interpreter: PathBuf,
        schedule: Option<Schedule>,
    ) -> anyhow::Result<Self> {
        let mut workers = Vec::new();
        for script in scripts.iter().filter(|script| script.enabled) {
            anyhow::ensure!(
                workers.len() < 32,
                "live releases support at most 32 enabled scripts"
            );
            let paths = TriggerRegistration::tag_change_paths(script);
            anyhow::ensure!(
                script.scheduled_job().is_some()
                    || (!paths.is_empty() && paths.len() == script.triggers.len()),
                "expected a scheduled job or tag-change triggers for {}",
                script.id
            );
            anyhow::ensure!(
                script.scheduled_job().is_none() || schedule.is_some(),
                "missing schedule journal"
            );
            let worker = WorkerProc::spawn_in(
                &script.id,
                &script.path,
                Some(&interpreter),
                &paths,
                script
                    .scheduled_job()
                    .zip(schedule.as_ref())
                    .map(|(job, context)| (job.reads.as_slice(), context.limits)),
            )
            .await
            .map_err(|error| anyhow::anyhow!("worker {} failed readiness: {error}", script.id))?;
            workers.push((script.clone(), Some(worker)));
        }
        Ok(Self {
            workers,
            options: ScriptHostOptions {
                interpreter: Some(interpreter),
                schedule,
                ..Default::default()
            },
        })
    }
}

enum ControlMessage {
    Replace {
        scripts: PreparedScripts,
        response: oneshot::Sender<()>,
    },
    Kill {
        script_id: String,
        job_only: bool,
        response: oneshot::Sender<anyhow::Result<()>>,
    },
    Shutdown,
}

impl ScriptHost {
    /// Spawn a script host for the supplied project script configs.
    pub fn spawn(
        project_id: impl Into<String>,
        store: TagStore,
        write_sink: Arc<dyn TagWriteSink>,
        scripts: Vec<ScriptConfig>,
        options: ScriptHostOptions,
    ) -> ScriptHost {
        let project_id = project_id.into();
        let (control, control_rx) = mpsc::channel(16);
        let (events, _) = broadcast::channel(1024);
        let task_events = events.clone();
        let task_control = control.clone();
        let task = tokio::spawn(async move {
            run_host(
                project_id,
                store,
                write_sink,
                scripts,
                options,
                control_rx,
                task_events,
            )
            .await;
        });
        ScriptHost {
            inner: Arc::new(ScriptHostInner {
                control: task_control,
                events,
                task: Mutex::new(Some(task)),
            }),
        }
    }

    /// Return a cloneable handle for tests and embedding code.
    pub fn handle(&self) -> ScriptHostHandle {
        ScriptHostHandle {
            control: self.inner.control.clone(),
            events: self.inner.events.clone(),
        }
    }

    /// Subscribe to script events.
    pub fn subscribe_events(&self) -> broadcast::Receiver<ScriptEvent> {
        self.inner.events.subscribe()
    }

    /// Cancel and join the previous supervisors before starting the prepared set.
    pub async fn replace(&self, scripts: PreparedScripts) -> anyhow::Result<()> {
        let (response, ready) = oneshot::channel();
        self.inner
            .control
            .send(ControlMessage::Replace { scripts, response })
            .await
            .map_err(|_| anyhow::anyhow!("script host stopped"))?;
        ready.await?;
        Ok(())
    }

    /// Stop the host task.
    pub async fn shutdown(self) {
        let _ = self.inner.control.send(ControlMessage::Shutdown).await;
        let task = self.inner.task.lock().ok().and_then(|mut task| task.take());
        if let Some(task) = task {
            let _ = task.await;
        }
    }
}

impl ScriptHostHandle {
    /// Subscribe to script events.
    pub fn subscribe_events(&self) -> broadcast::Receiver<ScriptEvent> {
        self.events.subscribe()
    }

    /// Kill one script worker. The supervisor will restart it.
    pub async fn kill_worker(&self, script_id: impl Into<String>) -> anyhow::Result<()> {
        self.stop_worker(script_id.into(), false).await
    }

    /// Interrupt an active scheduled invocation without disabling future runs.
    pub async fn cancel_job(&self, script_id: String) -> anyhow::Result<()> {
        self.stop_worker(script_id, true).await
    }

    async fn stop_worker(&self, script_id: String, job_only: bool) -> anyhow::Result<()> {
        let (response, rx) = oneshot::channel();
        self.control
            .send(ControlMessage::Kill {
                script_id,
                job_only,
                response,
            })
            .await?;
        rx.await?
    }

    /// Ask the script host to stop all worker supervisors.
    pub async fn shutdown(&self) {
        let _ = self.control.send(ControlMessage::Shutdown).await;
    }
}

async fn run_host(
    project_id: String,
    store: TagStore,
    write_sink: Arc<dyn TagWriteSink>,
    scripts: Vec<ScriptConfig>,
    options: ScriptHostOptions,
    mut control: mpsc::Receiver<ControlMessage>,
    events: broadcast::Sender<ScriptEvent>,
) {
    let mut next = PreparedScripts {
        workers: scripts
            .into_iter()
            .filter(|script| script.enabled)
            .map(|script| (script, None))
            .collect(),
        options,
    };
    let mut activated: Option<oneshot::Sender<()>> = None;
    loop {
        if let Some(schedule) = &next.options.schedule {
            let jobs = next
                .workers
                .iter()
                .filter_map(|(script, _)| {
                    script
                        .scheduled_job()
                        .map(|job| (script.id.clone(), job.clone()))
                })
                .collect();
            if let Err(error) = schedule.apply(Change::Activate(jobs)).await {
                warn!(%error, "schedule journal activation failed");
                return;
            }
        }
        let mut supervisors = JoinSet::new();
        let mut worker_controls = HashMap::new();
        for (script, worker) in next.workers {
            let (tx, rx) = mpsc::channel(8);
            worker_controls.insert(script.id.clone(), (tx, script.scheduled_job().is_some()));
            supervisors.spawn(run_script_supervisor(
                store.clone(),
                write_sink.clone(),
                project_id.clone(),
                (script, worker),
                next.options.clone(),
                events.clone(),
                rx,
            ));
        }
        if let Some(response) = activated.take() {
            let _ = response.send(());
        }
        loop {
            let Some(message) = control.recv().await else {
                return;
            };
            match message {
                ControlMessage::Replace { scripts, response } => {
                    supervisors.shutdown().await;
                    if let Some(schedule) = &next.options.schedule
                        && let Err(error) = schedule.apply(Change::Stop).await
                    {
                        warn!(%error, "schedule journal interruption failed");
                        return;
                    }
                    next = scripts;
                    activated = Some(response);
                    break;
                }
                ControlMessage::Kill {
                    script_id,
                    job_only,
                    response,
                } => {
                    let result = match worker_controls.get(&script_id) {
                        Some((_, false)) if job_only => Err(anyhow::anyhow!("not a scheduled job")),
                        Some((tx, _)) => {
                            let (worker_response, rx) = oneshot::channel();
                            if tx
                                .send(WorkerControl::Kill {
                                    job_only,
                                    response: worker_response,
                                })
                                .await
                                .is_err()
                            {
                                Err(anyhow::anyhow!("script worker supervisor stopped"))
                            } else {
                                rx.await.unwrap_or_else(|_| {
                                    Err(anyhow::anyhow!("script worker response channel closed"))
                                })
                            }
                        }
                        None => Err(anyhow::anyhow!("unknown script id '{script_id}'")),
                    };
                    let _ = response.send(result);
                }
                ControlMessage::Shutdown => {
                    supervisors.shutdown().await;
                    if let Some(schedule) = &next.options.schedule
                        && let Err(error) = schedule.apply(Change::Stop).await
                    {
                        warn!(%error, "schedule journal interruption failed");
                        return;
                    }
                    return;
                }
            }
        }
    }
}

#[derive(Debug)]
enum WorkerControl {
    Kill {
        job_only: bool,
        response: oneshot::Sender<anyhow::Result<()>>,
    },
}

async fn run_script_supervisor(
    store: TagStore,
    write_sink: Arc<dyn TagWriteSink>,
    project_id: String,
    (script, mut prepared): (ScriptConfig, Option<WorkerProc>),
    options: ScriptHostOptions,
    events: broadcast::Sender<ScriptEvent>,
    mut control: mpsc::Receiver<WorkerControl>,
) {
    let tag_paths = TriggerRegistration::tag_change_paths(&script);
    let job = script.scheduled_job();
    if job.is_some() && options.schedule.is_none() {
        warn!(script_id = %script.id, "scheduled job requires a managed journal");
        return;
    }
    if tag_paths.is_empty() && job.is_none() {
        info!(script_id = %script.id, "script has no v1 on_tag_change triggers");
        return;
    }

    let timeout = script
        .handler_timeout_ms
        .map(Duration::from_millis)
        .unwrap_or(options.handler_timeout);
    let mut backoff = INITIAL_BACKOFF;
    loop {
        let _ = events.send(ScriptEvent::Status {
            project_id: project_id.clone(),
            script_id: script.id.clone(),
            status: ScriptStatus::Starting,
        });
        let spawned = match prepared.take() {
            Some(worker) => Ok(worker),
            None => {
                WorkerProc::spawn_in(
                    &script.id,
                    PathBuf::from(&script.path),
                    options.interpreter.as_deref(),
                    &[],
                    job.zip(options.schedule.as_ref())
                        .map(|(definition, context)| (definition.reads.as_slice(), context.limits)),
                )
                .await
            }
        };
        match spawned {
            Ok(mut worker) => {
                #[cfg(feature = "project-db")]
                {
                    worker.databases = options.databases.clone();
                }
                info!(
                    script_id = %script.id,
                    pid = ?worker.id(),
                    "script worker ready"
                );
                let _ = events.send(ScriptEvent::Status {
                    project_id: project_id.clone(),
                    script_id: script.id.clone(),
                    status: ScriptStatus::Ready,
                });
                backoff = INITIAL_BACKOFF;
                let runtime = ReadyWorkerRuntime {
                    store: &store,
                    write_sink: write_sink.clone(),
                    project_id: &project_id,
                    script_id: &script.id,
                    tag_paths: &tag_paths,
                    job,
                    schedule: options.schedule.as_ref(),
                    timeout,
                    events: &events,
                };
                match run_ready_worker(runtime, &mut worker, &mut control).await {
                    Err(err) => {
                        warn!(script_id = %script.id, error = %err, "script worker restarting");
                    }
                    _ => {
                        let _ = events.send(ScriptEvent::Status {
                            project_id: project_id.clone(),
                            script_id: script.id.clone(),
                            status: ScriptStatus::Stopped,
                        });
                        return;
                    }
                }
            }
            Err(err) => warn!(script_id = %script.id, error = %err, "script worker spawn failed"),
        }

        let _ = events.send(ScriptEvent::Status {
            project_id: project_id.clone(),
            script_id: script.id.clone(),
            status: ScriptStatus::Restarting,
        });
        tokio::time::sleep(jittered(backoff)).await;
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
}

struct ReadyWorkerRuntime<'a> {
    store: &'a TagStore,
    write_sink: Arc<dyn TagWriteSink>,
    project_id: &'a str,
    script_id: &'a str,
    tag_paths: &'a [TagPath],
    job: Option<&'a ScheduledJob>,
    schedule: Option<&'a Schedule>,
    timeout: Duration,
    events: &'a broadcast::Sender<ScriptEvent>,
}

/// Cancel-safe: control receives, worker exit waits, and StreamMap fan-in can
/// be dropped without consuming a control message or unseen tag update.
async fn run_ready_worker(
    runtime: ReadyWorkerRuntime<'_>,
    worker: &mut WorkerProc,
    control: &mut mpsc::Receiver<WorkerControl>,
) -> anyhow::Result<()> {
    // Keep RPC dispatch inside the supervisor so shutdown also fences writes.
    let reader = worker.reader_future(
        runtime.store.clone(),
        runtime.write_sink.clone(),
        runtime.project_id.to_string(),
        runtime.events.clone(),
    )?;
    if let Some(job) = runtime.job {
        return dispatch_job(&runtime, job, worker, control, reader).await;
    }
    tokio::select! {
        _ = reader => anyhow::bail!("worker output closed"),
        result = dispatch(runtime,worker,control) => result,
    }
}

async fn dispatch(
    runtime: ReadyWorkerRuntime<'_>,
    worker: &mut WorkerProc,
    control: &mut mpsc::Receiver<WorkerControl>,
) -> anyhow::Result<()> {
    let mut snapshots = runtime
        .tag_paths
        .iter()
        .map(|path| {
            (
                path.clone(),
                BroadcastStream::new(runtime.store.subscribe(path)),
            )
        })
        .collect::<StreamMap<TagPath, BroadcastStream<TagSnapshot>>>();

    loop {
        tokio::select! {
            biased;
            message = control.recv() => {
                match message {
                    Some(WorkerControl::Kill { response, .. }) => {
                        let result = worker.kill().await.map_err(Into::into);
                        let _ = response.send(result);
                        return Err(anyhow::anyhow!("worker killed by control request"));
                    }
                    None => {
                        let _ = worker.kill().await;
                        return Ok(());
                    }
                }
            }
            status = worker.wait() => {
                let status = status?;
                return Err(anyhow::anyhow!("worker exited with {status}"));
            }
            Some((path, item)) = snapshots.next(), if !snapshots.is_empty() => {
                match item {
                    Ok(snapshot) => {
                        if let Err(err) = worker.invoke_tag_change(snapshot, runtime.timeout).await {
                            warn!(script_id = %runtime.script_id, error = %err, "script handler failed");
                            let _ = runtime.events.send(ScriptEvent::Error {
                                project_id: runtime.project_id.to_string(),
                                script_id: runtime.script_id.to_string(),
                                message: err.to_string(),
                            });
                            let _ = worker.kill().await;
                            return Err(err);
                        }
                    }
                    Err(BroadcastStreamRecvError::Lagged(skipped)) => {
                        warn_fan_in_lag(runtime.script_id, &path, skipped);
                    }
                }
            }
        }
    }
}

async fn dispatch_job(
    runtime: &ReadyWorkerRuntime<'_>,
    job: &ScheduledJob,
    worker: &mut WorkerProc,
    control: &mut mpsc::Receiver<WorkerControl>,
    reader: impl Future<Output = ()>,
) -> anyhow::Result<()> {
    // Stop polling stdout during termination so EOF cannot discard the kill acknowledgement.
    tokio::pin!(reader);
    let script_id = runtime.script_id;
    let service = job.identity.as_str();
    let schedule = runtime
        .schedule
        .ok_or_else(|| anyhow::anyhow!("missing schedule journal"))?;
    loop {
        let admission = schedule.admit(script_id);
        tokio::pin!(admission);
        let _permit = loop {
            tokio::select! {
                biased;
                message = control.recv() => match message {
                    Some(WorkerControl::Kill { job_only: true, response }) => {
                        let _ = response.send(Err(anyhow::anyhow!("job is idle")));
                    }
                    other => return interrupt_job(worker,other).await,
                },
                _ = &mut reader => anyhow::bail!("job worker output closed"),
                status = worker.wait() => anyhow::bail!("job worker exited with {}", status?),
                permit = &mut admission => break permit?,
            }
        };
        schedule.apply(Change::Begin(script_id.into())).await?;
        info!(script_id, service, "scheduled job started");
        let result = tokio::select! {
            biased;
            message = control.recv() => {
                let killed = worker.kill().await;
                schedule.apply(Change::Finish(script_id.into(),Outcome::Cancelled)).await?;
                info!(script_id,service,"scheduled job cancelled");
                if let Some(WorkerControl::Kill { response, .. }) = message {
                    let _ = response.send(killed.map_err(Into::into));
                    anyhow::bail!("job worker interrupted");
                }
                return Ok(());
            }
            _ = &mut reader => Err(anyhow::anyhow!("job worker output closed")),
            result = worker.invoke_job(runtime.timeout) => result,
        };
        if let Err(error) = result {
            let _ = runtime.events.send(ScriptEvent::Error {
                project_id: runtime.project_id.into(),
                script_id: script_id.into(),
                message: error.to_string(),
            });
            let _ = worker.kill().await;
            let outcome = if error
                .downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::TimedOut)
            {
                Outcome::Timeout
            } else {
                Outcome::Failed
            };
            schedule
                .apply(Change::Finish(script_id.into(), outcome))
                .await?;
            return Err(error);
        }
        schedule
            .apply(Change::Finish(script_id.into(), Outcome::Complete))
            .await?;
        info!(script_id, service, "scheduled job completed");
    }
}

async fn interrupt_job(
    worker: &mut WorkerProc,
    message: Option<WorkerControl>,
) -> anyhow::Result<()> {
    let result = worker.kill().await;
    if let Some(WorkerControl::Kill { response, .. }) = message {
        let _ = response.send(result.map_err(Into::into));
        anyhow::bail!("job worker interrupted");
    }
    Ok(())
}

fn warn_fan_in_lag(script_id: &str, path: &TagPath, skipped: u64) {
    warn!(
        script_id = %script_id,
        %path,
        skipped,
        "script tag fan-in lagged"
    );
}

fn jittered(duration: Duration) -> Duration {
    let millis = duration.as_millis() as u64;
    if millis == 0 {
        return duration;
    }
    let min = millis.saturating_mul(75) / 100;
    let max = millis.saturating_mul(125) / 100;
    Duration::from_millis(rand::rng().random_range(min..=max))
}

#[cfg(test)]
mod tests {
    use std::io::{self, Write};
    use std::sync::{Arc, Mutex};

    use openwebhmi_protocol::TagPath;
    use openwebhmi_tag_engine::TagStore;
    use tracing_subscriber::fmt::MakeWriter;

    use crate::MemorySink;

    use super::{ScriptHost, ScriptHostOptions, warn_fan_in_lag};

    #[derive(Clone, Default)]
    struct CapturedLogs {
        bytes: Arc<Mutex<Vec<u8>>>,
    }

    struct CapturedWriter {
        bytes: Arc<Mutex<Vec<u8>>>,
    }

    impl<'a> MakeWriter<'a> for CapturedLogs {
        type Writer = CapturedWriter;

        fn make_writer(&'a self) -> Self::Writer {
            CapturedWriter {
                bytes: self.bytes.clone(),
            }
        }
    }

    impl Write for CapturedWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.bytes.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn fan_in_lag_is_logged_with_script_and_path() {
        let logs = CapturedLogs::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(logs.clone())
            .with_max_level(tracing::Level::WARN)
            .without_time()
            .finish();

        tracing::subscriber::with_default(subscriber, || {
            warn_fan_in_lag("script-a", &TagPath::new("tag.fast"), 17);
        });

        let output = String::from_utf8(logs.bytes.lock().unwrap().clone()).unwrap();
        assert!(output.contains("script tag fan-in lagged"));
        assert!(output.contains("script-a"));
        assert!(output.contains("tag.fast"));
        assert!(output.contains("17"));
    }

    #[tokio::test]
    async fn script_host_clone_shares_inner_state() {
        let store = TagStore::new();
        let host = ScriptHost::spawn(
            "phase1-demo",
            store.clone(),
            Arc::new(MemorySink::new(store)),
            Vec::new(),
            ScriptHostOptions::default(),
        );
        let clone = host.clone();

        assert!(Arc::ptr_eq(&host.inner, &clone.inner));
        clone.shutdown().await;
    }
}
