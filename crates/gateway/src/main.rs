use std::collections::BTreeMap;
use std::io::IsTerminal;
use std::net::SocketAddr;
use std::num::NonZeroU64;
#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use clap::{CommandFactory, FromArgMatches, Parser, parser::ValueSource};
use openwebhmi_alarm_engine::{AlarmJournal, spawn_project_alarm_engine};
use openwebhmi_audit_log::{AuditLog, validate_audit_key};
use openwebhmi_auth::{SessionManager, UserStore};
use openwebhmi_gateway::script_writes::GatewayTagWriteSink;
use openwebhmi_gateway::{project, reports, server, sim_provider};
use openwebhmi_historian::{HistorianStore, spawn_recorder, store::HistoryPolicy};
use openwebhmi_project_store::ProjectStore;
use openwebhmi_protocol::ArtifactKind;
use openwebhmi_scripting::{ScriptHost, ScriptHostOptions};
use openwebhmi_tag_engine::TagStore;
use rand::{TryRng, rngs::SysRng};
use serde::Deserialize;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_util::sync::CancellationToken;
use tracing::{Dispatch, info, warn};
use tracing_subscriber::{EnvFilter, fmt::MakeWriter, util::SubscriberInitExt};

#[cfg(target_os = "linux")]
mod live_python;
mod scheduled;

const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);
const BUILD_COMMIT: &str = env!("OPENWEBHMI_GIT_COMMIT");

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
enum LogFormat {
    Human,
    Json,
}

#[derive(Parser)]
#[command(author, version, about)]
#[command(group(clap::ArgGroup::new("history_source").args(["project", "python_release"])))]
struct Args {
    /// Print license and corresponding-source information, then exit.
    #[arg(long)]
    legal: bool,
    /// Run the authenticated loopback simulation with its own data and a fresh session key.
    #[arg(long, conflicts_with_all = [
        "project", "project_store", "python_release", "python_live", "machine_commands",
        "auth_db", "audit_db", "alarm_db", "history_db", "backup_bind", "backup_max_bytes",
        "dev_insecure", "admin_password", "tls_cert", "tls_key"
    ])]
    portable: bool,
    /// Address the WebSocket gateway binds.
    #[arg(long, default_value = "127.0.0.1:8080")]
    bind: SocketAddr,
    #[command(flatten)]
    websocket_limits: server::WebSocketLimits,
    /// Optional address for the authenticated backup and restore endpoint.
    #[arg(long)]
    backup_bind: Option<SocketAddr>,

    /// Serve unauthenticated HTTP health and metrics probes on a separate socket.
    #[arg(long, num_args = 0..=1, default_missing_value = "127.0.0.1:9090")]
    observability_bind: Option<SocketAddr>,
    /// Maximum compressed backup archive size accepted for restore, in bytes.
    #[arg(long, default_value_t = server::DEFAULT_BACKUP_MAX_BYTES)]
    backup_max_bytes: usize,
    /// Log level used when RUST_LOG is not set.
    #[arg(long, default_value = "info")]
    log_level: String,
    /// Format tracing events on stdout. JSON mode sends first-run instructions to stderr.
    #[arg(
        long,
        value_enum,
        default_value = "human",
        env = "OPENWEBHMI_LOG_FORMAT"
    )]
    log_format: LogFormat,
    /// Optional Phase 1 project file.
    #[arg(long)]
    project: Option<PathBuf>,
    /// Start a verified local CPython release instead of a mutable project.
    #[arg(long,conflicts_with_all=["project","project_store"])]
    python_release: Option<PathBuf>,
    /// Allow owner-only live Python replacement in the release store on Linux.
    #[arg(long, requires = "python_release", conflicts_with = "backup_bind")]
    python_live: bool,
    /// Trusted deployment JSON for named Boolean commands. Disables raw WebSocket writes.
    #[arg(long, requires = "project")]
    machine_commands: Option<PathBuf>,
    /// Optional project-store root for designer/runtime project protocol.
    #[arg(long)]
    project_store: Option<PathBuf>,
    /// Gateway database directory. Defaults to the current user's local OpenWebHMI data directory.
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// Override the auth database path (default: openwebhmi-auth.sqlite under --data-dir).
    #[arg(long)]
    auth_db: Option<PathBuf>,
    /// Override the audit journal path (default: openwebhmi-audit.sqlite under --data-dir).
    #[arg(long)]
    audit_db: Option<PathBuf>,
    /// Override the alarm journal path (default: openwebhmi-alarms.sqlite under --data-dir).
    #[arg(long)]
    alarm_db: Option<PathBuf>,
    /// Override the historian path (default: openwebhmi-history.sqlite under --data-dir).
    #[arg(long)]
    history_db: Option<PathBuf>,
    /// Delete process history older than this many days (disabled by default).
    #[arg(long, requires = "history_source")]
    history_retention_days: Option<NonZeroU64>,
    /// Keep this many newest process samples per tag (disabled by default).
    #[arg(long, requires = "history_source")]
    history_max_rows_per_tag: Option<NonZeroU64>,
    /// Pause historian writes and pruning below this many free bytes.
    #[arg(long, requires = "history_source")]
    history_min_free_bytes: Option<NonZeroU64>,
    /// Audit event retention window in days.
    #[arg(long, default_value_t = 90)]
    audit_retention_days: u64,
    /// Persistent audit key (at least 32 bytes). Required in every mode, separate from JWT.
    #[arg(long, env = "OPENWEBHMI_AUDIT_HMAC_KEY", hide_env_values = true)]
    audit_hmac_key: Option<String>,
    /// JWT signing secret. Required unless --dev-insecure or --portable is passed.
    #[arg(long, env = "OPENWEBHMI_JWT_SECRET", hide_env_values = true)]
    jwt_secret: Option<String>,
    /// Generate an ephemeral JWT signing secret for local development only.
    #[arg(long)]
    dev_insecure: bool,
    /// Initial admin password. If omitted on first run, a generated one is logged once.
    #[arg(long)]
    admin_password: Option<String>,
    /// TLS certificate PEM path. Must be supplied with --tls-key.
    #[arg(long)]
    tls_cert: Option<PathBuf>,
    /// TLS private key PEM path. Must be supplied with --tls-cert.
    #[arg(long)]
    tls_key: Option<PathBuf>,
}

fn default_data_dir() -> anyhow::Result<PathBuf> {
    #[cfg(windows)]
    let directory = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|root| root.join("OpenWebHMI"));
    #[cfg(target_os = "macos")]
    let directory =
        std::env::home_dir().map(|home| home.join("Library/Application Support/OpenWebHMI"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let directory = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".local/share")))
        .map(|root| root.join("openwebhmi"));
    directory
        .filter(|path| path.is_absolute())
        .context("cannot determine the gateway data directory, specify --data-dir")
}

struct DatabasePaths {
    directory: Option<PathBuf>,
    auth: PathBuf,
    audit: PathBuf,
    project: Option<ProjectDatabases>,
}

struct ProjectDatabases {
    alarm: PathBuf,
    history: PathBuf,
}

impl DatabasePaths {
    fn resolve(args: &Args, working_directory: &Path) -> anyhow::Result<Self> {
        let mut directory = None;
        let mut resolve = |explicit: &Option<PathBuf>, name: &str| -> anyhow::Result<PathBuf> {
            if let Some(path) = explicit {
                return Ok(path.clone());
            }
            let root = match &directory {
                Some(root) => root,
                None => directory.insert(match &args.data_dir {
                    Some(path) => path.clone(),
                    None => default_data_dir()?,
                }),
            };
            let path = root.join(name);
            if args.data_dir.is_none() {
                let legacy = working_directory.join(name);
                if legacy != path
                    && legacy
                        .try_exists()
                        .with_context(|| format!("cannot check {legacy:?}"))?
                    && !(path.try_exists()? && path.canonicalize()? == legacy.canonicalize()?)
                {
                    anyhow::bail!(
                        "found legacy database {legacy:?}. To keep using it, pass --data-dir {working_directory:?}. To use a separate deployment, specify its --data-dir explicitly"
                    );
                }
            }
            Ok(path)
        };
        let auth = resolve(&args.auth_db, "openwebhmi-auth.sqlite")?;
        let audit = resolve(&args.audit_db, "openwebhmi-audit.sqlite")?;
        let project = if args.project.is_some() {
            Some(ProjectDatabases {
                alarm: resolve(&args.alarm_db, "openwebhmi-alarms.sqlite")?,
                history: resolve(&args.history_db, "openwebhmi-history.sqlite")?,
            })
        } else {
            None
        };
        Ok(Self {
            directory,
            auth,
            audit,
            project,
        })
    }

    fn prepare(&self) -> anyhow::Result<()> {
        if let Some(directory) = &self.directory {
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            builder.mode(0o700);
            builder.recursive(true).create(directory).with_context(|| {
                format!("failed to create gateway data directory {directory:?}")
            })?;
        }
        Ok(())
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let matches = Args::command().get_matches();
    let mut args = Args::from_arg_matches(&matches)?;
    if args.legal {
        print_legal_source();
        return Ok(());
    }
    let packaged = std::env::args_os().len() == 1
        && std::env::current_exe()?
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(std::ffi::OsStr::new("OpenWebHMI.exe")));
    args.portable |= packaged;
    anyhow::ensure!(
        !args.portable || matches.value_source("jwt_secret") != Some(ValueSource::CommandLine),
        "--portable generates its own session key and cannot use --jwt-secret"
    );
    let result = run_gateway(args, CancellationToken::new(), tokio::signal::ctrl_c()).await;
    if packaged
        && let Err(error) = &result
        && std::io::stdin().is_terminal()
    {
        eprintln!("Cannot start OpenWebHMI: {error:#}\nPress Enter to close.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    result
}

fn seed_portable_project(store: &ProjectStore) -> anyhow::Result<()> {
    const ID: &str = "portable-demo";
    // Commit metadata last. An interrupted first run can finish without replacing
    // an existing view, and later launches leave the user's project untouched.
    if store
        .read_artifact(ID, ArtifactKind::ProjectMeta)?
        .is_none()
    {
        let home = ArtifactKind::View { id: "home".into() };
        if store.read_artifact(ID, home.clone())?.is_none() {
            let view = serde_json::from_str(include_str!(
                "../../../examples/projects/portable-demo/views/home.json"
            ))?;
            store.save_artifact(ID, home, view)?;
        }
        let metadata: toml::Value = toml::from_str(include_str!(
            "../../../examples/projects/portable-demo/project.toml"
        ))?;
        store.save_artifact(
            ID,
            ArtifactKind::ProjectMeta,
            serde_json::to_value(metadata)?,
        )?;
    }
    store.load(ID).context("cannot load portable-demo")?;
    Ok(())
}

fn print_legal_source() {
    println!("OpenWebHMI Gateway {}", env!("CARGO_PKG_VERSION"));
    println!("Product core license: AGPL-3.0-only");
    println!("Wire protocol packages: MPL-2.0");
    println!("Build commit: {BUILD_COMMIT}");
    println!(
        "Corresponding source: https://github.com/sergiogallegos/OpenWebHMI/tree/{BUILD_COMMIT}"
    );
    println!(
        "License map: https://github.com/sergiogallegos/OpenWebHMI/blob/{BUILD_COMMIT}/LICENSE-POLICY.md"
    );
    println!("Official builds include LICENSE, LICENSE-POLICY.md, and THIRD_PARTY_NOTICES.md.");
}

#[derive(Deserialize)]
struct PythonRelease {
    database: Option<serde_json::Value>,
    #[cfg(target_os = "linux")]
    runtime: String,
    scheduled_count: usize,
    calculation_limits: openwebhmi_protocol::CalculationLimits,
    report: Option<reports::Config>,
    application_job: Option<reports::Config>,
    #[serde(default)]
    application_jobs: BTreeMap<String, reports::Config>,
    interpreter: PathBuf,
    project: PathBuf,
    revision: String,
    environment: String,
}

// Run only the embedded verifier with the host interpreter. Preparation and pip
// are deliberately unavailable through a gateway request.
async fn verify_python_release(path: &std::path::Path) -> anyhow::Result<PythonRelease> {
    let python = std::env::var_os("OPENWEBHMI_PYTHON").unwrap_or_else(|| "python3".into());
    // The embedded verifier exceeds the Windows command-line length limit.
    let output = tokio::time::timeout(Duration::from_secs(30), async {
        let mut child = Command::new(python)
            .env_remove("OPENWEBHMI_AUDIT_HMAC_KEY")
            .env_remove("OPENWEBHMI_JWT_SECRET")
            .kill_on_drop(true)
            .args(["-I", "-B", "-S", "-", "verify"])
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut input = child.stdin.take().context("missing verifier stdin")?;
        input
            .write_all(include_bytes!("../../../scripts/python_env.py"))
            .await?;
        drop(input);
        child.wait_with_output().await.map_err(anyhow::Error::from)
    })
    .await
    .context("Python release verification timed out")?
    .context("cannot run CPython release verifier; check OPENWEBHMI_PYTHON")?;
    anyhow::ensure!(
        output.status.success(),
        "Python release verification failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let release: PythonRelease = serde_json::from_slice(&output.stdout)?;
    #[cfg(not(feature = "project-db"))]
    anyhow::ensure!(
        release.database.is_none(),
        "database requires the project-db gateway feature"
    );
    Ok(release)
}

/// Cancel-safe: `serve_websocket`, Ctrl-C, and `CancellationToken::cancelled` are
/// selected so dropping this future just stops waiting; owned service tasks
/// remain in the JoinSet passed to the drain path.
async fn run_gateway(
    mut args: Args,
    shutdown: CancellationToken,
    signal: impl std::future::Future<Output = std::io::Result<()>>,
) -> anyhow::Result<()> {
    init_tracing(&args.log_level, args.log_format)?;
    if args.portable {
        anyhow::ensure!(
            args.bind.ip() == std::net::Ipv4Addr::LOCALHOST,
            "--portable requires a 127.0.0.1 loopback bind"
        );
        anyhow::ensure!(
            args.observability_bind
                .is_none_or(|address| address.ip().is_loopback()),
            "--portable requires a loopback observability bind"
        );
        if args.data_dir.is_none() {
            args.data_dir = Some(default_data_dir()?.join("Portable"));
        }
        args.project_store = args
            .data_dir
            .as_ref()
            .map(|directory| directory.join("projects"));
    }
    let session_secret = if args.portable {
        ephemeral_secret()?
    } else {
        resolve_jwt_secret(args.jwt_secret.as_deref(), args.dev_insecure)?
    };
    let audit_key = args.audit_hmac_key.take().context(
        "Audit key required. Set OPENWEBHMI_AUDIT_HMAC_KEY or pass --audit-hmac-key. Use the same key on restart.",
    )?;
    validate_audit_key(audit_key.as_bytes())
        .context("Invalid OPENWEBHMI_AUDIT_HMAC_KEY or --audit-hmac-key")?;
    anyhow::ensure!(
        args.jwt_secret.as_ref() != Some(&audit_key),
        "OPENWEBHMI_AUDIT_HMAC_KEY must be distinct from the JWT secret"
    );
    let mut options = ScriptHostOptions::default();
    let mut reporting = Vec::new();
    let store = TagStore::new();
    #[cfg(target_os = "linux")]
    let mut live = None;
    if args.python_live {
        #[cfg(not(target_os = "linux"))]
        anyhow::bail!("live Python activation requires Linux");
        #[cfg(target_os = "linux")]
        {
            let startup = live_python::Startup::open(
                args.python_release
                    .as_deref()
                    .context("missing Python release")?,
                store.clone(),
            )
            .await?;
            args.project = Some(startup.manifest());
            live = Some(startup);
        }
    } else if let Some(path) = args.python_release.as_ref() {
        let release = verify_python_release(path).await?;
        info!(revision=%release.revision,environment=%release.environment,"verified Python release");
        args.project = Some(release.project.join("project.toml"));
        options.interpreter = Some(release.interpreter.clone());
        #[cfg(feature = "project-db")]
        if let Some(config) = release.database {
            options.databases = Some(
                openwebhmi_scripting::database::Databases::open(&release.project, config).await?,
            );
        }
        let pool = reports::CalculationPool::new(release.calculation_limits);
        let base = release
            .project
            .ancestors()
            .nth(4)
            .context("invalid schedule store")?;
        anyhow::ensure!(
            base.file_name() == release.project.file_name()
                && release.project.ancestors().nth(3) == Some(base.join("releases").as_path()),
            "invalid schedule directory"
        );
        options.schedule = scheduled::open(base.to_owned(), release.scheduled_count > 0)
            .await?
            .map(|journal| pool.schedule(release.revision.clone(), journal));
        for config in release
            .report
            .into_iter()
            .chain(release.application_job)
            .chain(release.application_jobs.into_values())
        {
            reporting.push((
                (config, pool.clone()),
                release.project.clone(),
                release.interpreter.clone(),
                release.revision.clone(),
            ));
        }
    }
    let databases = DatabasePaths::resolve(&args, &std::env::current_dir()?)?;
    // Reserve the endpoint before consuming the one-time administrator bootstrap.
    let listener = tokio::net::TcpListener::bind(args.bind)
        .await
        .with_context(|| format!("failed to bind gateway listener at {}", args.bind))?;
    let mut auth = init_auth(&args, &databases, session_secret)?;
    let tls = tls_config(&args)?;

    let audit_path = databases.audit.clone();
    let retention_days = args.audit_retention_days;
    let audit_log = tokio::task::spawn_blocking(move || {
        AuditLog::open(&audit_path, retention_days, audit_key.as_bytes())
            .with_context(|| format!("failed to open audit db {audit_path:?}"))
    })
    .await??;
    let mut tasks = JoinSet::new();
    spawn_cancellable(
        &mut tasks,
        shutdown.clone(),
        sim_provider::run(store.clone()),
    );
    server::set_default_audit_log(audit_log.clone());
    let project_store_root = args.project_store.clone().or_else(|| {
        args.project
            .as_ref()
            .and_then(|path| infer_project_store_root(path))
    });

    let mut project_store = match project_store_root {
        Some(root) => Some(ProjectStore::open(root)?),
        None => None,
    };
    if args.portable {
        seed_portable_project(
            project_store
                .as_ref()
                .context("missing portable project store")?,
        )?;
    }

    if args.python_release.is_some() {
        project_store = project_store.map(ProjectStore::pin_release);
    }
    let mut maintenance = None;
    let mut script_host = None;
    let mut monitor_health = None;
    let driver_handles = if let Some(path) = args.project.as_ref() {
        let project = project::load(path)?;
        if args.python_release.is_some() {
            anyhow::ensure!(
                project.version == 0,
                "Prepared release has mutable revisions"
            );
            let mut services = Vec::new();
            for (config, directory, interpreter, revision) in reporting {
                let service = reports::Reports::new(
                    config,
                    (&directory, &revision),
                    interpreter,
                    &services,
                    &project,
                    store.clone(),
                    #[cfg(feature = "project-db")]
                    options.databases.clone(),
                )
                .await?;
                services.push(service.clone());
                auth = auth.with_reports(service.clone());
                spawn_cancellable(&mut tasks, shutdown.clone(), service.run());
            }
        } else {
            let manifest: toml::Value = toml::from_str(&std::fs::read_to_string(
                path.with_file_name("project.toml"),
            )?)?;
            anyhow::ensure!(
                !project
                    .scripts
                    .iter()
                    .any(|script| script.scheduled_job().is_some())
                    && manifest.get("report").is_none()
                    && manifest.get("application_job").is_none()
                    && manifest.get("application_jobs").is_none()
                    && manifest.get("calculation_limits").is_none()
                    && manifest.get("database").is_none()
                    && (manifest.get("python").is_none()
                        || !project.scripts.iter().any(|script| script.enabled)),
                "Managed scripts require --python-release"
            );
        }
        auth = auth.with_write_project(project.id.clone());
        let same_store = match (&args.project_store, infer_project_store_root(path)) {
            (None, Some(_)) => true,
            (Some(configured), Some(root)) => root.canonicalize()? == configured.canonicalize()?,
            _ => false,
        };
        if same_store {
            auth = auth.with_deployment_project(project.id.clone());
        }
        let inputs = project::monitor_inputs(&project)?;
        let monitor = if let Some(groups) = inputs {
            anyhow::ensure!(
                same_store && args.machine_commands.is_none(),
                "A read-only monitor requires the active store and no machine commands"
            );
            let source = project_store
                .take()
                .context("Missing monitor project store")?
                .with_input_monitor(project.id.clone(), groups);
            project_store = Some(source.clone());
            Some(source)
        } else {
            None
        };
        if let Some(policy) = args.machine_commands.as_ref() {
            let json = std::fs::read_to_string(policy).context("reading machine commands")?;
            auth = auth.with_machine_commands(&project, &json, audit_log.clone())?;
        }
        let project_databases = databases
            .project
            .context("missing project database paths")?;
        let policy = HistoryPolicy {
            retention_days: args.history_retention_days,
            max_rows_per_tag: args.history_max_rows_per_tag,
            min_free_bytes: args.history_min_free_bytes,
        };
        let path = project_databases.history;
        let historian = tokio::task::spawn_blocking(move || {
            HistorianStore::open_with_policy(&path, policy)
                .with_context(|| format!("failed to open history db {path:?}"))
        })
        .await??;
        if policy != HistoryPolicy::default() {
            maintenance = Some((historian.clone(), policy));
        }
        spawn_history_recorder(
            historian,
            &mut tasks,
            shutdown.clone(),
            store.clone(),
            project_store.clone(),
            &project,
        );
        spawn_alarm_runtime(
            &project_databases.alarm,
            &mut tasks,
            shutdown.clone(),
            store.clone(),
            project_store.clone(),
            &project,
        )?;
        if let Some(source) = monitor {
            let (monitor, health) = project::input_monitor_observed(project, store.clone(), source);
            monitor_health = Some(health);
            spawn_cancellable(&mut tasks, shutdown.clone(), monitor);
            project::DriverHandles::new()
        } else {
            let driver_handles = project::spawn_project(project.clone(), store.clone())?;
            let sink = GatewayTagWriteSink::with_audit_log(
                driver_handles.clone(),
                store.clone(),
                Some(audit_log.clone()),
            );
            if args.python_live {
                #[cfg(target_os = "linux")]
                {
                    let startup = live.context("missing live startup")?;
                    auth = auth.with_live_project(
                        startup.start(sink, shutdown.clone(), &mut tasks).await?,
                    );
                }
            } else {
                script_host = spawn_script_runtime(
                    &mut tasks,
                    shutdown.clone(),
                    store.clone(),
                    project_store.clone(),
                    &project,
                    sink,
                    options,
                );
            }
            driver_handles
        }
    } else {
        project::DriverHandles::new()
    };

    // The authenticated backup channel shares the WebSocket TLS configuration.
    let backup_project_store = project_store.clone();
    let backup_auth = auth.clone();
    if let (Some(bind), Some(project_store)) = (args.backup_bind, backup_project_store) {
        let backup_tls = tls.clone().map(TlsAcceptor::from);
        let backup_max_bytes = args.backup_max_bytes;
        spawn_cancellable(&mut tasks, shutdown.clone(), async move {
            match tokio::net::TcpListener::bind(bind).await {
                Ok(listener) => {
                    if let Err(err) = server::serve_backup_http(
                        listener,
                        project_store,
                        backup_auth,
                        backup_tls,
                        backup_max_bytes,
                    )
                    .await
                    {
                        warn!(error = %err, "backup HTTP side-channel stopped");
                    }
                }
                Err(err) => warn!(%bind, error = %err, "failed to bind backup HTTP side-channel"),
            }
        });
    }

    if args.portable {
        let data = args
            .data_dir
            .as_ref()
            .context("missing portable data directory")?;
        let instructions = if args.bind.port() == 8080 {
            "Open index.html beside OpenWebHMI.exe and sign in as admin. Press Ctrl+C to stop."
        } else {
            "Custom port selected. The packaged index.html requires port 8080. Press Ctrl+C to stop."
        };
        startup_notice(
            args.log_format,
            format_args!(
                "Data: {}\nOpenWebHMI SIMULATION | ws://{}\n{instructions}",
                data.display(),
                listener.local_addr()?
            ),
        );
    }
    if let Some(host) = &script_host {
        spawn_cancellable(
            &mut tasks,
            shutdown.clone(),
            auth.observe_script_errors(host.subscribe_events()),
        );
    }
    auth.set_monitor_health(monitor_health.clone());
    let config = server::WebSocketServerConfig {
        store,
        project_store,
        driver_handles,
        auth: Some(auth),
        tls: tls.map(TlsAcceptor::from),
        limits: args.websocket_limits,
    };
    let metrics = server::WebSocketMetrics::default();
    if let Some(bind) = args.observability_bind {
        if !bind.ip().is_loopback() {
            warn!(%bind, "observability HTTP is unauthenticated and unencrypted");
        }
        let state =
            server::observability::Observability::new(&config, monitor_health, metrics.clone());
        spawn_cancellable(&mut tasks, shutdown.clone(), async move {
            match tokio::net::TcpListener::bind(bind).await {
                Ok(listener) => {
                    if let Err(error) =
                        server::observability::serve_observability_http(listener, state).await
                    {
                        warn!(%error, "observability HTTP stopped");
                    }
                }
                Err(error) => warn!(%bind, %error, "failed to bind observability HTTP"),
            }
        });
    }
    // A failed project startup must not trigger retention deletions.
    if let Some((historian, policy)) = maintenance {
        info!(?policy, "historian maintenance enabled");
        tasks.spawn(history_maintenance(historian, shutdown.clone()));
    }
    let result = tokio::select! {
        result = server::serve_websocket_observed(
            listener,
            config,
            shutdown.clone(),
            &mut tasks,
            metrics,
        ) => {
            shutdown.cancel();
            result
        }
        signal = signal => {
            signal.context("failed to listen for ctrl-c")?;
            info!("shutdown signal received");
            shutdown.cancel();
            Ok(())
        }
        _ = shutdown.cancelled() => {
            info!("shutdown token cancelled");
            Ok(())
        }
    };
    drain_tasks(&mut tasks).await;
    result
}

/// Cancel-safe: dropping this helper future cancels the select, and callers
/// must pass work that is safe to drop at any yield point.
fn spawn_cancellable<F>(tasks: &mut JoinSet<()>, shutdown: CancellationToken, work: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    tasks.spawn(async move {
        tokio::select! {
            _ = shutdown.cancelled() => {}
            _ = work => {}
        }
    });
}

/// Cancel-safe: dropping the drain future only stops awaiting task completion;
/// tasks remain owned by the provided JoinSet.
async fn drain_tasks(tasks: &mut JoinSet<()>) {
    let drained = tokio::time::timeout(SHUTDOWN_GRACE, async {
        while tasks.join_next().await.is_some() {}
    })
    .await;
    if drained.is_err() {
        warn!(
            ?SHUTDOWN_GRACE,
            remaining = tasks.len(),
            "shutdown drain timed out"
        );
        tasks.abort_all();
        while tasks.join_next().await.is_some() {}
    }
}

/// Cancel-safe: the project-change receiver uses Tokio broadcast `recv`, and
/// shutdown cancellation only drops pending restart requests.
fn spawn_script_runtime(
    tasks: &mut JoinSet<()>,
    shutdown: CancellationToken,
    store: TagStore,
    project_store: Option<ProjectStore>,
    project: &openwebhmi_project_store::Project,
    write_sink: GatewayTagWriteSink,
    options: ScriptHostOptions,
) -> Option<ScriptHost> {
    let scripts = project
        .scripts
        .iter()
        .filter(|script| script.enabled)
        .cloned()
        .collect::<Vec<_>>();
    if scripts.is_empty() && options.schedule.is_none() {
        return None;
    }

    info!(
        project_id = %project.id,
        count = scripts.len(),
        "starting project scripts"
    );
    let host = ScriptHost::spawn(
        project.id.clone(),
        store,
        Arc::new(write_sink),
        scripts,
        options,
    );
    server::set_default_script_host(host.clone());
    let shutdown_handle = host.clone();
    if let Some(project_store) = project_store {
        let project_id = project.id.clone();
        let handle = host.handle();
        tasks.spawn(async move {
            let mut changes = project_store.subscribe_changes(Some(&project_id));
            loop {
                tokio::select! {
                    _ = shutdown.cancelled() => {
                        shutdown_handle.shutdown().await;
                        return;
                    }
                    change = changes.recv() => match change {
                    Ok(change)
                        if change.project_id == project_id
                            && matches!(
                                change.artifact,
                                ArtifactKind::ScriptSource { .. } | ArtifactKind::Script { .. }
                            ) =>
                    {
                        let script_id = match change.artifact {
                            ArtifactKind::ScriptSource { id } | ArtifactKind::Script { id } => id,
                            _ => continue,
                        };
                        if let Err(err) = handle.kill_worker(script_id.clone()).await {
                            warn!(
                                project_id = %project_id,
                                script_id = %script_id,
                                error = %err,
                                "failed to restart script after project change"
                            );
                        }
                    }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        warn!(project_id = %project_id, skipped, "script project change subscriber lagged");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                }
                }
            }
        });
    } else {
        tasks.spawn(async move {
            shutdown.cancelled().await;
            shutdown_handle.shutdown().await;
        });
    }
    Some(host)
}

async fn reload_project(
    store: &ProjectStore,
    project_id: &str,
) -> anyhow::Result<openwebhmi_project_store::Project> {
    let store = store.clone();
    let project_id = project_id.to_owned();
    tokio::task::spawn_blocking(move || store.load(&project_id)).await?
}

/// Cancel-safe: the project-change receiver uses Tokio broadcast `recv`, and
/// shutdown cancellation aborts owned alarm subscription tasks.
fn spawn_alarm_runtime(
    path: &Path,
    tasks: &mut JoinSet<()>,
    shutdown: CancellationToken,
    store: TagStore,
    project_store: Option<ProjectStore>,
    project: &openwebhmi_project_store::Project,
) -> anyhow::Result<()> {
    let journal =
        AlarmJournal::open(path).with_context(|| format!("failed to open alarm db {path:?}"))?;
    server::set_default_alarm_journal(journal.clone());
    let engine = spawn_project_alarm_engine(
        project.id.clone(),
        store,
        journal,
        project::alarm_definitions(project)?,
    );
    let Some(project_store) = project_store else {
        let engine = Arc::new(std::sync::Mutex::new(engine));
        server::set_default_alarm_engine(engine.clone());
        tasks.spawn(async move {
            shutdown.cancelled().await;
            if let Ok(mut engine) = engine.lock() {
                engine.abort();
            }
        });
        return Ok(());
    };

    let project_id = project.id.clone();
    let engine = Arc::new(std::sync::Mutex::new(engine));
    server::set_default_alarm_engine(engine.clone());
    let mut changes = project_store.subscribe_changes(Some(&project_id));
    tasks.spawn(async move {
        loop {
            let change = tokio::select! {
                _ = shutdown.cancelled() => {
                    if let Ok(mut engine) = engine.lock() { engine.abort(); }
                    return;
                }
                change = changes.recv() => change,
            };
            match change {
                Ok(change)
                    if change.project_id == project_id
                        && matches!(change.artifact, ArtifactKind::Alarms) => {}
                Ok(_) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    warn!(%project_id,skipped,"reloading latest alarms after missed changes");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            }
            match reload_project(&project_store, &project_id)
                .await
                .and_then(|project| project::alarm_definitions(&project))
            {
                Ok(definitions) => {
                    if let Ok(mut engine) = engine.lock() {
                        engine.update_definitions(definitions);
                    }
                }
                Err(error) => warn!(%project_id,%error,"failed to reload alarm definitions"),
            }
        }
    });
    Ok(())
}

fn history_pass(store: &HistorianStore, cancellation: &CancellationToken) -> anyhow::Result<bool> {
    let now = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    let mut cursor = 0;
    let mut more = false;
    while !cancellation.is_cancelled()
        && let Some(step) = store.maintain_next(now, cursor)?
    {
        cursor = step.tag_id;
        more |= step.more;
        if step.deleted > 0 {
            info!(
                tag_id = cursor,
                deleted = step.deleted,
                "historian retention removed samples"
            );
        }
    }
    Ok(more)
}

async fn history_maintenance(historian: HistorianStore, shutdown: CancellationToken) {
    while !shutdown.is_cancelled() {
        let store = historian.clone();
        let cancellation = shutdown.clone();
        let pass = tokio::task::spawn_blocking(move || history_pass(&store, &cancellation)).await;
        let delay = match pass {
            Ok(Ok(true)) => Duration::from_secs(1),
            Ok(Ok(false)) => Duration::from_secs(60),
            Ok(Err(error)) => {
                warn!(%error, "historian maintenance paused, retrying in one minute");
                Duration::from_secs(60)
            }
            Err(error) => {
                warn!(%error, "historian maintenance worker failed");
                Duration::from_secs(60)
            }
        };
        tokio::select! {
            _ = shutdown.cancelled() => break,
            _ = tokio::time::sleep(delay) => {}
        }
    }
}

/// Cancel-safe: the project-change receiver uses Tokio broadcast `recv`, and
/// shutdown stops subscriptions before draining admitted history batches.
fn spawn_history_recorder(
    historian: HistorianStore,
    tasks: &mut JoinSet<()>,
    shutdown: CancellationToken,
    store: TagStore,
    project_store: Option<ProjectStore>,
    project: &openwebhmi_project_store::Project,
) {
    server::set_default_historian(historian.clone());

    let mut recorder = spawn_recorder(store, historian, project::history_configs(project));
    let Some(project_store) = project_store else {
        tasks.spawn(async move {
            shutdown.cancelled().await;
            if let Err(error) = recorder.shutdown().await {
                warn!(%error, "historian writer stopped unexpectedly");
            }
        });
        return;
    };

    let project_id = project.id.clone();
    let mut changes = project_store.subscribe_changes(Some(&project_id));
    tasks.spawn(async move {
        loop {
            let change = tokio::select! {
                _ = shutdown.cancelled() => break,
                change = changes.recv() => change,
            };
            match change {
                Ok(change)
                    if change.project_id == project_id
                        && matches!(change.artifact, ArtifactKind::Tags) => {}
                Ok(_) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    warn!(%project_id,skipped,"reloading latest tags after missed changes");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
            match reload_project(&project_store, &project_id).await {
                Ok(project) => recorder.update_configs(project::history_configs(&project)),
                Err(error) => warn!(%project_id,%error,"failed to reload historian configuration"),
            }
        }
        if let Err(error) = recorder.shutdown().await {
            warn!(%error, "historian writer stopped unexpectedly");
        }
    });
}

fn init_auth(
    args: &Args,
    databases: &DatabasePaths,
    session_secret: Vec<u8>,
) -> anyhow::Result<server::AuthContext> {
    databases.prepare()?;
    let users = UserStore::open(&databases.auth)
        .with_context(|| format!("failed to open auth db {:?}", databases.auth))?;
    let bootstrap = users.bootstrap_admin(args.admin_password.as_deref())?;
    if let Some(password) = bootstrap.generated_password {
        if args.portable || args.log_format == LogFormat::Json {
            startup_notice(
                args.log_format,
                format_args!(
                    "First-run admin password: {password}\nSave this password now. It is shown only once. Rotate it immediately."
                ),
            );
        } else {
            info!(
                username = %bootstrap.user.username,
                password = %password,
                "generated first-run admin password; ROTATE THIS IMMEDIATELY"
            );
        }
    }

    Ok(server::AuthContext::new(
        users,
        SessionManager::new(session_secret, Duration::from_secs(8 * 60 * 60)),
    ))
}

fn resolve_jwt_secret(secret: Option<&str>, dev_insecure: bool) -> anyhow::Result<Vec<u8>> {
    if let Some(secret) = secret.filter(|secret| !secret.is_empty()) {
        return Ok(secret.as_bytes().to_vec());
    }
    if !dev_insecure {
        anyhow::bail!(
            "JWT signing secret is required. Set OPENWEBHMI_JWT_SECRET or pass --jwt-secret. For local development, pass --dev-insecure."
        );
    }
    warn!(
        "--dev-insecure generated an ephemeral JWT signing secret. DO NOT USE IN PRODUCTION. Tokens become invalid on restart."
    );
    ephemeral_secret()
}

fn ephemeral_secret() -> anyhow::Result<Vec<u8>> {
    let mut secret = vec![0; 32];
    SysRng.try_fill_bytes(&mut secret)?;
    Ok(secret)
}

fn tls_config(args: &Args) -> anyhow::Result<Option<Arc<ServerConfig>>> {
    let (Some(cert_path), Some(key_path)) = (&args.tls_cert, &args.tls_key) else {
        if args.tls_cert.is_some() || args.tls_key.is_some() {
            anyhow::bail!("--tls-cert and --tls-key must be supplied together");
        }
        return Ok(None);
    };

    let cert_file = std::fs::File::open(cert_path)
        .with_context(|| format!("failed to open TLS certificate {:?}", cert_path))?;
    let mut cert_reader = std::io::BufReader::new(cert_file);
    let certs = rustls_pemfile::certs(&mut cert_reader)
        .collect::<Result<Vec<_>, _>>()
        .context("failed to parse TLS certificate")?;

    let key_file = std::fs::File::open(key_path)
        .with_context(|| format!("failed to open TLS private key {:?}", key_path))?;
    let mut key_reader = std::io::BufReader::new(key_file);
    let key = rustls_pemfile::private_key(&mut key_reader)
        .context("failed to parse TLS private key")?
        .context("TLS private key file contained no key")?;

    let config = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("invalid TLS certificate/key pair")?;
    Ok(Some(Arc::new(config)))
}

fn startup_notice(format: LogFormat, notice: std::fmt::Arguments<'_>) {
    // Portable startup must be visible even when the log filter disables all events.
    match format {
        LogFormat::Human => println!("{notice}"),
        LogFormat::Json => eprintln!("{notice}"),
    }
}

fn log_dispatch(
    filter: EnvFilter,
    format: LogFormat,
    writer: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> Dispatch {
    let subscriber = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(writer);
    match format {
        LogFormat::Human => Dispatch::new(subscriber.finish()),
        LogFormat::Json => Dispatch::new(subscriber.json().finish()),
    }
}

fn init_tracing(log_level: &str, format: LogFormat) -> anyhow::Result<()> {
    let filter = EnvFilter::try_from_default_env()
        .or_else(|_| EnvFilter::try_new(log_level))
        .context("invalid log filter")?;

    let _ = log_dispatch(filter, format, std::io::stdout).try_init();
    Ok(())
}

fn infer_project_store_root(project_path: &std::path::Path) -> Option<PathBuf> {
    project_path.parent()?.parent().map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use std::future;
    use std::io::{Read, Seek};
    use std::net::{IpAddr, Ipv4Addr};

    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::connect_async;
    use tokio_tungstenite::tungstenite::Message;
    use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

    use super::*;

    #[test]
    fn history_pass_respects_cancellation_and_visits_inactive_tags() {
        let directory = tempfile::tempdir().unwrap();
        let store = HistorianStore::open_with_policy(
            directory.path().join("history.sqlite"),
            HistoryPolicy {
                retention_days: NonZeroU64::new(30),
                ..HistoryPolicy::default()
            },
        )
        .unwrap();
        for tag in ["a", "b"] {
            store
                .write_sample(
                    tag,
                    1,
                    &openwebhmi_protocol::TagValue::Int(1),
                    openwebhmi_protocol::Quality::Good,
                )
                .unwrap();
        }
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        assert!(!history_pass(&store, &cancelled).unwrap());
        let count = |tag: &str| {
            store
                .read(tag, 0, 10, openwebhmi_historian::Aggregation::Raw, 10)
                .unwrap()
                .len()
        };
        assert_eq!(count("a"), 1);
        assert!(!history_pass(&store, &CancellationToken::new()).unwrap());
        assert_eq!(count("a"), 0);
        assert_eq!(count("b"), 0);
    }

    #[test]
    fn history_policy_requires_a_project_and_positive_limits() {
        let project = "--project=demo/project.toml";
        for name in [
            "--history-retention-days",
            "--history-max-rows-per-tag",
            "--history-min-free-bytes",
        ] {
            assert!(
                Args::try_parse_from(["gateway", project, name, "1"]).is_ok(),
                "{name}"
            );
            assert!(Args::try_parse_from(["gateway", project, name, "0"]).is_err());
            assert!(Args::try_parse_from(["gateway", name, "1"]).is_err());
            assert!(Args::try_parse_from(["gateway", "--portable", name, "1"]).is_err());
        }
    }

    #[test]
    fn observability_defaults_to_disabled_then_loopback() {
        assert!(
            Args::try_parse_from(["gateway"])
                .unwrap()
                .observability_bind
                .is_none()
        );
        let address = Args::try_parse_from(["gateway", "--observability-bind"])
            .unwrap()
            .observability_bind
            .unwrap();
        assert!(address.ip().is_loopback());
    }

    #[test]
    fn log_format_accepts_human_and_json() {
        for (flag, format) in [("json", LogFormat::Json), ("human", LogFormat::Human)] {
            let args = Args::try_parse_from(["gateway", "--log-format", flag]).unwrap();
            assert_eq!(args.log_format, format);
        }
        assert!(Args::try_parse_from(["gateway", "--log-format=xml"]).is_err());
    }

    #[test]
    fn log_format_json_emits_one_object_per_event_and_honors_filter() {
        let mut file = tempfile::tempfile().unwrap();
        let writer = std::sync::Mutex::new(file.try_clone().unwrap());
        let dispatch = log_dispatch(EnvFilter::new("info"), LogFormat::Json, writer);
        tracing::dispatcher::with_default(&dispatch, || {
            tracing::debug!("filtered");
            info!(count = 3, "one\ntwo");
            warn!(ready = false, "driver unavailable");
        });
        file.rewind().unwrap();
        let mut output = String::new();
        file.read_to_string(&mut output).unwrap();
        let records: Vec<serde_json::Value> = output
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["level"], "INFO");
        assert_eq!(records[0]["fields"]["count"], 3);
        assert_eq!(records[0]["fields"]["message"], "one\ntwo");
        assert_eq!(records[1]["level"], "WARN");
        assert_eq!(records[1]["fields"]["ready"], false);
    }

    #[test]
    fn portable_rejects_deployment_and_credential_overrides() {
        for option in [
            "--project=demo/project.toml",
            "--project-store=external",
            "--python-release=release",
            "--auth-db=auth.sqlite",
            "--audit-db=audit.sqlite",
            "--history-db=history.sqlite",
            "--alarm-db=alarm.sqlite",
            "--backup-bind=127.0.0.1:0",
            "--admin-password=example",
            "--dev-insecure",
            "--tls-cert=cert.pem",
        ] {
            assert!(
                Args::try_parse_from(["gateway", "--portable", option]).is_err(),
                "{option}"
            );
        }
    }

    #[tokio::test]
    async fn portable_rejects_nonlocal_and_busy_endpoints_before_creating_data() {
        let directory = tempfile::tempdir().unwrap();
        let data = directory.path().join("portable");
        let occupied = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        for (bind, message) in [
            ("0.0.0.0:0".to_owned(), "requires a 127.0.0.1"),
            (
                occupied.local_addr().unwrap().to_string(),
                "failed to bind gateway listener",
            ),
        ] {
            let args = Args::try_parse_from([
                "gateway",
                "--portable",
                "--audit-hmac-key=portable-test-only-persistent-audit-key",
                "--bind",
                &bind,
                "--data-dir",
                data.to_str().unwrap(),
            ])
            .unwrap();
            let shutdown = CancellationToken::new();
            shutdown.cancel();
            let error = run_gateway(args, shutdown, future::pending())
                .await
                .unwrap_err();
            assert!(error.to_string().contains(message), "{error}");
            assert!(!data.exists());
        }
    }

    #[tokio::test]
    async fn portable_gateway_preserves_sample_edits_across_restarts() {
        let directory = tempfile::tempdir().unwrap();
        let data = directory.path().join("portable data");
        let projects = data.join("projects");
        for first_run in [true, false] {
            let args = Args::try_parse_from([
                "gateway",
                "--portable",
                "--audit-hmac-key=portable-test-only-persistent-audit-key",
                "--bind=127.0.0.1:0",
                "--data-dir",
                data.to_str().unwrap(),
            ])
            .unwrap();
            let shutdown = CancellationToken::new();
            shutdown.cancel();
            run_gateway(args, shutdown, future::pending())
                .await
                .unwrap();
            let store = ProjectStore::open(&projects).unwrap();
            let sample = store.load("portable-demo").unwrap();
            assert!(sample.scripts.is_empty() && sample.drivers.is_empty());
            let mut view = sample
                .views
                .into_iter()
                .find(|view| view.id == "home")
                .unwrap();
            if first_run {
                view.title = "My edited home".into();
                store
                    .save_artifact(
                        "portable-demo",
                        ArtifactKind::View {
                            id: view.id.clone(),
                        },
                        serde_json::to_value(view).unwrap(),
                    )
                    .unwrap();
            } else {
                assert_eq!(view.title, "My edited home");
            }
        }
        assert!(data.join("openwebhmi-auth.sqlite").is_file());
        assert!(data.join("openwebhmi-audit.sqlite").is_file());
    }

    #[test]
    fn database_defaults_are_stable_and_legacy_files_require_an_explicit_choice() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let mut args = Args::try_parse_from(["gateway", "--project=demo/project.toml"]).unwrap();
        let root = default_data_dir().unwrap();
        assert!(root.is_absolute());
        #[cfg(windows)]
        assert_eq!(
            root,
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("OpenWebHMI")
        );
        for cwd in [first.path(), second.path()] {
            let paths = DatabasePaths::resolve(&args, cwd).unwrap();
            assert_eq!(paths.auth, root.join("openwebhmi-auth.sqlite"));
            assert_eq!(paths.audit, root.join("openwebhmi-audit.sqlite"));
            let project = paths.project.unwrap();
            assert_eq!(project.alarm, root.join("openwebhmi-alarms.sqlite"));
            assert_eq!(project.history, root.join("openwebhmi-history.sqlite"));
        }
        let legacy = first.path().join("openwebhmi-alarms.sqlite");
        std::fs::write(&legacy, b"existing").unwrap();
        let error = DatabasePaths::resolve(&args, first.path())
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("--data-dir") && error.contains("openwebhmi-alarms.sqlite"));
        args.project = None;
        assert!(
            DatabasePaths::resolve(&args, first.path())
                .unwrap()
                .project
                .is_none()
        );
        args.project = Some("demo/project.toml".into());
        args.data_dir = Some(first.path().into());
        assert_eq!(
            DatabasePaths::resolve(&args, first.path())
                .unwrap()
                .project
                .unwrap()
                .alarm,
            legacy
        );
        assert_eq!(std::fs::read(legacy).unwrap(), b"existing");
    }

    #[test]
    fn explicit_database_paths_stay_independent_of_the_data_directory() {
        let root = tempfile::tempdir().unwrap();
        let args = Args::try_parse_from([
            "gateway",
            "--project=demo/project.toml",
            "--data-dir=unused",
            "--auth-db=users.sqlite",
            "--audit-db=events.sqlite",
            "--alarm-db=alarms.sqlite",
            "--history-db=history.sqlite",
        ])
        .unwrap();
        let paths = DatabasePaths::resolve(&args, root.path()).unwrap();
        assert!(paths.directory.is_none());
        assert_eq!(paths.auth, Path::new("users.sqlite"));
        assert_eq!(paths.audit, Path::new("events.sqlite"));
        let project = paths.project.unwrap();
        assert_eq!(project.alarm, Path::new("alarms.sqlite"));
        assert_eq!(project.history, Path::new("history.sqlite"));
    }

    #[test]
    fn websocket_limits_parse_defaults_and_overrides() {
        let defaults = Args::try_parse_from(["gateway"]).unwrap().websocket_limits;
        assert_eq!(defaults.max_connections, 50);
        assert_eq!(defaults.max_message_bytes, 4 * 1024 * 1024);
        assert_eq!(defaults.max_subscriptions_per_connection, 2048);
        assert_eq!(defaults.login_max_attempts, 5);
        assert_eq!(defaults.login_lockout_secs, 60);
        assert_eq!(defaults.handshake_timeout_secs, 30);

        let limits = Args::try_parse_from([
            "gateway",
            "--max-connections=2",
            "--max-message-bytes=1024",
            "--max-subscriptions-per-connection=3",
            "--login-max-attempts=4",
            "--login-lockout-secs=5",
            "--handshake-timeout-secs=6",
        ])
        .unwrap()
        .websocket_limits;
        assert_eq!(limits.max_connections, 2);
        assert_eq!(limits.max_message_bytes, 1024);
        assert_eq!(limits.max_subscriptions_per_connection, 3);
        assert_eq!(limits.login_max_attempts, 4);
        assert_eq!(limits.login_lockout_secs, 5);
        assert_eq!(limits.handshake_timeout_secs, 6);
        assert!(Args::try_parse_from(["gateway", "--handshake-timeout-secs=0"]).is_err());
    }

    #[tokio::test]
    async fn missing_jwt_secret_fails_before_binding_or_opening_databases() {
        let tempdir = tempfile::tempdir().unwrap();
        let occupied = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut args = test_args(tempdir.path(), occupied.local_addr().unwrap());
        args.jwt_secret = None;

        let databases = DatabasePaths::resolve(&args, tempdir.path()).unwrap();
        let error = run_gateway(args, CancellationToken::new(), future::pending())
            .await
            .unwrap_err();
        let message = error.to_string();
        for option in ["OPENWEBHMI_JWT_SECRET", "--jwt-secret", "--dev-insecure"] {
            assert!(message.contains(option), "{message}");
        }
        assert!(!databases.auth.exists());
        assert!(!databases.audit.exists());
    }

    #[test]
    fn jwt_secret_resolution_rejects_empty_configuration() {
        assert!(resolve_jwt_secret(Some(""), false).is_err());
    }

    #[test]
    fn dev_insecure_generates_a_fresh_secret() {
        let first = resolve_jwt_secret(None, true).unwrap();
        let second = resolve_jwt_secret(None, true).unwrap();

        assert_eq!(first.len(), 32);
        assert_ne!(first, second);
    }

    #[test]
    fn explicit_jwt_secret_takes_precedence_over_dev_insecure() {
        for dev_insecure in [false, true] {
            assert_eq!(
                resolve_jwt_secret(Some("test-secret"), dev_insecure).unwrap(),
                b"test-secret"
            );
        }
    }

    #[tokio::test]
    async fn shutdown_token_drains_gateway_tasks() {
        let tempdir = tempfile::tempdir().unwrap();
        let shutdown = CancellationToken::new();
        let cancel = shutdown.clone();
        let args = Args {
            legal: false,
            portable: false,
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            websocket_limits: server::WebSocketLimits::default(),
            backup_bind: None,
            observability_bind: None,
            backup_max_bytes: server::DEFAULT_BACKUP_MAX_BYTES,
            log_level: "off".to_string(),
            log_format: LogFormat::Human,
            project: None,
            python_release: None,
            python_live: false,
            machine_commands: None,
            project_store: None,
            data_dir: Some(tempdir.path().to_owned()),
            auth_db: None,
            audit_db: None,
            alarm_db: None,
            history_db: None,
            history_retention_days: None,
            history_max_rows_per_tag: None,
            history_min_free_bytes: None,
            audit_retention_days: 90,
            jwt_secret: Some("test-secret".to_string()),
            audit_hmac_key: Some("shutdown-test-only-persistent-audit-key".into()),
            dev_insecure: false,
            admin_password: Some("admin-password".to_string()),
            tls_cert: None,
            tls_key: None,
        };

        let gateway = tokio::spawn(run_gateway(
            args,
            shutdown,
            future::pending::<std::io::Result<()>>(),
        ));
        cancel.cancel();

        tokio::time::timeout(SHUTDOWN_GRACE + Duration::from_secs(1), gateway)
            .await
            .expect("gateway should drain before the shutdown deadline")
            .expect("gateway task should not panic")
            .expect("gateway should shut down cleanly");
    }

    #[tokio::test]
    async fn shutdown_token_drains_project_gateway_tasks() {
        let tempdir = tempfile::tempdir().unwrap();
        let project_path = write_shutdown_project_fixture(tempdir.path());
        let shutdown = CancellationToken::new();
        let cancel = shutdown.clone();
        let data = tempdir.path().join("station data");
        let alarm = tempdir.path().join("custom-alarms.sqlite");
        let history = tempdir.path().join("custom-history.sqlite");
        let args = Args::try_parse_from([
            "gateway",
            "--bind=127.0.0.1:0",
            "--backup-bind=127.0.0.1:0",
            "--project",
            project_path.to_str().unwrap(),
            "--project-store",
            tempdir.path().to_str().unwrap(),
            "--data-dir",
            data.to_str().unwrap(),
            "--alarm-db",
            alarm.to_str().unwrap(),
            "--history-db",
            history.to_str().unwrap(),
            "--jwt-secret=test-secret",
            "--audit-hmac-key=shutdown-test-only-persistent-audit-key",
            "--admin-password=admin-password",
            "--log-level=off",
        ])
        .unwrap();

        let gateway = tokio::spawn(run_gateway(
            args,
            shutdown,
            future::pending::<std::io::Result<()>>(),
        ));
        cancel.cancel();

        tokio::time::timeout(SHUTDOWN_GRACE + Duration::from_secs(1), gateway)
            .await
            .expect("gateway should drain project tasks before the shutdown deadline")
            .expect("gateway task should not panic")
            .expect("gateway should shut down cleanly");
        assert!(data.join("openwebhmi-auth.sqlite").is_file());
        assert!(data.join("openwebhmi-audit.sqlite").is_file());
        assert!(alarm.is_file() && history.is_file());
        assert!(!data.join("openwebhmi-alarms.sqlite").exists());
        assert!(!data.join("openwebhmi-history.sqlite").exists());
    }

    #[tokio::test]
    async fn shutdown_token_sends_websocket_close_frame() {
        let tempdir = tempfile::tempdir().unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bind = listener.local_addr().unwrap();
        let shutdown = CancellationToken::new();
        let cancel = shutdown.clone();
        let args = test_args(tempdir.path(), bind);
        let databases = DatabasePaths::resolve(&args, tempdir.path()).unwrap();
        let secret = resolve_jwt_secret(args.jwt_secret.as_deref(), args.dev_insecure).unwrap();
        let auth = init_auth(&args, &databases, secret).unwrap();
        let mut tasks = JoinSet::new();
        let server_shutdown = shutdown.clone();
        let gateway = tokio::spawn(async move {
            let result = server::serve_with_project_store_driver_handles_auth_and_shutdown(
                listener,
                TagStore::new(),
                None,
                project::DriverHandles::new(),
                auth,
                server_shutdown,
                &mut tasks,
            )
            .await;
            drain_tasks(&mut tasks).await;
            result
        });

        let url = format!("ws://{bind}");
        let (mut ws, _) = connect_async(&url)
            .await
            .expect("websocket should connect to already-bound test listener");
        ws.send(Message::Text(
            serde_json::to_string(&openwebhmi_protocol::ClientMessage::Ping)
                .unwrap()
                .into(),
        ))
        .await
        .unwrap();
        assert!(matches!(
            ws.next().await,
            Some(Ok(Message::Text(text)))
                if matches!(
                    serde_json::from_str::<openwebhmi_protocol::ServerMessage>(&text),
                    Ok(openwebhmi_protocol::ServerMessage::Pong)
                )
        ));

        cancel.cancel();
        let close = tokio::time::timeout(Duration::from_secs(1), ws.next())
            .await
            .expect("websocket should receive shutdown close within 1s");
        assert!(matches!(
            close,
            Some(Ok(Message::Close(Some(frame))))
                if frame.code == CloseCode::Away
                    && frame.reason.as_str() == "gateway shutting down"
        ));

        tokio::time::timeout(SHUTDOWN_GRACE + Duration::from_secs(1), gateway)
            .await
            .expect("gateway task should stop after shutdown")
            .expect("gateway task should not panic")
            .expect("gateway should shut down cleanly");
    }

    fn test_args(root: &std::path::Path, bind: SocketAddr) -> Args {
        Args {
            legal: false,
            portable: false,
            bind,
            websocket_limits: server::WebSocketLimits::default(),
            backup_bind: None,
            observability_bind: None,
            backup_max_bytes: server::DEFAULT_BACKUP_MAX_BYTES,
            log_level: "off".to_string(),
            log_format: LogFormat::Human,
            project: None,
            python_release: None,
            python_live: false,
            machine_commands: None,
            project_store: None,
            data_dir: Some(root.to_owned()),
            auth_db: Some(root.join("auth.sqlite")),
            audit_db: Some(root.join("audit.sqlite")),
            alarm_db: None,
            history_db: None,
            history_retention_days: None,
            history_max_rows_per_tag: None,
            history_min_free_bytes: None,
            audit_retention_days: 90,
            jwt_secret: Some("test-secret".to_string()),
            audit_hmac_key: Some("shutdown-test-only-persistent-audit-key".into()),
            dev_insecure: false,
            admin_password: Some("admin-password".to_string()),
            tls_cert: None,
            tls_key: None,
        }
    }

    fn write_shutdown_project_fixture(root: &std::path::Path) -> PathBuf {
        let project_dir = root.join("shutdown-fixture");
        std::fs::create_dir_all(project_dir.join("alarms")).unwrap();
        std::fs::create_dir_all(project_dir.join("scripts")).unwrap();
        std::fs::write(
            project_dir.join("project.toml"),
            r#"
schema_version = 1
name = "shutdown-fixture"

[[drivers]]
id = "rockwell-1"
type = "rockwell"

[drivers.config]
host = "127.0.0.1"
slot = 0
connection_timeout_ms = 50
poll_rate_ms = 50

[[tags]]
path = "rockwell-1/Pressure"
driver = "rockwell-1"
address = "Pressure"

[tags.history]
rate_ms = 10
"#,
        )
        .unwrap();
        std::fs::write(
            project_dir.join("alarms/alarms.json"),
            r#"[{
  "id": "pressure-high",
  "label": "High pressure",
  "priority": 2,
  "tag_path": "rockwell-1/Pressure",
  "condition": { "kind": "high_limit", "threshold": 200.0 },
  "message": "Pressure high",
  "enabled": true,
  "require_ack": true
}]"#,
        )
        .unwrap();
        std::fs::write(
            project_dir.join("scripts/scripts.json"),
            r#"[{
  "id": "noop",
  "path": "scripts/noop.py",
  "enabled": true,
  "triggers": []
}]"#,
        )
        .unwrap();
        std::fs::write(project_dir.join("scripts/noop.py"), "# no-op\n").unwrap();
        project_dir.join("project.toml")
    }
}
