//! Linux owner-only activation of previously prepared Python releases.

use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, ensure};
use openwebhmi_gateway::{
    reports::{CalculationPool, Reports},
    script_writes::GatewayTagWriteSink,
    server::{self, LiveProject},
};
use openwebhmi_project_store::ProjectStore;
use openwebhmi_scripting::{ScriptHost, ScriptHostOptions, host::PreparedScripts};
use openwebhmi_tag_engine::TagStore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream},
    sync::RwLock,
    task::JoinSet,
    time::timeout,
};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

use super::verify_python_release;
use openwebhmi_scripting::schedule::SharedJournal;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    anchor: String,
    active: String,
    previous: Option<String>,
    generation: u64,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Status {},
    #[serde(rename = "cancel-job")]
    CancelJob {
        active: String,
        generation: u64,
        job: String,
    },
    Publish {
        active: String,
        generation: u64,
        reviewed: String,
    },
    Rollback {
        active: String,
        generation: u64,
        reviewed: String,
    },
}

struct Candidate {
    view: LiveProject,
    scripts: PreparedScripts,
    environment: String,
    runtime: String,
    directory: PathBuf,
}

async fn candidate(
    base: &Path,
    revision: &str,
    runtime: Option<&str>,
    previous: &[Arc<Reports>],
    journal: &mut Option<SharedJournal>,
    store: &TagStore,
) -> anyhow::Result<Candidate> {
    ensure!(
        revision.len() == 64 && revision.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "invalid revision"
    );
    let path = base.join("releases").join(revision);
    ensure!(
        path.canonicalize()? == path,
        "expected a concrete local release"
    );
    let release = verify_python_release(&path).await?;
    ensure!(
        release.revision == revision
            && release.project
                == path
                    .join("projects")
                    .join(base.file_name().context("missing project id")?),
        "release mismatch"
    );
    ensure!(
        runtime.is_none_or(|expected| expected == release.runtime),
        "incompatible project data: only scripts, Python lock, report and job settings can change live"
    );
    let directory = release.project;
    let root = path.join("projects");
    let project_id = base
        .file_name()
        .and_then(|id| id.to_str())
        .context("project id")?
        .to_owned();
    let (source, project) = tokio::task::spawn_blocking(move || {
        let source = ProjectStore::open(root)?.pin_release();
        let project = source.load(&project_id)?;
        ensure!(
            project.version == 0,
            "prepared release has mutable revisions"
        );
        ensure!(
            openwebhmi_gateway::project::monitor_inputs(&project)?.is_none(),
            "monitor-only projects cannot run live scripts"
        );
        Ok::<_, anyhow::Error>((source, project))
    })
    .await??;
    #[cfg(feature = "project-db")]
    let databases = match release.database {
        Some(config) => {
            Some(openwebhmi_scripting::database::Databases::open(&directory, config).await?)
        }
        None => None,
    };
    let mut reports = Vec::new();
    let mut shared = previous.to_vec();
    let pool = CalculationPool::new(release.calculation_limits);
    for config in release
        .report
        .into_iter()
        .chain(release.application_job)
        .chain(release.application_jobs.into_values())
    {
        let service = Reports::new(
            (config, pool.clone()),
            (&directory, &release.revision),
            release.interpreter.clone(),
            &shared,
            &project,
            store.clone(),
            #[cfg(feature = "project-db")]
            databases.clone(),
        )
        .await?;
        service
            .check_entry()
            .await
            .context("calculation entry point failed readiness")?;
        shared.push(service.clone());
        reports.push(service);
    }
    if journal.is_none() {
        *journal = super::scheduled::open(base.to_owned(), release.scheduled_count > 0).await?;
    }
    let schedule = journal
        .clone()
        .map(|journal| pool.schedule(revision.to_string(), journal));
    let scripts = timeout(
        Duration::from_secs(15),
        PreparedScripts::prepare_managed(&project.scripts, release.interpreter, schedule),
    )
    .await
    .context("worker readiness timeout")??;
    #[cfg(feature = "project-db")]
    let scripts = scripts.with_databases(databases);
    Ok(Candidate {
        view: LiveProject {
            store: source,
            reports,
        },
        scripts,
        directory,
        environment: release.environment,
        runtime: release.runtime,
    })
}

struct Controller {
    journal: Option<SharedJournal>,
    base: PathBuf,
    selection: Selection,
    directory: File,
    listener: UnixListener,
    owner: u32,
    runtime: String,
    environment: String,
    store: TagStore,
}

pub(super) struct Startup {
    controller: Controller,
    initial: Candidate,
}

impl Startup {
    pub(super) async fn open(anchor: &Path, store: TagStore) -> anyhow::Result<Self> {
        ensure!(
            !anchor.is_symlink(),
            "expected a concrete bootstrap release"
        );
        let anchor = anchor.canonicalize()?;
        let releases = anchor.parent().context("missing releases")?;
        ensure!(
            releases.file_name().is_some_and(|name| name == "releases"),
            "expected releases directory"
        );
        let base = releases
            .parent()
            .context("missing project store")?
            .to_owned();
        let directory = File::open(&base)?;
        directory
            .try_lock()
            .context("live project already in use")?;
        let metadata = directory.metadata()?;
        ensure!(
            metadata.mode() & 0o077 == 0,
            "live store must be private (0700)"
        );
        let owner = metadata.uid();
        ensure!(
            UnixStream::pair()?.0.peer_cred()?.uid() == owner,
            "run the gateway as the release store owner"
        );
        let name = anchor
            .file_name()
            .and_then(|name| name.to_str())
            .context("invalid anchor")?;
        let state = base.join("live.json");
        let selection: Selection = if state.try_exists()? {
            let saved: Selection = serde_json::from_slice(&fs::read(state)?)?;
            ensure!(
                saved.anchor == name,
                "use the original live bootstrap revision"
            );
            saved
        } else {
            Selection {
                anchor: name.into(),
                active: name.into(),
                previous: None,
                generation: 0,
            }
        };
        let mut journal = None;
        let initial = candidate(&base, &selection.active, None, &[], &mut journal, &store).await?;
        let socket = base.join("live.sock");
        if let Ok(metadata) = socket.symlink_metadata() {
            ensure!(
                metadata.file_type().is_socket(),
                "live.sock occupied by a non-socket"
            );
            ensure!(
                matches!(UnixStream::connect(&socket).await,Err(error) if error.kind()==std::io::ErrorKind::ConnectionRefused),
                "live socket in use"
            );
            fs::remove_file(&socket)?;
        }
        let listener = UnixListener::bind(socket)?;
        let controller = Controller {
            journal,
            base,
            selection,
            directory,
            listener,
            owner,
            runtime: initial.runtime.clone(),
            environment: initial.environment.clone(),
            store,
        };
        controller.persist(&controller.selection)?;
        Ok(Self {
            controller,
            initial,
        })
    }

    pub(super) fn manifest(&self) -> PathBuf {
        self.initial.directory.join("project.toml")
    }

    pub(super) async fn start(
        self,
        sink: GatewayTagWriteSink,
        shutdown: CancellationToken,
        tasks: &mut JoinSet<()>,
    ) -> anyhow::Result<Arc<RwLock<LiveProject>>> {
        let Self {
            mut controller,
            initial,
        } = self;
        let project_id = controller
            .base
            .file_name()
            .and_then(|id| id.to_str())
            .context("invalid project id")?;
        let host = ScriptHost::spawn(
            project_id,
            controller.store.clone(),
            Arc::new(sink),
            vec![],
            ScriptHostOptions::default(),
        );
        host.replace(initial.scripts).await?;
        server::set_default_script_host(host.clone());
        let mut jobs = JoinSet::new();
        for reports in &initial.view.reports {
            jobs.spawn(reports.clone().run());
        }
        let view = Arc::new(RwLock::new(initial.view));
        let active = view.clone();
        tasks.spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    _=shutdown.cancelled()=>break,
                    result=controller.serve(&host,&active,&mut jobs,&shutdown)=>{
                        if let Err(error)=result{warn!(%error,"live release control failed");}
                    }
                }
            }
            jobs.shutdown().await;
            host.shutdown().await;
        });
        Ok(view)
    }
}

impl Controller {
    // Rename is the commit point. Recovery always boots the chosen complete release.
    fn persist(&self, selection: &Selection) -> anyhow::Result<()> {
        let temporary = self.base.join(format!(".live-{}", Uuid::new_v4()));
        let mut file = File::create_new(&temporary)?;
        let result = (|| {
            file.write_all(&serde_json::to_vec(selection)?)?;
            file.sync_all()?;
            fs::rename(&temporary, self.base.join("live.json"))?;
            Ok::<_, anyhow::Error>(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result?;
        if let Err(error) = self.directory.sync_all() {
            warn!(%error,"release directory sync failed");
        }
        Ok(())
    }

    async fn serve(
        &mut self,
        host: &ScriptHost,
        view: &RwLock<LiveProject>,
        jobs: &mut JoinSet<()>,
        shutdown: &CancellationToken,
    ) -> anyhow::Result<()> {
        let (mut stream, _) = self.listener.accept().await?;
        ensure!(
            stream.peer_cred()?.uid() == self.owner,
            "live operations require project owner"
        );
        let result = self.handle(&mut stream, host, view, jobs, shutdown).await;
        let reply = match result {
            Ok(()) => {
                json!({
                    "active": self.selection.active,
                    "previous": self.selection.previous,
                    "generation": self.selection.generation,
                    "environment": self.environment,
                    "runtime": self.runtime,
                })
            }
            Err(error) => json!({"error":error.to_string().chars().take(1024).collect::<String>()}),
        };
        let mut bytes = serde_json::to_vec(&reply)?;
        bytes.push(b'\n');
        timeout(Duration::from_secs(2), stream.write_all(&bytes)).await??;
        Ok(())
    }

    async fn handle(
        &mut self,
        stream: &mut UnixStream,
        host: &ScriptHost,
        view: &RwLock<LiveProject>,
        jobs: &mut JoinSet<()>,
        shutdown: &CancellationToken,
    ) -> anyhow::Result<()> {
        let mut line = String::new();
        timeout(
            Duration::from_secs(2),
            BufReader::new(stream.take(2048)).read_line(&mut line),
        )
        .await??;
        ensure!(line.ends_with('\n'), "incomplete release request");
        let (active, generation, reviewed) = match serde_json::from_str(&line)? {
            Request::Status {} => return Ok(()),
            Request::CancelJob {
                active,
                generation,
                job,
            } => {
                ensure!(
                    active == self.selection.active && generation == self.selection.generation,
                    "stale selection: review status again"
                );
                return host.handle().cancel_job(job).await;
            }
            Request::Publish {
                active,
                generation,
                reviewed,
            } => (active, generation, reviewed),
            Request::Rollback {
                active,
                generation,
                reviewed,
            } => {
                ensure!(
                    self.selection.previous.as_ref() == Some(&reviewed),
                    "review the previous revision before rollback"
                );
                (active, generation, reviewed)
            }
        };
        ensure!(
            active == self.selection.active && generation == self.selection.generation,
            "stale selection: review status again"
        );
        ensure!(active != reviewed, "revision already active");
        let previous = view.read().await.reports.clone();
        for reports in &previous {
            drop(reports.idle_guard().await?);
        }
        let next = candidate(
            &self.base,
            &reviewed,
            Some(&self.runtime),
            &previous,
            &mut self.journal,
            &self.store,
        )
        .await?;
        let selection = Selection {
            anchor: self.selection.anchor.clone(),
            active: reviewed,
            previous: Some(active),
            generation: generation.checked_add(1).context("generation overflow")?,
        };
        let mut current = view.write().await;
        let mut idle = Vec::new();
        for service in &previous {
            idle.push(service.idle_guard().await?);
        }
        self.persist(&selection)?;
        jobs.shutdown().await;
        if let Err(error) = host.replace(next.scripts).await {
            // The selection already survived rename. Never serve a mixed revision.
            warn!(%error,"script host stopped after commit, shutting down for recovery");
            shutdown.cancel();
            anyhow::bail!("restart the live gateway to recover the committed selection");
        }
        *current = next.view;
        for reports in &current.reports {
            jobs.spawn(reports.clone().run());
        }
        info!(revision=%selection.active,generation=selection.generation,"activated live Python release");
        self.selection = selection;
        self.environment = next.environment;
        Ok(())
    }
}
