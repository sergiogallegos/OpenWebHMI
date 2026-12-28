//! Independent queues for read-only reports and on-demand application jobs.

mod history;
use history::History;

use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, ensure};
use openwebhmi_auth::{Role, VerifiedSession};
use openwebhmi_project_store::Project;
use openwebhmi_protocol::{
    CalculationLimits, CalculationResources, JobDefinition, JobParameter, ReportCommand,
    ReportFormat, ReportJob, ReportSnapshot, ReportState,
};
#[cfg(feature = "project-db")]
use openwebhmi_scripting::database::Databases;
use openwebhmi_tag_engine::TagStore;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::{Mutex, Notify, Semaphore},
    time::{self, Instant, MissedTickBehavior},
};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

type Inputs = serde_json::Map<String, Value>;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

const LIMIT: usize = 65536;
const TTL: Duration = Duration::from_secs(900);

/// Configuration returned by the embedded release verifier.
#[derive(Deserialize)]
pub struct Config {
    #[serde(default)]
    application: bool,
    job_id: Option<String>,
    #[serde(default)]
    parameters: BTreeMap<String, JobParameter>,
    name: String,
    path: PathBuf,
    tags: Vec<String>,
    roles: Vec<Role>,
    timeout_seconds: u64,
    schedule: Option<Schedule>,
    #[cfg(feature = "project-db")]
    records: Option<Records>,
}

#[cfg(feature = "project-db")]
#[derive(Deserialize)]
struct Records {
    connection: String,
    table: String,
    limit: u32,
}

#[derive(Deserialize)]
struct Schedule {
    identity: String,
    every_seconds: u64,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Output {
    Result {
        result: String,
        log: String,
    },
    Files {
        csv: String,
        pdf: String,
        log: String,
    },
    Failure {
        error: String,
        log: String,
    },
}

struct Entry {
    inputs: Inputs,
    job: ReportJob,
    owner: Option<String>,
    cancel: CancellationToken,
    finished: Option<Instant>,
    files: Option<(String, String)>,
}

impl Entry {
    fn visible(&self, user: &str) -> bool {
        self.owner.as_deref().is_none_or(|owner| owner == user)
    }
}

/// One fair permit queue per active project release, shared by all calculations.
pub struct CalculationPool {
    limits: CalculationLimits,
    slots: Arc<Semaphore>,
    queued: Arc<AtomicUsize>,
    rejected: AtomicU64,
}

impl CalculationPool {
    /// Create a project pool from the verified release settings.
    pub fn new(limits: CalculationLimits) -> Arc<Self> {
        Arc::new(Self {
            limits,
            slots: Arc::new(Semaphore::new(limits.max_workers)),
            queued: Arc::new(AtomicUsize::new(0)),
            rejected: AtomicU64::new(0),
        })
    }

    /// Share capacity and counters with periodic Python invocations.
    pub fn schedule(
        &self,
        revision: String,
        journal: openwebhmi_scripting::schedule::SharedJournal,
    ) -> openwebhmi_scripting::schedule::Schedule {
        openwebhmi_scripting::schedule::Schedule {
            limits: self.limits,
            slots: self.slots.clone(),
            queued: self.queued.clone(),
            revision,
            journal,
        }
    }

    fn snapshot(&self, session: &VerifiedSession) -> Option<CalculationResources> {
        session
            .roles
            .contains(&Role::Administrator)
            .then(|| CalculationResources {
                limits: self.limits,
                active: self.limits.max_workers - self.slots.available_permits(),
                queued: self.queued.load(Ordering::Relaxed),
                rejected: self.rejected.load(Ordering::Relaxed),
            })
    }
}

/// One FIFO worker shared by all connections to the running release.
pub struct Reports {
    pool: Arc<CalculationPool>,
    history: Option<History>,
    #[cfg(feature = "project-db")]
    databases: Option<Databases>,
    config: Config,
    interpreter: PathBuf,
    project: String,
    revision: String,
    store: TagStore,
    entries: Mutex<VecDeque<Entry>>,
    ready: Notify,
}

impl Reports {
    /// Resolve the verifier's relative entry point and check live project inputs.
    pub async fn new(
        (mut config, pool): (Config, Arc<CalculationPool>),
        (directory, revision): (&Path, &str),
        interpreter: PathBuf,
        previous: &[Arc<Self>],
        project: &Project,
        store: TagStore,
        #[cfg(feature = "project-db")] databases: Option<Databases>,
    ) -> anyhow::Result<Arc<Self>> {
        ensure!(
            config
                .tags
                .iter()
                .all(|path| project.tags.iter().any(|tag| &tag.path == path)),
            "unknown calculation tag"
        );
        let history = if config.application {
            match previous
                .iter()
                .filter(|service| service.project == project.id)
                .find_map(|service| service.history.clone())
            {
                Some(history) => Some(history),
                None => {
                    let base = directory
                        .ancestors()
                        .nth(4)
                        .context("missing managed release store")?;
                    ensure!(
                        base.file_name() == directory.file_name()
                            && directory.ancestors().nth(3)
                                == Some(base.join("releases").as_path()),
                        "invalid managed job directory"
                    );
                    Some(History::open(base.to_owned()).await?)
                }
            }
        } else {
            None
        };
        config.path = directory.join(&config.path);
        Ok(Arc::new(Self {
            #[cfg(feature = "project-db")]
            databases,
            config,
            pool,
            interpreter,
            project: project.id.clone(),
            revision: revision.to_owned(),
            history,
            store,
            entries: Mutex::default(),
            ready: Notify::new(),
        }))
    }

    fn message(&self, report: &'static str, application: &'static str) -> &'static str {
        if self.config.application {
            application
        } else {
            report
        }
    }

    fn valid_inputs(&self, inputs: &Inputs) -> bool {
        inputs.len() == self.config.parameters.len()
            && self.config.parameters.iter().all(|(key, field)| {
                let Some(value) = inputs.get(key) else {
                    return false;
                };
                match field {
                    JobParameter::Boolean => value.is_boolean(),
                    JobParameter::Number { min, max } => value
                        .as_f64()
                        .is_some_and(|number| *min <= number && number <= *max),
                    JobParameter::Choice { options } => value
                        .as_str()
                        .is_some_and(|choice| options.iter().any(|item| item == choice)),
                    JobParameter::Text { max_length } => value.as_str().is_some_and(|text| {
                        !text.trim().is_empty()
                            && text.chars().count() <= *max_length
                            && !text.chars().any(char::is_control)
                    }),
                }
            })
    }

    async fn enqueue(
        &self,
        entries: &mut VecDeque<Entry>,
        owner: Option<String>,
        inputs: Inputs,
    ) -> Result<(), &'static str> {
        if entries
            .iter()
            .filter(|entry| entry.job.state == ReportState::Queued)
            .count()
            >= self.pool.limits.queue_depth
        {
            self.pool.rejected.fetch_add(1, Ordering::Relaxed);
            return Err(self.message("Report queue full", "Job queue full"));
        }
        if entries.len() >= 21 {
            let index = entries
                .iter()
                .rposition(|entry| entry.finished.is_some())
                .ok_or(self.message("Report queue full", "Job queue full"))?;
            entries.remove(index);
        }
        let job = ReportJob {
            origin: None,
            progress: self.config.application.then_some(0),
            result: None,
            id: Uuid::new_v4().to_string(),
            scheduled: owner.is_none(),
            state: ReportState::Queued,
            error: None,
            log: String::new(),
            queued_at: now(),
        };
        if let Some(history) = &self.history {
            history
                .start(
                    owner.clone().ok_or("Missing job owner")?,
                    self.job_id().to_owned(),
                    self.config.name.clone(),
                    self.revision.clone(),
                    job.clone(),
                )
                .await?;
        }
        info!(job=%job.id, user=?owner, scheduled=job.scheduled, application=self.config.application, definition=?self.config.job_id, "calculation queued");
        entries.push_front(Entry {
            inputs,
            job,
            owner,
            cancel: CancellationToken::new(),
            finished: None,
            files: None,
        });
        self.pool.queued.fetch_add(1, Ordering::Relaxed);
        self.ready.notify_one();
        Ok(())
    }

    fn expire(entries: &mut VecDeque<Entry>) {
        entries.retain(|entry| entry.finished.is_none_or(|time| time.elapsed() < TTL));
    }

    fn job_id(&self) -> &str {
        self.config.job_id.as_deref().unwrap_or("default")
    }

    fn authorized(&self, session: &VerifiedSession, project: &str) -> bool {
        project == self.project
            && session.roles.iter().any(|role| {
                !matches!(role, Role::Viewer | Role::DraftAuthor)
                    && self.config.roles.contains(role)
            })
    }

    pub(crate) async fn route(
        services: &[Arc<Self>],
        session: &VerifiedSession,
        project: &str,
        job_id: Option<&str>,
        command: ReportCommand,
    ) -> Result<ReportSnapshot, &'static str> {
        if !Self::application_command(&command) {
            if job_id.is_some() {
                return Err("Unexpected job ID");
            }
            let report = services
                .iter()
                .find(|service| !service.config.application)
                .ok_or("Requested calculation disabled")?;
            return report.request(session, project, command).await;
        }
        let visible: Vec<_> = services
            .iter()
            .filter(|service| service.config.application && service.authorized(session, project))
            .collect();
        let selected = match job_id {
            None if matches!(command, ReportCommand::JobList {}) => visible.first().copied(),
            _ => visible
                .iter()
                .copied()
                .find(|service| service.job_id() == job_id.unwrap_or("default")),
        }
        .ok_or("Job access denied")?;
        let mut snapshot = selected.request(session, project, command).await?;
        snapshot.job_id = Some(selected.job_id().to_owned());
        snapshot.catalog = visible
            .iter()
            .map(|service| JobDefinition {
                id: service.job_id().to_owned(),
                name: service.config.name.clone(),
                parameters: service.config.parameters.clone(),
            })
            .collect();
        Ok(snapshot)
    }

    fn application_command(command: &ReportCommand) -> bool {
        matches!(
            command,
            ReportCommand::JobList {}
                | ReportCommand::JobHistory { .. }
                | ReportCommand::JobStart { .. }
                | ReportCommand::JobCancel { .. }
        )
    }

    pub(crate) async fn request(
        &self,
        session: &VerifiedSession,
        project: &str,
        command: ReportCommand,
    ) -> Result<ReportSnapshot, &'static str> {
        if self.config.application != Self::application_command(&command)
            || !self.authorized(session, project)
        {
            return Err(self.message("Report access denied", "Job access denied"));
        }
        let user = &session.user_id;
        if let ReportCommand::JobHistory { query } = command {
            let history = self.history.as_ref().ok_or("Job history unavailable")?;
            return Ok(ReportSnapshot {
                resources: self.pool.snapshot(session),
                job_id: None,
                catalog: Vec::new(),
                name: self.config.name.clone(),
                revision: self.revision.clone(),
                jobs: history
                    .search(user.clone(), self.job_id().to_owned(), query)
                    .await?,
                data: None,
            });
        }
        let mut entries = self.entries.lock().await;
        Self::expire(&mut entries);
        let mut data = None;
        match command {
            ReportCommand::JobHistory { .. }
            | ReportCommand::JobList {}
            | ReportCommand::List {} => {}
            ReportCommand::JobStart {
                revision,
                parameters,
            } => {
                if revision != self.revision {
                    return Err("Release changed, refresh before starting");
                }
                if !self.valid_inputs(&parameters) {
                    return Err("Invalid job parameters");
                }
                self.enqueue(&mut entries, Some(user.clone()), parameters)
                    .await?;
            }
            ReportCommand::Start {} => {
                self.enqueue(&mut entries, Some(user.clone()), Inputs::new())
                    .await?
            }
            ReportCommand::JobCancel { id } | ReportCommand::Cancel { id } => {
                let entry = entries
                    .iter_mut()
                    .find(|entry| {
                        entry.job.id == id
                            && entry.visible(user)
                            && (!entry.job.scheduled
                                || session.roles.contains(&Role::Administrator))
                            && entry.finished.is_none()
                    })
                    .ok_or(self.message("Report unavailable", "Job unavailable"))?;
                if entry.job.state == ReportState::Queued {
                    if let Some(history) = &self.history {
                        let mut cancelled = entry.job.clone();
                        cancelled.state = ReportState::Cancelled;
                        history
                            .complete(cancelled, self.config.name.clone(), self.revision.clone())
                            .await?;
                    }
                    self.pool.queued.fetch_sub(1, Ordering::Relaxed);
                    entry.inputs.clear();
                    entry.job.state = ReportState::Cancelled;
                    entry.finished = Some(Instant::now());
                }
                entry.cancel.cancel();
            }
            ReportCommand::Download { id, format } => {
                let (csv, pdf) = entries
                    .iter()
                    .find(|entry| entry.job.id == id && entry.visible(user))
                    .and_then(|entry| entry.files.as_ref())
                    .ok_or(self.message("Report unavailable", "Job unavailable"))?;
                data = Some(
                    match format {
                        ReportFormat::Csv => csv,
                        ReportFormat::Pdf => pdf,
                    }
                    .clone(),
                );
            }
        }
        Ok(ReportSnapshot {
            resources: self.pool.snapshot(session),
            job_id: None,
            catalog: Vec::new(),
            name: self.config.name.clone(),
            revision: self.revision.clone(),
            jobs: entries
                .iter()
                .filter(|entry| entry.visible(user))
                .map(|entry| entry.job.clone())
                .collect(),
            data,
        })
    }

    /// Hold off scheduled starts until an idle release has been retired.
    pub async fn idle_guard(&self) -> anyhow::Result<impl Drop + '_> {
        let entries = self.entries.lock().await;
        ensure!(
            entries.iter().all(|entry| entry.finished.is_some()),
            "calculations busy: finish or cancel before activation"
        );
        Ok(entries)
    }

    /// Dropping this future on shutdown also drops the kill-on-drop worker.
    pub async fn run(self: Arc<Self>) {
        tokio::select! {_=self.worker(|id, inputs|self.calculate(id, inputs))=>{},_=self.schedule()=>{}}
    }

    async fn schedule(&self) {
        let period = Duration::from_secs(
            self.config
                .schedule
                .as_ref()
                .map_or(60, |schedule| schedule.every_seconds),
        );
        let mut cleanup = time::interval(Duration::from_secs(60));
        cleanup.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut ticks = time::interval_at(Instant::now() + period, period);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            let invoke = tokio::select! {
                _=ticks.tick()=>true,
                _=cleanup.tick()=>false,
            };
            let mut entries = self.entries.lock().await;
            Self::expire(&mut entries);
            if invoke && let Some(schedule) = &self.config.schedule {
                info!(service=%schedule.identity,"report schedule tick");
                if let Err(reason) = self.enqueue(&mut entries, None, Inputs::new()).await {
                    warn!(reason, "scheduled report skipped");
                }
            }
        }
    }

    async fn worker<F: Future<Output = anyhow::Result<Output>>>(
        &self,
        calculate: impl Fn(String, Inputs) -> F,
    ) {
        loop {
            let next = self
                .entries
                .lock()
                .await
                .iter()
                .rev()
                .find(|entry| entry.job.state == ReportState::Queued)
                .map(|entry| (entry.job.id.clone(), entry.cancel.clone()));
            let Some((id, cancel)) = next else {
                self.ready.notified().await;
                continue;
            };
            // Only the head of each definition competes for a FIFO permit. Waiting
            // must leave the entry cancellable and its execution deadline untouched.
            let _permit = tokio::select! {
                _ = cancel.cancelled() => continue,
                permit = self.pool.slots.acquire() => match permit {
                    Ok(permit) => permit,
                    Err(_) => return,
                },
            };
            let inputs = {
                let mut entries = self.entries.lock().await;
                let Some(entry) = entries
                    .iter_mut()
                    .find(|entry| entry.job.id == id && entry.job.state == ReportState::Queued)
                else {
                    continue;
                };
                self.pool.queued.fetch_sub(1, Ordering::Relaxed);
                entry.job.state = ReportState::Running;
                std::mem::take(&mut entry.inputs)
            };
            let result = tokio::select! {
                _=cancel.cancelled()=>None,
                result=time::timeout(Duration::from_secs(self.config.timeout_seconds),calculate(id.clone(), inputs))=>Some(result)
            };
            let mut entries = self.entries.lock().await;
            if let Some(entry) = entries.iter_mut().find(|entry| entry.job.id == id) {
                entry.finished = Some(Instant::now());
                entry.job.state = match result {
                    _ if cancel.is_cancelled() => ReportState::Cancelled,
                    Some(Ok(Ok(Output::Result { result, log })))
                        if self.config.application
                            && result.len() <= 2048
                            && !result.trim().is_empty() =>
                    {
                        entry.job.result = Some(result);
                        entry.job.progress = Some(100);
                        entry.job.log = log.chars().take(512).collect();
                        ReportState::Complete
                    }
                    Some(Ok(Ok(Output::Files { csv, pdf, log }))) if !self.config.application => {
                        entry.job.log = log.chars().take(512).collect();
                        entry.files = Some((csv, pdf));
                        ReportState::Complete
                    }
                    failure => {
                        entry.job.error = Some(match failure {
                            Some(Ok(Ok(Output::Failure { error, log }))) => {
                                entry.job.log = log.chars().take(512).collect();
                                error.chars().take(300).collect()
                            }
                            Some(Ok(Err(_))) => self
                                .message("Report worker failed", "Job worker failed")
                                .into(),
                            Some(Err(_)) => {
                                self.message("Report timed out", "Job timed out").into()
                            }
                            _ => "Invalid worker result".into(),
                        });
                        ReportState::Failed
                    }
                };
                if let Some(history) = &self.history
                    && let Err(reason) = history
                        .complete(
                            entry.job.clone(),
                            self.config.name.clone(),
                            self.revision.clone(),
                        )
                        .await
                {
                    entry.job.error = Some(format!(
                        "{reason}. Run may have finished. Check before retrying."
                    ));
                    entry.job.state = ReportState::Failed;
                    entry.job.result = None;
                    entry.job.progress = None;
                }
                info!(job=%id,state=?entry.job.state,"calculation finished");
            }
        }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.interpreter);
        command
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .args([
                "-I",
                "-B",
                "-c",
                include_str!("../../scripting/python/_report.py"),
            ])
            .arg(&self.config.path)
            .arg(&self.config.name)
            .arg(self.pool.limits.memory_mib.to_string())
            .arg(self.pool.limits.cpu_seconds.to_string())
            .args(self.config.application.then_some("--application"))
            .args((!self.config.parameters.is_empty()).then_some("--parameters"))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        command
    }

    /// Load the trusted module and check its signature without invoking a calculation.
    pub async fn check_entry(&self) -> anyhow::Result<()> {
        let child = self.command().arg("--check").stdin(Stdio::null()).spawn()?;
        let output = time::timeout(Duration::from_secs(5), Self::response(child))
            .await
            .context("report readiness timeout")??;
        ensure!(output == b"ready\n", "calculation entry point missing");
        Ok(())
    }

    fn live_samples(&self) -> Inputs {
        let mut samples = serde_json::Map::new();
        for path in &self.config.tags {
            let sample = self.store.get(path.as_str()).map(|sample| {
                let mut reading = json!({"value":sample.value,"quality":sample.quality,"ts_ms":sample.ts,"path":path});
                if let Some(time) = sample.driver_ts_ms {
                    reading["driver_ts_ms"] = time.into();
                }
                reading
            });
            samples.insert(path.clone(), sample.unwrap_or(Value::Null));
        }
        samples
    }

    async fn calculate(&self, id: String, inputs: Inputs) -> anyhow::Result<Output> {
        let samples = self.live_samples();
        #[cfg(feature = "project-db")]
        let mut samples = samples;
        #[cfg(feature = "project-db")]
        if let Some(records) = &self.config.records {
            let databases = self
                .databases
                .as_ref()
                .context("missing project database")?;
            let rows = databases
                .report_rows(&records.connection, &records.table, records.limit)
                .await?;
            samples.insert("$records".into(), rows);
        }
        let input = if self.config.parameters.is_empty() {
            serde_json::to_vec(&samples)?
        } else {
            serde_json::to_vec(&(samples, inputs))?
        };
        ensure!(input.len() <= LIMIT, "report inputs too large");
        let mut child = self.command().stdin(Stdio::piped()).spawn()?;
        child
            .stdin
            .take()
            .context("stdin")?
            .write_all(&input)
            .await?;
        if !self.config.application {
            return Ok(serde_json::from_slice(&Self::response(child).await?)?);
        }
        let stdout = child.stdout.take().context("stdout")?;
        let mut reader = BufReader::new(stdout.take((LIMIT + 1) as u64));
        let mut bytes = 0;
        let mut output = None;
        loop {
            let mut line = Vec::new();
            let count = reader.read_until(b'\n', &mut line).await?;
            if count == 0 {
                break;
            }
            bytes += count;
            ensure!(bytes <= LIMIT && output.is_none(), "invalid job response");
            let frame: serde_json::Value = serde_json::from_slice(&line)?;
            if let Some(percent) = frame.get("progress") {
                let value = percent.as_u64().context("invalid progress")?;
                let mut entries = self.entries.lock().await;
                let entry = entries
                    .iter_mut()
                    .find(|entry| entry.job.id == id)
                    .context("missing run")?;
                ensure!(
                    value < 100 && value > u64::from(entry.job.progress.unwrap_or(0)),
                    "invalid progress"
                );
                entry.job.progress = Some(value as u8);
            } else {
                output = Some(serde_json::from_value(frame)?);
            }
        }
        ensure!(child.wait().await?.success(), "job worker failed");
        output.context("missing job result")
    }

    async fn response(mut child: tokio::process::Child) -> anyhow::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        child
            .stdout
            .take()
            .context("stdout")?
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .await?;
        ensure!(
            bytes.len() <= LIMIT && child.wait().await?.success(),
            "report worker failed"
        );
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::poll;
    use openwebhmi_protocol::{Quality, TagValue};
    use std::future::{pending, ready};
    use std::pin::pin;

    #[test]
    fn report_preserves_driver_timestamp_on_stale_feedback() {
        let (service, _) = fixture();
        assert_eq!(service.live_samples()["flow"], Value::Null);
        service
            .store
            .publish_driver("flow", TagValue::Int(0), Quality::Good, 42);
        service.store.invalidate("flow", Quality::Stale, "overdue");
        let samples = service.live_samples();
        assert_eq!(samples["flow"]["driver_ts_ms"], 42);
        assert_eq!(samples["flow"]["quality"], "stale");
        assert_eq!(samples["flow"]["value"]["value"], 0);
        service
            .store
            .publish("flow", TagValue::Int(0), Quality::Good);
        assert!(service.live_samples()["flow"].get("driver_ts_ms").is_none());
    }
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn crash_isolated_and_shutdown_closes_running_worker() {
        let (mut service, user) = fixture();
        let directory = tempfile::tempdir().unwrap();
        service.config.path = directory.path().join("flow.py");
        std::fs::write(&service.config.path, "import os\nos._exit(7)").unwrap();
        assert!(
            service
                .calculate("test".into(), Inputs::new())
                .await
                .is_err()
        );
        let socket = directory.path().join("worker.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        std::fs::write(
            &service.config.path,
            r#"
from pathlib import Path
import socket
def report(samples):
    with socket.socket(socket.AF_UNIX) as stream:
        stream.connect(str(Path(__file__).with_name("worker.sock")))
        stream.recv(1)
"#,
        )
        .unwrap();
        service
            .request(&user, "station", ReportCommand::Start {})
            .await
            .unwrap();
        let task = tokio::spawn(Arc::new(service).run());
        let (mut stream, _) = listener.accept().await.unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert_eq!(stream.read(&mut [0]).await.unwrap(), 0);
    }

    fn fixture() -> (Reports, VerifiedSession) {
        let config = Config {
            application: false,
            parameters: BTreeMap::new(),
            job_id: None,
            #[cfg(feature = "project-db")]
            records: None,
            name: "Flow".into(),
            path: "flow.py".into(),
            tags: vec!["flow".into()],
            roles: vec![Role::Operator, Role::Administrator],
            timeout_seconds: 2,
            schedule: Some(Schedule {
                identity: "timer".into(),
                every_seconds: 10,
            }),
        };
        (
            Reports {
                pool: CalculationPool::new(CalculationLimits {
                    max_workers: 1,
                    queue_depth: 4,
                    memory_mib: 256,
                    cpu_seconds: 10,
                }),
                history: None,
                #[cfg(feature = "project-db")]
                databases: None,
                config,
                interpreter: "python3".into(),
                project: "station".into(),
                revision: "one".into(),
                store: TagStore::new(),
                entries: Mutex::default(),
                ready: Notify::new(),
            },
            VerifiedSession {
                session_revision: 0,
                user_id: "one".into(),
                username: "alice".into(),
                roles: vec![Role::Operator],
            },
        )
    }

    #[tokio::test]
    async fn history_bounds_search_and_rejects_another_project() {
        let directory = tempfile::tempdir().unwrap();
        let base = directory.path().join("station");
        std::fs::create_dir(&base).unwrap();
        let (mut service, user) = fixture();
        service.config.application = true;
        service.config.schedule = None;
        service.history = Some(History::open(base.clone()).await.unwrap());
        assert!(History::open(base.clone()).await.is_err());
        let start = ReportCommand::JobStart {
            parameters: Inputs::new(),
            revision: "one".into(),
        };
        let mut ids = Vec::new();
        for _ in 0..501 {
            let snapshot = service
                .request(&user, "station", start.clone())
                .await
                .unwrap();
            let id = snapshot.jobs[0].id.clone();
            service
                .request(
                    &user,
                    "station",
                    ReportCommand::JobCancel { id: id.clone() },
                )
                .await
                .unwrap();
            ids.push(id);
        }
        let search = |query| ReportCommand::JobHistory { query };
        let latest = service
            .request(&user, "station", search(String::new()))
            .await
            .unwrap();
        assert_eq!(latest.jobs.len(), 50);
        assert_eq!(latest.jobs[0].id, ids[500]);
        assert!(
            service
                .request(&user, "station", search(ids[0].clone()))
                .await
                .unwrap()
                .jobs
                .is_empty()
        );
        assert_eq!(
            service
                .request(&user, "station", search(ids[1].clone()))
                .await
                .unwrap()
                .jobs
                .len(),
            1
        );
        assert!(
            service
                .request(&user, "station", search("é".repeat(65)))
                .await
                .is_err()
        );
        drop(service);
        let moved = directory.path().join("another");
        std::fs::rename(base, &moved).unwrap();
        assert!(History::open(moved).await.is_err());
    }

    #[tokio::test]
    async fn restart_distinguishes_queued_cancellation_from_interrupted_work() {
        let directory = tempfile::tempdir().unwrap();
        let (mut service, mut user) = fixture();
        user.roles = vec![Role::Administrator];
        service.config.application = true;
        service.config.schedule = None;
        service.history = Some(History::open(directory.path().into()).await.unwrap());
        let start = ReportCommand::JobStart {
            parameters: Inputs::new(),
            revision: service.revision.clone(),
        };
        let first = service
            .request(&user, "station", start.clone())
            .await
            .unwrap();
        let running = first.jobs[0].id.clone();
        let cancelled;
        {
            let mut worker = pin!(service.worker(|_, _| pending()));
            assert!(poll!(&mut worker).is_pending());
            let second = service.request(&user, "station", start).await.unwrap();
            let resources = second.resources.unwrap();
            assert_eq!((resources.active, resources.queued), (1, 1));
            cancelled = second.jobs[0].id.clone();
            let cancel = ReportCommand::JobCancel {
                id: cancelled.clone(),
            };
            let snapshot = service.request(&user, "station", cancel).await.unwrap();
            assert_eq!(snapshot.resources.unwrap().queued, 0);
        }
        assert_eq!(service.pool.slots.available_permits(), 1);
        drop(service);

        let (mut reopened, _) = fixture();
        reopened.config.application = true;
        reopened.config.schedule = None;
        reopened.history = Some(History::open(directory.path().into()).await.unwrap());
        let search = ReportCommand::JobHistory {
            query: String::new(),
        };
        let history = reopened.request(&user, "station", search).await.unwrap();
        assert_eq!(history.jobs.len(), 2);
        let interrupted = history.jobs.iter().find(|job| job.id == running).unwrap();
        assert_eq!(interrupted.state, ReportState::Failed);
        assert!(
            interrupted
                .error
                .as_deref()
                .unwrap()
                .contains("Interrupted")
        );
        let stopped = history.jobs.iter().find(|job| job.id == cancelled).unwrap();
        assert_eq!(stopped.state, ReportState::Cancelled);
    }

    #[tokio::test(start_paused = true)]
    async fn job_inputs_are_checked_before_queueing_and_cleared_on_cancel() {
        let (mut service, user) = fixture();
        service.config.application = true;
        service.config.schedule = None;
        service.config.parameters = serde_json::from_value(json!({
            "minutes":{"type":"number","min":1,"max":60},
            "label":{"type":"text","max_length":2},
            "unit":{"type":"choice","options":["L","m3"]},
            "show":{"type":"boolean"}
        }))
        .unwrap();
        let start = |parameters: Value| ReportCommand::JobStart {
            revision: "one".into(),
            parameters: parameters.as_object().unwrap().clone(),
        };
        let valid = json!({"minutes":60,"label":"é🌊","unit":"L","show":false});
        for (key, value) in [
            ("label", json!("abc")),
            ("label", json!("a\n")),
            ("label", json!(" ")),
            ("minutes", json!(true)),
            ("minutes", json!(0.99)),
            ("unit", json!("kg")),
            ("show", json!("false")),
            ("extra", json!(1)),
        ] {
            let mut invalid = valid.clone();
            invalid[key] = value;
            assert_eq!(
                service.request(&user, "station", start(invalid)).await,
                Err("Invalid job parameters")
            );
        }
        assert!(service.entries.lock().await.is_empty());
        let accepted = service
            .request(&user, "station", start(valid.clone()))
            .await
            .unwrap();
        assert_eq!(
            &service.entries.lock().await[0].inputs,
            valid.as_object().unwrap()
        );
        service
            .request(
                &user,
                "station",
                ReportCommand::JobCancel {
                    id: accepted.jobs[0].id.clone(),
                },
            )
            .await
            .unwrap();
        assert!(service.entries.lock().await[0].inputs.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn application_runs_require_release_role_and_ownership() {
        let (mut service, mut user) = fixture();
        service.config.application = true;
        service.config.schedule = None;
        let start = ReportCommand::JobStart {
            parameters: Inputs::new(),
            revision: "one".into(),
        };
        for invalid in [
            ReportCommand::Start {},
            ReportCommand::JobStart {
                parameters: Inputs::new(),
                revision: "old".into(),
            },
        ] {
            assert!(service.request(&user, "station", invalid).await.is_err());
        }
        let snapshot = service
            .request(&user, "station", start.clone())
            .await
            .unwrap();
        let cancel = ReportCommand::JobCancel {
            id: snapshot.jobs[0].id.clone(),
        };
        user.user_id = "other".into();
        user.roles = vec![Role::Administrator];
        assert!(
            service
                .request(&user, "station", cancel.clone())
                .await
                .is_err()
        );
        assert!(
            service
                .request(&user, "station", ReportCommand::JobList {})
                .await
                .unwrap()
                .jobs
                .is_empty()
        );
        user.user_id = "one".into();
        user.roles = vec![Role::Viewer];
        for denied in [start.clone(), ReportCommand::JobList {}, cancel.clone()] {
            assert!(service.request(&user, "station", denied).await.is_err());
        }
        user.roles = vec![Role::Operator];
        let cancelled = service.request(&user, "station", cancel).await.unwrap();
        assert_eq!(cancelled.jobs[0].state, ReportState::Cancelled);
        for _ in 0..4 {
            service
                .request(&user, "station", start.clone())
                .await
                .unwrap();
        }
        assert_eq!(
            service.request(&user, "station", start).await.unwrap_err(),
            "Job queue full"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn ownership_capacity_cancel_and_expiry() {
        let (service, mut user) = fixture();
        let start = ReportCommand::Start {};
        assert!(
            service
                .request(&user, "other", start.clone())
                .await
                .is_err()
        );
        for _ in 0..4 {
            service
                .request(&user, "station", start.clone())
                .await
                .unwrap();
        }
        assert_eq!(
            service
                .request(&user, "station", start.clone())
                .await
                .unwrap_err(),
            "Report queue full"
        );
        assert!(service.idle_guard().await.is_err());
        let id = service.entries.lock().await[0].job.id.clone();
        let cancel = ReportCommand::Cancel { id: id.clone() };
        user.user_id = "other".into();
        assert!(
            service
                .request(&user, "station", cancel.clone())
                .await
                .is_err()
        );
        user.user_id = "one".into();
        let result = service.request(&user, "station", cancel).await.unwrap();
        assert_eq!(result.jobs[0].state, ReportState::Cancelled);
        let mut worker = pin!(service.worker(|_, _| ready(Ok(Output::Files {
            csv: "flow".into(),
            pdf: "pdf".into(),
            log: String::new()
        }))));
        assert!(poll!(&mut worker).is_pending());
        assert!(service.idle_guard().await.is_ok());
        let id = service.entries.lock().await[1].job.id.clone();
        let download = ReportCommand::Download {
            id,
            format: ReportFormat::Csv,
        };
        assert_eq!(
            service
                .request(&user, "station", download.clone())
                .await
                .unwrap()
                .data
                .as_deref(),
            Some("flow")
        );
        user.roles = vec![Role::Viewer];
        assert!(
            service
                .request(&user, "station", download.clone())
                .await
                .is_err()
        );
        user.roles = vec![Role::Operator];
        time::advance(TTL).await;
        assert!(service.request(&user, "station", download).await.is_err());
        assert!(service.entries.lock().await.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn waiting_definitions_take_turns_without_spending_execution_time() {
        let (first, mut user) = fixture();
        let (mut second, _) = fixture();
        second.pool = first.pool.clone();
        user.roles = vec![Role::Administrator];
        let submit = ReportCommand::Start {};
        first
            .request(&user, "station", submit.clone())
            .await
            .unwrap();
        first
            .request(&user, "station", submit.clone())
            .await
            .unwrap();
        let mut first_worker = pin!(first.worker(|_, _| pending()));
        assert!(poll!(&mut first_worker).is_pending());

        let waiting = second
            .request(&user, "station", submit.clone())
            .await
            .unwrap();
        let mut second_worker = pin!(second.worker(|_, _| pending()));
        assert!(poll!(&mut second_worker).is_pending());
        let cancel = ReportCommand::Cancel {
            id: waiting.jobs[0].id.clone(),
        };
        second.request(&user, "station", cancel).await.unwrap();
        let pending_run = second.request(&user, "station", submit).await.unwrap();
        assert!(poll!(&mut second_worker).is_pending());
        assert_eq!(pending_run.resources.unwrap().queued, 2);

        time::advance(Duration::from_secs(3)).await;
        assert!(poll!(&mut second_worker).is_pending());
        assert_eq!(
            second.entries.lock().await[0].job.state,
            ReportState::Queued
        );
        assert!(poll!(&mut first_worker).is_pending());
        assert!(poll!(&mut second_worker).is_pending());
        assert_eq!(
            first.entries.lock().await[1].job.error.as_deref(),
            Some("Report timed out")
        );
        assert_eq!(first.entries.lock().await[0].job.state, ReportState::Queued);
        assert_eq!(
            second.entries.lock().await[0].job.state,
            ReportState::Running
        );
        let cancel = ReportCommand::Cancel {
            id: pending_run.jobs[0].id.clone(),
        };
        second.request(&user, "station", cancel).await.unwrap();
        assert!(poll!(&mut second_worker).is_pending());
        assert!(poll!(&mut first_worker).is_pending());
        assert_eq!(
            first.entries.lock().await[0].job.state,
            ReportState::Running
        );
        assert_eq!(first.pool.snapshot(&user).unwrap().queued, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn scheduled_runs_timeout_cancel_and_recover_from_failure() {
        let (service, mut user) = fixture();
        let mut schedule = pin!(service.schedule());
        assert!(poll!(&mut schedule).is_pending());
        assert!(service.entries.lock().await.is_empty());
        time::advance(Duration::from_secs(10)).await;
        assert!(poll!(&mut schedule).is_pending());
        let job = service.entries.lock().await[0].job.clone();
        assert!(job.scheduled);
        let cancel = ReportCommand::Cancel { id: job.id };
        assert!(
            service
                .request(&user, "station", cancel.clone())
                .await
                .is_err()
        );
        {
            let mut worker = pin!(service.worker(|_, _| pending()));
            assert!(poll!(&mut worker).is_pending());
            user.roles = vec![Role::Administrator];
            service.request(&user, "station", cancel).await.unwrap();
            service
                .request(&user, "station", ReportCommand::Start {})
                .await
                .unwrap();
            assert!(poll!(&mut worker).is_pending());
            assert_eq!(
                service.entries.lock().await[1].job.state,
                ReportState::Cancelled
            );
            time::advance(Duration::from_secs(3)).await;
            assert!(poll!(&mut worker).is_pending());
            assert_eq!(
                service.entries.lock().await[0].job.error.as_deref(),
                Some("Report timed out")
            );
        }
        service
            .request(&user, "station", ReportCommand::Start {})
            .await
            .unwrap();
        let mut worker = pin!(service.worker(|_, _| ready(Err(anyhow::anyhow!("crash")))));
        assert!(poll!(&mut worker).is_pending());
        assert_eq!(
            service.entries.lock().await[0].job.state,
            ReportState::Failed
        );
    }
}
