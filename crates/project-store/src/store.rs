//! Project store filesystem and SQLite index implementation.

pub mod revisions;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, bail};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use self::revisions::Revision;
use crate::types::{
    AlarmConfig, Project, ProjectMetaFile, ProjectSummary, ScriptConfig, ScriptTriggerConfig,
    TagConfig, Theme, View,
};
use crate::version::{ChangeAction, ProjectChange};

const CHANGE_CAPACITY: usize = 1024;
static NEXT_TEMPORARY_FILE: AtomicU64 = AtomicU64::new(0);

/// Project artifact selector.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ArtifactKind {
    /// Project metadata.
    ProjectMeta,
    /// View by id.
    View {
        /// View id.
        id: String,
    },
    /// Tag definition set.
    Tags,
    /// Alarm definition set.
    Alarms,
    /// Project-level theme singleton.
    Theme,
    /// Script by id.
    Script {
        /// Script id.
        id: String,
    },
    /// Raw Python source for a registered script.
    ScriptSource {
        /// Script id.
        id: String,
    },
}

impl ArtifactKind {
    /// Check the identifier on artifacts selected by ID.
    pub fn validate_identifier(&self) -> anyhow::Result<()> {
        match self {
            Self::View { id } | Self::Script { id } | Self::ScriptSource { id } => {
                validate_identifier("artifact", id)
            }
            Self::ProjectMeta | Self::Tags | Self::Alarms | Self::Theme => Ok(()),
        }
    }
}

/// Persistent project store.
#[derive(Clone)]
pub struct ProjectStore {
    inner: Arc<StoreInner>,
    monitor: Option<Arc<InputMonitor>>,
    pinned: bool,
}

struct InputMonitor {
    project_id: String,
    groups: HashMap<String, usize>,
}

struct StoreInner {
    root: PathBuf,
    conn: Mutex<Connection>,
    writer: Mutex<()>,
    changes: broadcast::Sender<ProjectChange>,
    artifact_revision: AtomicU64,
}

impl ProjectStore {
    /// Open or create a project store rooted at `root`.
    pub fn open(root: impl AsRef<Path>) -> anyhow::Result<Self> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(&root).with_context(|| format!("failed to create {:?}", root))?;
        let root = root
            .canonicalize()
            .with_context(|| format!("failed to resolve store root {root:?}"))?;
        let db_path = root.join("_index.sqlite");
        let conn = Connection::open(&db_path)
            .with_context(|| format!("failed to open sqlite index {:?}", db_path))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                version INTEGER NOT NULL,
                last_modified INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS view_revisions_v1(project_id TEXT PRIMARY KEY,slots TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS view_journal_v1(project_id TEXT,generation INTEGER,version INTEGER,actor TEXT,action TEXT,created INTEGER,PRIMARY KEY(project_id,generation));",
        )?;
        let (changes, _) = broadcast::channel(CHANGE_CAPACITY);
        Ok(Self {
            monitor: None,
            pinned: false,
            inner: Arc::new(StoreInner {
                root,
                conn: Mutex::new(conn),
                writer: Mutex::new(()),
                changes,
                artifact_revision: AtomicU64::new(0),
            }),
        })
    }

    /// Freeze the gateway's view of a verified release before sharing it with clients.
    pub fn pin_release(mut self) -> Self {
        self.pinned = true;
        self
    }

    /// Bind this gateway store to the read-only input groups validated at startup.
    /// Only addresses within one group can exchange destinations.
    pub fn with_input_monitor(
        mut self,
        project_id: String,
        groups: HashMap<String, usize>,
    ) -> Self {
        self.monitor = Some(Arc::new(InputMonitor { project_id, groups }));
        self
    }

    /// Check that the open metadata index is still accessible without listing projects.
    pub fn check_readable(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.inner.writer.is_poisoned() && self.inner.root.join("_index.sqlite").is_file(),
            "project store unavailable"
        );
        self.lock_conn()?
            .query_row("SELECT EXISTS(SELECT 1 FROM projects)", [], |_| Ok(()))?;
        Ok(())
    }

    /// List projects known to the SQLite metadata index.
    pub fn list(&self) -> anyhow::Result<Vec<ProjectSummary>> {
        let conn = self.lock_conn()?;
        let mut stmt =
            conn.prepare("SELECT id, version, last_modified FROM projects ORDER BY id ASC")?;
        let rows = stmt.query_map([], |row| {
            Ok(ProjectSummary {
                id: row.get(0)?,
                version: row.get::<_, i64>(1)? as u64,
                last_modified: row.get(2)?,
            })
        })?;

        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Check that an identifier can be used to select a project directory.
    pub fn validate_project_id(project_id: &str) -> anyhow::Result<()> {
        validate_identifier("project", project_id)
    }

    /// Process-local revision that changes whenever stored artifacts may have changed.
    pub fn artifact_revision(&self) -> u64 {
        self.inner.artifact_revision.load(Ordering::Acquire)
    }

    /// Load a full project.
    pub fn load(&self, project_id: &str) -> anyhow::Result<Project> {
        let _guard = self.writer()?;
        self.load_unlocked(project_id)
    }

    fn load_unlocked(&self, project_id: &str) -> anyhow::Result<Project> {
        let project_dir = self.project_dir(project_id)?;
        let meta_path = self.checked_path(project_dir.join("project.toml"))?;
        let meta_text = fs::read_to_string(&meta_path)
            .with_context(|| format!("failed to read {:?}", meta_path))?;
        let meta: ProjectMetaFile = toml::from_str(&meta_text)
            .with_context(|| format!("failed to parse {:?}", meta_path))?;

        let mut drivers = meta
            .drivers
            .into_iter()
            .map(|driver| driver.into_driver_config())
            .collect::<anyhow::Result<Vec<_>>>()?;

        let mut tags = read_tags_file(self.checked_path(project_dir.join("tags/tags.json"))?)?;
        tags.extend(meta.tags);
        let mut alarms =
            read_alarms_file(self.checked_path(project_dir.join("alarms/alarms.json"))?)?;
        let theme = read_theme_file(self.checked_path(project_dir.join("theme/theme.json"))?)?;
        let scripts = self.read_scripts(&project_dir)?;

        let mut views = Vec::new();
        let views_dir = self.checked_path(project_dir.join("views"))?;
        if let Some(active) = self.active_revision(project_id)? {
            match active {
                Revision::Screens(current) => views = current,
                Revision::Application(application) => {
                    if let Some(rate) = application.modbus_poll_ms {
                        let [driver] = drivers.as_mut_slice() else {
                            bail!("Expected one deployed monitor")
                        };
                        anyhow::ensure!(
                            driver.driver_type == "modbus" && driver.config["monitor_only"] == true,
                            "Deployed input monitor requires monitor_only"
                        );
                        driver.config["poll_rate_ms"] = rate.into();
                    }
                    tags = application.tags;
                    alarms = application.alarms;
                    views = application.views;
                }
            }
        } else if views_dir.exists() {
            for entry in fs::read_dir(&views_dir)? {
                let path = entry?.path();
                if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
                    let path = self.checked_path(path)?;
                    let view = serde_json::from_str::<View>(&fs::read_to_string(&path)?)?;
                    views.push(view);
                }
            }
            views.sort_by(|a, b| a.id.cmp(&b.id));
        }

        let version = self.version(project_id)?.unwrap_or(0);
        let mut project = Project {
            id: project_id.to_string(),
            schema_version: meta.schema_version,
            name: meta.name,
            version,
            drivers,
            tags,
            alarms,
            theme,
            scripts,
            views,
        };
        validate_project(&project)?;
        for script in &mut project.scripts {
            let source_path = self.checked_script_path(&project_dir, &script.path)?;
            script.path = source_path
                .into_os_string()
                .into_string()
                .map_err(|_| anyhow::anyhow!("script '{}' source path is not UTF-8", script.id))?;
        }
        Ok(project)
    }

    /// Save a single artifact and return the new project version.
    pub fn save_artifact(
        &self,
        project_id: &str,
        kind: ArtifactKind,
        body: serde_json::Value,
    ) -> anyhow::Result<u64> {
        self.save_with_receipt(project_id, kind, body, |_| {})
    }

    /// Queue the writer's acknowledgement before notifying subscribers.
    /// The callback runs under the write lock and must not re-enter the store or block.
    pub fn save_with_receipt(
        &self,
        project_id: &str,
        kind: ArtifactKind,
        body: serde_json::Value,
        receipt: impl FnOnce(u64),
    ) -> anyhow::Result<u64> {
        let _guard = self.legacy_writer(project_id)?;
        self.save_unlocked(project_id, kind, body, receipt)
    }

    /// Replace a single editable view under the writer lock. No base permits creation only.
    /// The receipt runs before broadcasting and must not re-enter the store.
    pub fn save_view_with_receipt(
        &self,
        project_id: &str,
        base: Option<&View>,
        view: &View,
        receipt: impl FnOnce(u64),
    ) -> anyhow::Result<u64> {
        let _guard = self.legacy_writer(project_id)?;
        let kind = ArtifactKind::View {
            id: view.id.clone(),
        };
        let path = self.artifact_path(project_id, &kind)?;
        let current: Option<View> = match fs::read(path) {
            Ok(bytes) => {
                let mut raw: serde_json::Value = serde_json::from_slice(&bytes)?;
                let saved: View = serde_json::from_value(raw.clone())?;
                if let Some(fields) = raw.as_object_mut()
                    && fields
                        .get("allowedRoles")
                        .is_some_and(serde_json::Value::is_null)
                {
                    fields.remove("allowedRoles");
                }
                if !retains_source(&raw, &serde_json::to_value(&saved)?) {
                    bail!(
                        "Screen contains unsupported fields. Preserve the source and review it outside Designer."
                    );
                }
                Some(saved)
            }
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        let matches = match (current.as_ref(), base) {
            (None, None) => true,
            (Some(saved), Some(original)) if original.id == view.id => {
                saved == original || comparable_view(saved)? == comparable_view(original)?
            }
            _ => false,
        };
        if !matches {
            bail!("Screen changed. Compare the current screen before saving.");
        }
        self.save_unlocked(project_id, kind, serde_json::to_value(view)?, receipt)
    }

    fn save_unlocked(
        &self,
        project_id: &str,
        kind: ArtifactKind,
        body: serde_json::Value,
        receipt: impl FnOnce(u64),
    ) -> anyhow::Result<u64> {
        let path = self.artifact_path(project_id, &kind)?;
        let project_dir = self.project_dir(project_id)?;
        let layout = ["views", "tags", "alarms", "scripts", "assets"]
            .into_iter()
            .map(|child| self.checked_path(project_dir.join(child)))
            .collect::<anyhow::Result<Vec<_>>>()?;
        for directory in layout {
            fs::create_dir_all(directory)?;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let existed = path.exists();
        let bytes = match &kind {
            ArtifactKind::ProjectMeta => serde_json_to_toml(&body)?.into_bytes(),
            ArtifactKind::ScriptSource { .. }
                if body.get("base_source").is_some() || body.get("next_source").is_some() =>
            {
                // Never include the legacy "source" field in conditional writes.
                // Older gateways must reject the request instead of ignoring its guard.
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Edit {
                    base_source: String,
                    next_source: String,
                }
                let edit: Edit = serde_json::from_value(body)?;
                if !existed || fs::read(&path)? != edit.base_source.as_bytes() {
                    bail!("Script source changed. Review the current source before saving.");
                }
                edit.next_source.into_bytes()
            }
            ArtifactKind::ScriptSource { .. } => body
                .get("source")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("ScriptSource body requires string field 'source'"))?
                .as_bytes()
                .to_vec(),
            _ => serde_json::to_vec_pretty(&body)?,
        };
        let write = self.atomic_write(&path, &bytes);
        self.inner.artifact_revision.fetch_add(1, Ordering::Release);
        write?;
        let version = self.bump_version(project_id)?;
        receipt(version);
        let action = if existed {
            ChangeAction::Updated
        } else {
            ChangeAction::Created
        };
        self.broadcast(ProjectChange {
            project_id: project_id.to_string(),
            version,
            artifact: kind,
            action,
        });
        Ok(version)
    }

    /// Read a single artifact.
    pub fn read_artifact(
        &self,
        project_id: &str,
        kind: ArtifactKind,
    ) -> anyhow::Result<Option<serde_json::Value>> {
        let _guard = self.writer()?;
        let path = self.artifact_path(project_id, &kind)?;
        let revision = self.active_revision(project_id)?;
        if let Some(Revision::Application(application)) = &revision {
            match kind {
                ArtifactKind::Tags => return Ok(Some(serde_json::to_value(&application.tags)?)),
                ArtifactKind::Alarms => {
                    return Ok(Some(serde_json::to_value(&application.alarms)?));
                }
                _ => {}
            }
        }
        let poll_rate = match &revision {
            Some(Revision::Application(application)) => application.modbus_poll_ms,
            _ => None,
        };
        let deployed = matches!(revision, Some(Revision::Application(_)));
        if let ArtifactKind::View { id } = &kind
            && let Some(views) = revision.map(Revision::screens)
        {
            return views
                .into_iter()
                .find(|view| view.id == *id)
                .map(serde_json::to_value)
                .transpose()
                .map_err(Into::into);
        }
        if !path.exists() {
            return Ok(None);
        }
        let text = fs::read_to_string(&path)?;
        match kind {
            ArtifactKind::ProjectMeta => {
                let mut value: toml::Value = toml::from_str(&text)?;
                // Managed tags export together in tags.json, including formerly inline entries.
                if deployed && let Some(table) = value.as_table_mut() {
                    table.remove("tags");
                    if let Some(rate) = poll_rate {
                        let config = table
                            .get_mut("drivers")
                            .and_then(|drivers| drivers.get_mut(0))
                            .and_then(|driver| driver.get_mut("config"))
                            .and_then(toml::Value::as_table_mut)
                            .context("Missing monitor configuration")?;
                        config.insert(
                            "poll_rate_ms".into(),
                            toml::Value::Integer(i64::try_from(rate)?),
                        );
                    }
                }
                Ok(Some(serde_json::to_value(value)?))
            }
            ArtifactKind::ScriptSource { .. } => Ok(Some(serde_json::json!({ "source": text }))),
            _ => Ok(Some(serde_json::from_str(&text)?)),
        }
    }

    /// Delete a single artifact.
    pub fn delete_artifact(&self, project_id: &str, kind: ArtifactKind) -> anyhow::Result<()> {
        let _guard = self.legacy_writer(project_id)?;
        let path = self.artifact_path(project_id, &kind)?;
        if path.exists() {
            let removal = fs::remove_file(&path);
            self.inner.artifact_revision.fetch_add(1, Ordering::Release);
            removal?;
            let version = self.bump_version(project_id)?;
            self.broadcast(ProjectChange {
                project_id: project_id.to_string(),
                version,
                artifact: kind,
                action: ChangeAction::Deleted,
            });
        }
        Ok(())
    }

    /// Delete all on-disk artifacts and index metadata for a project.
    pub fn delete_project(&self, project_id: &str) -> anyhow::Result<()> {
        let _guard = self.legacy_writer(project_id)?;
        let project_dir = self.project_dir(project_id)?;
        if project_dir.exists() {
            let removal = fs::remove_dir_all(project_dir);
            self.inner.artifact_revision.fetch_add(1, Ordering::Release);
            removal?;
        }
        self.lock_conn()?
            .execute("DELETE FROM projects WHERE id = ?1", params![project_id])?;
        Ok(())
    }

    /// Subscribe to change events for a project, or all projects when `None`.
    pub fn subscribe_changes(
        &self,
        _project_id: Option<&str>,
    ) -> broadcast::Receiver<ProjectChange> {
        self.inner.changes.subscribe()
    }

    fn artifact_path(&self, project_id: &str, kind: &ArtifactKind) -> anyhow::Result<PathBuf> {
        kind.validate_identifier()?;
        let dir = self.project_dir(project_id)?;
        let path = match kind {
            ArtifactKind::ProjectMeta => dir.join("project.toml"),
            ArtifactKind::View { id } => dir.join("views").join(format!("{id}.json")),
            ArtifactKind::Tags => dir.join("tags/tags.json"),
            ArtifactKind::Alarms => dir.join("alarms/alarms.json"),
            ArtifactKind::Theme => dir.join("theme/theme.json"),
            ArtifactKind::Script { id } => dir.join("scripts").join(format!("{id}.json")),
            ArtifactKind::ScriptSource { id } => return self.script_source_path(project_id, id),
        };
        self.checked_path(path)
    }

    fn script_source_path(&self, project_id: &str, script_id: &str) -> anyhow::Result<PathBuf> {
        let project = self.load_unlocked(project_id)?;
        let script = project
            .scripts
            .iter()
            .find(|script| script.id == script_id)
            .ok_or_else(|| anyhow::anyhow!("script '{script_id}' is not registered"))?;
        Ok(PathBuf::from(&script.path))
    }

    fn checked_script_path(&self, project_dir: &Path, path: &str) -> anyhow::Result<PathBuf> {
        let parts = path.split(['/', '\\']).collect::<Vec<_>>();
        let relative = parts.strip_prefix(&["scripts"]).unwrap_or(&parts);
        if relative.is_empty()
            || relative.iter().any(|component| {
                component.is_empty()
                    || component.contains([':', '\0'])
                    || component.ends_with(['.', ' '])
                    || (cfg!(windows) && is_windows_device_name(component))
            })
        {
            bail!("invalid script path {path:?}: expected a relative path under scripts");
        }

        let relative = relative.iter().collect::<PathBuf>();
        let project_dir = self.resolve_path(project_dir)?;
        let scripts_dir = resolve_confined(&project_dir, Path::new("scripts"))?;
        resolve_confined(&scripts_dir, &relative)?;
        Ok(scripts_dir.join(relative))
    }

    fn project_dir(&self, project_id: &str) -> anyhow::Result<PathBuf> {
        Self::validate_project_id(project_id)?;
        self.checked_path(self.inner.root.join(project_id))
    }

    fn checked_path(&self, path: PathBuf) -> anyhow::Result<PathBuf> {
        self.resolve_path(&path)?;
        Ok(path)
    }

    fn resolve_path(&self, path: &Path) -> anyhow::Result<PathBuf> {
        let root = &self.inner.root;
        resolve_confined(root, path.strip_prefix(root)?)
    }

    fn read_scripts(&self, project_dir: &Path) -> anyhow::Result<Vec<ScriptConfig>> {
        let scripts_dir = self.checked_path(project_dir.join("scripts"))?;
        let manifest_path = self.checked_path(scripts_dir.join("scripts.json"))?;
        let mut scripts = if manifest_path.exists() {
            let value =
                serde_json::from_str::<serde_json::Value>(&fs::read_to_string(manifest_path)?)?;
            let scripts_value = if value.is_array() {
                value
            } else {
                value
                    .get("scripts")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!([]))
            };
            serde_json::from_value::<Vec<ScriptConfig>>(scripts_value)?
        } else {
            Vec::new()
        };
        if scripts_dir.exists() {
            for entry in fs::read_dir(&scripts_dir)? {
                let path = entry?.path();
                if path.file_name().and_then(|name| name.to_str()) != Some("scripts.json")
                    && path.extension().and_then(|ext| ext.to_str()) == Some("json")
                {
                    let path = self.checked_path(path)?;
                    let script = serde_json::from_str::<ScriptConfig>(&fs::read_to_string(path)?)?;
                    if let Some(existing) = scripts.iter_mut().find(|item| item.id == script.id) {
                        *existing = script;
                    } else {
                        scripts.push(script);
                    }
                }
            }
        }
        scripts.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(scripts)
    }

    fn atomic_write(&self, path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
        let parent = self.resolve_path(path.parent().context("artifact path has no parent")?)?;
        let (temporary, mut file) = loop {
            let nonce = NEXT_TEMPORARY_FILE.fetch_add(1, Ordering::Relaxed);
            let name = format!(".openwebhmi-{}-{nonce}.tmp", std::process::id());
            // Script source paths can have arbitrary extensions, including .tmp.
            if path
                .file_name()
                .is_some_and(|target| target.eq_ignore_ascii_case(&name))
            {
                continue;
            }
            let candidate = parent.join(name);
            // A reused process ID can still have staging files from an interrupted save.
            match fs::File::create_new(&candidate) {
                Ok(file) => break (candidate, file),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(error).with_context(|| format!("failed to stage {path:?}"));
                }
            }
        };
        let result = (|| {
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, path)
        })();
        if let Err(error) = result {
            let _ = fs::remove_file(&temporary);
            return Err(error).with_context(|| format!("failed to replace {path:?}"));
        }

        // The rename has committed. Some Unix filesystems reject directory sync,
        // and Windows has no portable directory flush through std.
        #[cfg(unix)]
        if let Ok(directory) = fs::File::open(parent) {
            let _ = directory.sync_all();
        }
        Ok(())
    }

    fn version(&self, project_id: &str) -> anyhow::Result<Option<u64>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare("SELECT version FROM projects WHERE id = ?1")?;
        let mut rows = stmt.query(params![project_id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get::<_, i64>(0)? as u64))
        } else {
            Ok(None)
        }
    }

    fn bump_version(&self, project_id: &str) -> anyhow::Result<u64> {
        let now = now_epoch_seconds();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO projects (id, version, last_modified)
             VALUES (?1, 1, ?2)
             ON CONFLICT(id) DO UPDATE SET
                version = version + 1,
                last_modified = excluded.last_modified",
            params![project_id, now],
        )?;
        let version: i64 = conn.query_row(
            "SELECT version FROM projects WHERE id = ?1",
            params![project_id],
            |row| row.get(0),
        )?;
        Ok(version as u64)
    }

    fn lock_conn(&self) -> anyhow::Result<std::sync::MutexGuard<'_, Connection>> {
        self.inner
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("project-store sqlite lock poisoned"))
    }

    fn broadcast(&self, change: ProjectChange) {
        let _ = self.inner.changes.send(change);
    }
}

/// Validate a project according to schema v1 rules.
pub fn validate_project(project: &Project) -> anyhow::Result<()> {
    if project.schema_version != 1 {
        bail!(
            "unsupported project schema_version {}; expected 1",
            project.schema_version
        );
    }
    let mut driver_ids = HashSet::new();
    for driver in &project.drivers {
        if driver.id.trim().is_empty() {
            bail!("driver id cannot be empty");
        }
        if !project.scripts.is_empty() && (driver.id == "mem" || driver.id.starts_with("mem/")) {
            bail!(
                "driver '{}' conflicts with the mem/ namespace reserved for script memory tags",
                driver.id
            );
        }
        if !driver_ids.insert(driver.id.clone()) {
            bail!("duplicate driver id '{}'", driver.id);
        }
    }
    for tag in &project.tags {
        if !driver_ids.contains(&tag.driver) {
            bail!(
                "tag '{}' references unknown driver '{}'",
                tag.path,
                tag.driver
            );
        }
        let prefix = format!("{}/", tag.driver);
        if !tag.path.starts_with(&prefix) {
            bail!("tag path '{}' must start with '{}'", tag.path, prefix);
        }
    }
    let tag_paths = project
        .tags
        .iter()
        .map(|tag| tag.path.as_str())
        .collect::<HashSet<_>>();
    let mut alarm_ids = HashSet::new();
    for alarm in &project.alarms {
        if alarm.id.trim().is_empty() {
            bail!("alarm id cannot be empty");
        }
        if !alarm_ids.insert(alarm.id.clone()) {
            bail!("duplicate alarm id '{}'", alarm.id);
        }
        if !tag_paths.contains(alarm.tag_path.as_str()) {
            bail!(
                "alarm '{}' references unknown tag '{}'",
                alarm.id,
                alarm.tag_path
            );
        }
        if !(1..=5).contains(&alarm.priority) {
            bail!("alarm '{}' priority must be between 1 and 5", alarm.id);
        }
    }
    let mut job_count = 0;
    let mut script_ids = HashSet::new();
    for script in &project.scripts {
        if script.id.trim().is_empty() {
            bail!("script id cannot be empty");
        }
        if !script_ids.insert(script.id.clone()) {
            bail!("duplicate script id '{}'", script.id);
        }
        if script.path.trim().is_empty() {
            bail!("script '{}' path cannot be empty", script.id);
        }
        for trigger in &script.triggers {
            if let ScriptTriggerConfig::ScheduledJob(job) = trigger {
                job_count += 1;
                if job_count > 8
                    || script.triggers.len() != 1
                    || job.schema_version != 1
                    || !(1..=86400).contains(&job.every_seconds)
                    || job.retry.as_ref().is_some_and(|retry| {
                        !(1..=3).contains(&retry.max_retries)
                            || !(1..=300).contains(&retry.delay_seconds)
                    })
                    || !matches!(script.handler_timeout_ms, Some(100..=60000))
                    || !(1..=64).contains(&job.identity.len())
                    || !job
                        .identity
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
                    || job.reads.len() > 32
                    || job.reads.iter().collect::<HashSet<_>>().len() != job.reads.len()
                    || job
                        .reads
                        .iter()
                        .any(|path| !tag_paths.contains(path.as_str()))
                {
                    bail!("invalid scheduled job '{}' or unknown read path", script.id);
                }
            }
            if let ScriptTriggerConfig::OnTagChange { path } = trigger
                && !tag_paths.contains(path.as_str())
            {
                bail!("script '{}' references unknown tag '{}'", script.id, path);
            }
        }
    }
    Ok(())
}

// Loading a typed screen can add defaults, but must not erase an extension.
fn retains_source(raw: &serde_json::Value, typed: &serde_json::Value) -> bool {
    match (raw, typed) {
        (serde_json::Value::Object(source), serde_json::Value::Object(fields)) => {
            source.iter().all(|(key, value)| {
                fields
                    .get(key)
                    .is_some_and(|field| retains_source(value, field))
            })
        }
        (serde_json::Value::Array(source), serde_json::Value::Array(items)) => {
            source.len() == items.len()
                && source
                    .iter()
                    .zip(items)
                    .all(|(left, right)| retains_source(left, right))
        }
        _ => raw == typed,
    }
}

fn comparable_view(view: &View) -> anyhow::Result<serde_json::Value> {
    // Browser JSON drops the decimal point for integral floats. Limit conversion
    // to exact JS integers so large adjacent counters never compare as equal.
    fn normalize(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Array(items) => items.iter_mut().for_each(normalize),
            serde_json::Value::Object(fields) => fields.values_mut().for_each(normalize),
            serde_json::Value::Number(number) if number.is_f64() => {
                if let Some(float) = number.as_f64()
                    && float.fract() == 0.0
                    && float.abs() < 9_007_199_254_740_992.0
                {
                    *number = (float as i64).into();
                }
            }
            _ => {}
        }
    }
    let mut value = serde_json::to_value(view)?;
    normalize(&mut value);
    Ok(value)
}

fn validate_identifier(kind: &str, id: &str) -> anyhow::Result<()> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        || (cfg!(windows) && is_windows_device_name(id))
    {
        bail!(
            "invalid {kind} identifier {id:?}: use 1–128 ASCII letters, digits, hyphens or underscores and avoid reserved device names"
        );
    }
    Ok(())
}

fn is_windows_device_name(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

fn resolve_confined(root: &Path, relative: &Path) -> anyhow::Result<PathBuf> {
    let mut resolved = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            bail!("invalid relative store path {relative:?}");
        };
        resolved.push(name);
        // A new artifact may have missing parents, but existing components can redirect the path.
        match fs::symlink_metadata(&resolved) {
            Ok(_) => {
                resolved = resolved
                    .canonicalize()
                    .with_context(|| format!("failed to resolve store path {resolved:?}"))?;
                if resolved == root || !resolved.starts_with(root) {
                    bail!("store path {relative:?} resolves outside {root:?}");
                }
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => return Err(err).with_context(|| format!("failed to inspect {resolved:?}")),
        }
    }
    Ok(resolved)
}

fn read_tags_file(path: PathBuf) -> anyhow::Result<Vec<TagConfig>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let value = serde_json::from_str::<serde_json::Value>(&fs::read_to_string(path)?)?;
    if value.is_array() {
        return Ok(serde_json::from_value(value)?);
    }
    Ok(serde_json::from_value(
        value
            .get("tags")
            .cloned()
            .unwrap_or_else(|| serde_json::json!([])),
    )?)
}

fn read_alarms_file(path: PathBuf) -> anyhow::Result<Vec<AlarmConfig>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let value = serde_json::from_str::<serde_json::Value>(&fs::read_to_string(path)?)?;
    if value.is_array() {
        return Ok(serde_json::from_value(value)?);
    }
    Ok(serde_json::from_value(
        value
            .get("alarms")
            .cloned()
            .unwrap_or_else(|| serde_json::json!([])),
    )?)
}

fn read_theme_file(path: PathBuf) -> anyhow::Result<Option<Theme>> {
    if !path.exists() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(&fs::read_to_string(path)?)?))
}

fn serde_json_to_toml(body: &serde_json::Value) -> anyhow::Result<String> {
    let value = toml::Value::try_from(body.clone())?;
    Ok(toml::to_string_pretty(&value)?)
}

fn now_epoch_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}
