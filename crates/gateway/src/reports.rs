//! Read-only calculations for a pinned Linux Python release.

use std::{
    collections::VecDeque,
    path::PathBuf,
    process::Stdio,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, ensure};
use openwebhmi_auth::{Role, VerifiedSession};
use openwebhmi_project_store::Project;
use openwebhmi_protocol::{ReportCommand, ReportFormat, ReportJob, ReportSnapshot, ReportState};
#[cfg(feature = "project-db")]
use openwebhmi_scripting::database::Databases;
use openwebhmi_tag_engine::TagStore;
use serde::Deserialize;
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::{Mutex, Notify},
    time::{self, Instant, MissedTickBehavior},
};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

const LIMIT: usize = 65536;
const TTL: Duration = Duration::from_secs(900);

/// Configuration returned by the embedded release verifier.
#[derive(Deserialize)]
pub struct Config {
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

/// One FIFO worker shared by all connections to the running release.
pub struct Reports {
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
    pub fn new(
        mut config: Config,
        directory: PathBuf,
        interpreter: PathBuf,
        revision: String,
        project: &Project,
        store: TagStore,
        #[cfg(feature = "project-db")] databases: Option<Databases>,
    ) -> anyhow::Result<Arc<Self>> {
        ensure!(
            config
                .tags
                .iter()
                .all(|path| project.tags.iter().any(|tag| &tag.path == path)),
            "unknown report tag"
        );
        config.path = directory.join(&config.path);
        Ok(Arc::new(Self {
            #[cfg(feature = "project-db")]
            databases,
            config,
            interpreter,
            project: project.id.clone(),
            revision,
            store,
            entries: Mutex::default(),
            ready: Notify::new(),
        }))
    }

    fn enqueue(
        &self,
        entries: &mut VecDeque<Entry>,
        owner: Option<String>,
    ) -> Result<(), &'static str> {
        if entries
            .iter()
            .filter(|entry| entry.job.state == ReportState::Queued)
            .count()
            >= 4
        {
            return Err("Report queue full");
        }
        if entries.len() >= 21 {
            let index = entries
                .iter()
                .rposition(|entry| entry.finished.is_some())
                .ok_or("Report queue full")?;
            entries.remove(index);
        }
        let job = ReportJob {
            id: Uuid::new_v4().to_string(),
            scheduled: owner.is_none(),
            state: ReportState::Queued,
            error: None,
            log: String::new(),
            queued_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };
        info!(job=%job.id, user=?owner, scheduled=job.scheduled, "report queued");
        entries.push_front(Entry {
            job,
            owner,
            cancel: CancellationToken::new(),
            finished: None,
            files: None,
        });
        self.ready.notify_one();
        Ok(())
    }

    fn expire(entries: &mut VecDeque<Entry>) {
        entries.retain(|entry| entry.finished.is_none_or(|time| time.elapsed() < TTL));
    }

    pub(crate) async fn request(
        &self,
        session: &VerifiedSession,
        project: &str,
        command: ReportCommand,
    ) -> Result<ReportSnapshot, &'static str> {
        if project != self.project
            || !session
                .roles
                .iter()
                .any(|role| *role != Role::Viewer && self.config.roles.contains(role))
        {
            return Err("Report access denied");
        }
        let user = &session.user_id;
        let mut entries = self.entries.lock().await;
        Self::expire(&mut entries);
        let mut data = None;
        match command {
            ReportCommand::List {} => {}
            ReportCommand::Start {} => self.enqueue(&mut entries, Some(user.clone()))?,
            ReportCommand::Cancel { id } => {
                let entry = entries
                    .iter_mut()
                    .find(|entry| {
                        entry.job.id == id
                            && entry.visible(user)
                            && (!entry.job.scheduled
                                || session.roles.contains(&Role::Administrator))
                            && entry.finished.is_none()
                    })
                    .ok_or("Report unavailable")?;
                entry.cancel.cancel();
                if entry.job.state == ReportState::Queued {
                    entry.job.state = ReportState::Cancelled;
                    entry.finished = Some(Instant::now());
                }
            }
            ReportCommand::Download { id, format } => {
                let (csv, pdf) = entries
                    .iter()
                    .find(|entry| entry.job.id == id && entry.visible(user))
                    .and_then(|entry| entry.files.as_ref())
                    .ok_or("Report unavailable")?;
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
            "reports busy: finish or cancel before activation"
        );
        Ok(entries)
    }

    /// Dropping this future on shutdown also drops the kill-on-drop worker.
    pub async fn run(self: Arc<Self>) {
        tokio::select! {_=self.worker(||self.calculate())=>{},_=self.schedule()=>{}}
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
                if let Err(reason) = self.enqueue(&mut entries, None) {
                    warn!(reason, "scheduled report skipped");
                }
            }
        }
    }

    async fn worker<F: Future<Output = anyhow::Result<Output>>>(&self, calculate: impl Fn() -> F) {
        loop {
            let next = {
                let mut entries = self.entries.lock().await;
                entries
                    .iter_mut()
                    .rev()
                    .find(|entry| entry.job.state == ReportState::Queued)
                    .map(|entry| {
                        entry.job.state = ReportState::Running;
                        (entry.job.id.clone(), entry.cancel.clone())
                    })
            };
            let Some((id, cancel)) = next else {
                self.ready.notified().await;
                continue;
            };
            let result = tokio::select! {
                _=cancel.cancelled()=>None,
                result=time::timeout(Duration::from_secs(self.config.timeout_seconds),calculate())=>Some(result)
            };
            let mut entries = self.entries.lock().await;
            if let Some(entry) = entries.iter_mut().find(|entry| entry.job.id == id) {
                entry.finished = Some(Instant::now());
                entry.job.state = match result {
                    _ if cancel.is_cancelled() => ReportState::Cancelled,
                    Some(Ok(Ok(Output::Files { csv, pdf, log }))) => {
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
                            Some(Ok(Err(_))) => "Report worker failed".into(),
                            _ => "Report timed out".into(),
                        });
                        ReportState::Failed
                    }
                };
                info!(job=%id,state=?entry.job.state,"report finished");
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
        ensure!(output == b"ready\n", "report entry point missing");
        Ok(())
    }

    async fn calculate(&self) -> anyhow::Result<Output> {
        let mut samples = serde_json::Map::new();
        for path in &self.config.tags {
            let sample = self.store.get(path.as_str()).map(
                |sample| json!({"value":sample.value,"quality":sample.quality,"ts_ms":sample.ts,"path":path}),
            );
            samples.insert(path.clone(), json!(sample));
        }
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
        let input = serde_json::to_vec(&samples)?;
        ensure!(input.len() <= LIMIT, "report inputs too large");
        let mut child = self.command().stdin(Stdio::piped()).spawn()?;
        child
            .stdin
            .take()
            .context("stdin")?
            .write_all(&input)
            .await?;
        Ok(serde_json::from_slice(&Self::response(child).await?)?)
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
    use std::future::{pending, ready};
    use std::pin::pin;
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn crash_isolated_and_shutdown_closes_running_worker() {
        let (mut service, user) = fixture();
        let directory = tempfile::tempdir().unwrap();
        service.config.path = directory.path().join("flow.py");
        std::fs::write(&service.config.path, "import os\nos._exit(7)").unwrap();
        assert!(service.calculate().await.is_err());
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
                user_id: "one".into(),
                username: "alice".into(),
                roles: vec![Role::Operator],
            },
        )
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
        let mut worker = pin!(service.worker(|| ready(Ok(Output::Files {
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
            let mut worker = pin!(service.worker(pending));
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
        let mut worker = pin!(service.worker(|| ready(Err(anyhow::anyhow!("crash")))));
        assert!(poll!(&mut worker).is_pending());
        assert_eq!(
            service.entries.lock().await[0].job.state,
            ReportState::Failed
        );
    }
}
