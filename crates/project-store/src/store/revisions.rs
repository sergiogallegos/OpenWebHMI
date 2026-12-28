//! Versioned screens and applications share one SQLite transaction and editor token.
use super::{
    ArtifactKind, ChangeAction, Ordering, ProjectChange, ProjectStore, View, now_epoch_seconds,
    validate_identifier,
};
use crate::{AlarmConditionConfig, AlarmConfig, Component, Project, TagConfig};
use anyhow::{Result, ensure};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::MutexGuard;

/// Operation for an existing project's view set.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RevisionAction {
    /// Return the current draft without activation.
    Review,
    /// Replace the draft with a complete view set.
    Stage,
    /// Drop the draft.
    Discard,
    /// Activate the reviewed draft.
    Publish,
    /// Swap with the prior published set.
    Rollback,
}

/// The editor token consists of both version and generation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RevisionState<T = Vec<View>> {
    /// Active project version.
    pub version: u64,
    /// Monotonic counter including unpublished changes.
    pub generation: u64,
    /// Private to authenticated authors.
    pub draft: Option<T>,
    /// Last published set retained for rollback.
    pub previous: Option<T>,
    /// SQLite owns the active revision.
    pub managed: bool,
}

/// Complete editable application over fixed gateway connections.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Application {
    /// Must match the selected gateway project.
    pub project_id: String,
    /// Application schema, currently 1.
    pub schema_version: u32,
    /// Polling period for an opted-in, read-only Modbus TCP monitor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modbus_poll_ms: Option<u64>,
    /// All configured tags in order, including historian policies.
    pub tags: Vec<TagConfig>,
    /// All configured alarms in order.
    pub alarms: Vec<AlarmConfig>,
    /// All operator views in order.
    pub views: Vec<View>,
}

// JSON clients serialize whole-valued floating thresholds as integers. Compare
// structure as well as values so serde defaults cannot mask a misspelled key.
fn exact_payload(input: &Value, canonical: &Value) -> bool {
    match (input, canonical) {
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(key, value)| {
                    right
                        .get(key)
                        .is_some_and(|other| exact_payload(value, other))
                })
        }
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(a, b)| exact_payload(a, b))
        }
        (Value::Number(left), Value::Number(right)) if right.is_f64() => {
            left.as_f64() == right.as_f64()
        }
        _ => input == canonical,
    }
}

impl Application {
    fn parse(input: Value) -> Result<Self> {
        let candidate: Self = serde_json::from_value(input.clone())?;
        ensure!(
            exact_payload(&input, &serde_json::to_value(&candidate)?),
            "Unexpected or missing application fields. Start from the current snapshot"
        );
        Ok(candidate)
    }

    fn current(project: &Project) -> Self {
        Self {
            project_id: project.id.clone(),
            schema_version: project.schema_version,
            modbus_poll_ms: match project.drivers.as_slice() {
                [driver]
                    if driver.driver_type == "modbus" && driver.config["monitor_only"] == true =>
                {
                    driver.config["poll_rate_ms"].as_u64()
                }
                _ => None,
            },
            tags: project.tags.clone(),
            alarms: project.alarms.clone(),
            views: project.views.clone(),
        }
    }

    fn validate(&self, project: &Project, store: &ProjectStore) -> Result<()> {
        ensure!(
            self.project_id == project.id && self.schema_version == 1,
            "Wrong project or schema"
        );
        ensure!(
            serde_json::to_vec(self)?.len() <= 1024 * 1024,
            "Application exceeds 1 MiB"
        );
        validate_set(&project.views, &self.views)?;
        ensure!(
            self.tags.len() == project.tags.len() && self.alarms.len() == project.alarms.len(),
            "Expected complete tag and alarm sets"
        );
        let monitor = store
            .monitor
            .as_ref()
            .filter(|policy| policy.project_id == project.id);
        match (monitor, self.modbus_poll_ms) {
            (Some(_), Some(50..=60000)) | (None, None) => {}
            _ => anyhow::bail!(
                "Only configured Modbus input monitors accept polling periods of 50–60000 ms"
            ),
        }
        let mut addresses = HashSet::new();
        let mut paths = HashSet::new();
        for (before, after) in project.tags.iter().zip(&self.tags) {
            ensure!(
                paths.insert(&after.path)
                    && before.path == after.path
                    && before.driver == after.driver,
                "Tag routing must stay unchanged"
            );
            if let Some(policy) = monitor {
                ensure!(
                    addresses.insert(&after.address)
                        && policy
                            .groups
                            .get(&before.address)
                            .is_some_and(|group| Some(group) == policy.groups.get(&after.address)),
                    "Modbus input must be unique and match the original unit, area, width and type"
                );
            } else {
                ensure!(
                    before.address == after.address,
                    "Tag routing must stay unchanged"
                );
            }
            if let Some(history) = &after.history {
                ensure!(
                    history.rate_ms != Some(0)
                        && history
                            .deadband
                            .is_none_or(|value| value.is_finite() && value >= 0.0),
                    "Invalid historian settings"
                );
            }
        }
        for (before, after) in project.alarms.iter().zip(&self.alarms) {
            let mut expected = before.clone();
            match (&before.condition, &after.condition) {
                (
                    AlarmConditionConfig::HighLimit { .. },
                    AlarmConditionConfig::HighLimit { threshold },
                )
                | (
                    AlarmConditionConfig::LowLimit { .. },
                    AlarmConditionConfig::LowLimit { threshold },
                ) if threshold.is_finite() => expected.condition = after.condition.clone(),
                _ => {}
            }
            ensure!(
                &expected == after,
                "Only numeric high and low limits may change"
            );
        }
        Ok(())
    }
}

// Existing SQLite slots contain bare view arrays. An application is always an object.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Revision {
    Screens(Vec<View>),
    Application(Application),
}

impl Revision {
    pub(super) fn screens(self) -> Vec<View> {
        match self {
            Self::Screens(views) => views,
            Self::Application(application) => application.views,
        }
    }
    fn application(self) -> Option<Application> {
        match self {
            Self::Screens(_) => None,
            Self::Application(application) => Some(application),
        }
    }
    fn validate(&self, project: &Project, store: &ProjectStore) -> Result<()> {
        match self {
            Self::Screens(views) => validate_set(&project.views, views),
            Self::Application(candidate) => {
                Application::current(project).validate(project, store)?;
                candidate.validate(project, store)
            }
        }
    }
}

enum Edit {
    Screens(Option<Vec<View>>),
    DraftScreens(Option<Vec<View>>),
    Application(Option<Application>),
}

#[derive(Serialize, Deserialize, Default)]
struct Slots {
    generation: u64,
    draft: Option<Revision>,
    previous: Option<Revision>,
    published: Option<Revision>,
}

impl Slots {
    fn read(connection: &rusqlite::Connection, id: &str) -> Result<Self> {
        let body: Option<String> = connection
            .query_row(
                "SELECT slots FROM view_revisions_v1 WHERE project_id=?1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        match body {
            Some(text) => Ok(serde_json::from_str(&text)?),
            None => Ok(Self::default()),
        }
    }
}

impl ProjectStore {
    pub(super) fn writer(&self) -> Result<MutexGuard<'_, ()>> {
        self.inner
            .writer
            .lock()
            .map_err(|_| anyhow::anyhow!("project writer lock poisoned"))
    }

    pub(super) fn legacy_writer(&self, id: &str) -> Result<MutexGuard<'_, ()>> {
        ensure!(!self.pinned, "Prepared releases are read-only");
        let guard = self.writer()?;
        ensure!(
            !self
                .monitor
                .as_ref()
                .is_some_and(|policy| policy.project_id == id),
            "Use application revisions for a running input monitor"
        );
        let slots = Slots::read(&*self.lock_conn()?, id)?;
        ensure!(
            slots.published.is_none() && slots.draft.is_none(),
            "Revision-controlled project: review the draft or published screens before editing"
        );
        Ok(guard)
    }

    pub(super) fn active_revision(&self, id: &str) -> Result<Option<Revision>> {
        Ok(Slots::read(&*self.lock_conn()?, id)?.published)
    }

    /// Sample the active project under the revision guard so publication cannot
    /// race the observation. The callback must not re-enter the project store.
    pub fn observe_revision<T>(
        &self,
        id: &str,
        sample: impl FnOnce(Project, u64) -> T,
    ) -> Result<T> {
        let _guard = self.writer()?;
        let project = self.load_unlocked(id)?;
        let generation = Slots::read(&*self.lock_conn()?, id)?.generation;
        Ok(sample(project, generation))
    }

    /// Apply an authorized change on the gateway's single shared store.
    /// The caller authenticates the actor and requires administration for activation.
    pub fn revise(
        &self,
        id: &str,
        actor: &str,
        action: RevisionAction,
        version: u64,
        generation: u64,
        views: Option<Vec<View>>,
    ) -> Result<RevisionState> {
        let (version, slots) =
            self.transition(id, actor, action, version, generation, Edit::Screens(views))?;
        Ok(RevisionState {
            version,
            generation: slots.generation,
            draft: slots.draft.map(Revision::screens),
            previous: slots.previous.map(Revision::screens),
            managed: slots.published.is_some(),
        })
    }

    /// Review or stage screens without exposing rollback content or scripted projects.
    /// The gateway must authorize the actor for this project.
    pub fn revise_draft(
        &self,
        id: &str,
        actor: &str,
        action: RevisionAction,
        version: u64,
        generation: u64,
        views: Option<Vec<View>>,
    ) -> Result<RevisionState> {
        ensure!(
            matches!(action, RevisionAction::Review | RevisionAction::Stage),
            "permission denied"
        );
        let (version, slots) = self.transition(
            id,
            actor,
            action,
            version,
            generation,
            Edit::DraftScreens(views),
        )?;
        Ok(RevisionState {
            version,
            generation: slots.generation,
            draft: slots.draft.map(Revision::screens),
            previous: None,
            managed: slots.published.is_some(),
        })
    }

    /// Stage or activate a complete application. The gateway must authorize the actor.
    pub fn deploy(
        &self,
        id: &str,
        actor: &str,
        action: RevisionAction,
        version: u64,
        generation: u64,
        application: Option<serde_json::Value>,
    ) -> Result<RevisionState<Application>> {
        let candidate = application.map(Application::parse).transpose()?;
        let (version, slots) = self.transition(
            id,
            actor,
            action,
            version,
            generation,
            Edit::Application(candidate),
        )?;
        Ok(RevisionState {
            version,
            generation: slots.generation,
            draft: slots.draft.and_then(Revision::application),
            previous: slots.previous.and_then(Revision::application),
            managed: matches!(slots.published, Some(Revision::Application(_))),
        })
    }

    fn transition(
        &self,
        id: &str,
        actor: &str,
        action: RevisionAction,
        version: u64,
        generation: u64,
        edit: Edit,
    ) -> Result<(u64, Slots)> {
        ensure!(!self.pinned, "Prepared releases are read-only");
        let _guard = self.writer()?;
        let project = self.load_unlocked(id)?;
        if matches!(edit, Edit::DraftScreens(_)) {
            ensure!(
                project.scripts.is_empty() && project.schema_version == 1,
                "permission denied"
            );
        }
        let mut connection = self.lock_conn()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut slots = Slots::read(&transaction, id)?;
        let mut active = project.version;
        let deploying = matches!(edit, Edit::Application(_));
        let candidate = match edit {
            Edit::Screens(views) | Edit::DraftScreens(views) => {
                ensure!(
                    !matches!(slots.draft, Some(Revision::Application(_)))
                        && !matches!(slots.published, Some(Revision::Application(_))),
                    "Review the complete application with project.deploy"
                );
                views.map(Revision::Screens)
            }
            Edit::Application(application) => {
                ensure!(
                    !matches!(slots.draft, Some(Revision::Screens(_))),
                    "Resolve the screen draft first"
                );
                if action == RevisionAction::Rollback {
                    ensure!(
                        matches!(slots.previous, Some(Revision::Application(_))),
                        "No application rollback available"
                    );
                }
                application.map(Revision::Application)
            }
        };
        if deploying
            && action == RevisionAction::Review
            && let Some(value) = &candidate
        {
            ensure!(
                project.scripts.is_empty(),
                "Scripted projects require environment preparation"
            );
            ensure!(
                version == active && generation == slots.generation,
                "Revision conflict. Review again"
            );
            value.validate(&project, self)?;
        } else {
            ensure!(
                (action == RevisionAction::Stage) == candidate.is_some(),
                "Expected a complete candidate only for stage or application preflight"
            );
        }
        let activate = matches!(action, RevisionAction::Publish | RevisionAction::Rollback);
        if action != RevisionAction::Review {
            // File-only projects have no index entry until the first successful mutation.
            transaction.execute(
                "INSERT OR IGNORE INTO projects(id,version,last_modified) VALUES(?1,0,?2)",
                params![id, now_epoch_seconds()],
            )?;
            let stored: i64 =
                transaction.query_row("SELECT version FROM projects WHERE id=?1", [id], |row| {
                    row.get(0)
                })?;
            ensure!(
                active == u64::try_from(stored)?
                    && version == active
                    && generation == slots.generation,
                "Revision conflict. Reload and review version {stored}, generation {}",
                slots.generation
            );
            ensure!(
                project.scripts.is_empty(),
                "Scripted projects require environment preparation"
            );
            match action {
                RevisionAction::Stage => {
                    if let Some(value) = &candidate {
                        value.validate(&project, self)?;
                    }
                    slots.draft = candidate;
                }
                RevisionAction::Discard => ensure!(slots.draft.take().is_some(), "No draft"),
                RevisionAction::Publish | RevisionAction::Rollback => {
                    let next = if action == RevisionAction::Publish {
                        slots.draft.take()
                    } else {
                        ensure!(
                            slots.draft.is_none(),
                            "Discard or publish the draft before rollback"
                        );
                        slots.previous.take()
                    }
                    .ok_or_else(|| anyhow::anyhow!("No revision available for this operation"))?;
                    next.validate(&project, self)?;
                    slots.previous = Some(if deploying {
                        Revision::Application(Application::current(&project))
                    } else {
                        Revision::Screens(project.views.clone())
                    });
                    slots.published = Some(next);
                    active = active
                        .checked_add(1)
                        .ok_or_else(|| anyhow::anyhow!("Version exhausted"))?;
                    transaction.execute(
                        "UPDATE projects SET version=?1,last_modified=?2 WHERE id=?3",
                        params![i64::try_from(active)?, now_epoch_seconds(), id],
                    )?;
                }
                RevisionAction::Review => {}
            }
            slots.generation = slots
                .generation
                .checked_add(1)
                .ok_or_else(|| anyhow::anyhow!("Generation exhausted"))?;
            transaction.execute(
                "INSERT OR REPLACE INTO view_revisions_v1(project_id,slots) VALUES(?1,?2)",
                params![id, serde_json::to_string(&slots)?],
            )?;
            let operation = if deploying {
                format!("Application{action:?}")
            } else {
                format!("{action:?}")
            };
            transaction.execute(
                "INSERT INTO view_journal_v1(project_id,generation,version,actor,action,created)
                    VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    id,
                    i64::try_from(slots.generation)?,
                    i64::try_from(active)?,
                    actor,
                    operation,
                    now_epoch_seconds()
                ],
            )?;
        }
        transaction.commit()?;
        drop(connection);
        if activate {
            self.inner.artifact_revision.fetch_add(1, Ordering::Release);
            if let Some(Revision::Application(application)) = &slots.published {
                for (artifact, changed) in [
                    (ArtifactKind::Alarms, application.alarms != project.alarms),
                    (
                        ArtifactKind::Tags,
                        application.tags != project.tags
                            || application.modbus_poll_ms.is_some_and(|rate| {
                                project
                                    .drivers
                                    .first()
                                    .is_none_or(|driver| driver.config["poll_rate_ms"] != rate)
                            }),
                    ),
                ] {
                    if changed {
                        self.broadcast(ProjectChange {
                            project_id: id.to_owned(),
                            version: active,
                            artifact,
                            action: ChangeAction::Updated,
                        });
                    }
                }
            }
            for view in &project.views {
                self.broadcast(ProjectChange {
                    project_id: id.to_owned(),
                    version: active,
                    artifact: ArtifactKind::View {
                        id: view.id.clone(),
                    },
                    action: ChangeAction::Updated,
                });
            }
        }
        Ok((active, slots))
    }
}

fn validate_set(current: &[View], candidate: &[View]) -> Result<()> {
    ensure!(
        !current.is_empty() && current.len() == candidate.len() && current.len() <= 128,
        "Expected every existing view in project order (1–128)"
    );
    for set in [current, candidate] {
        ensure!(
            serde_json::to_vec(set)?.len() <= 512 * 1024,
            "View set exceeds 512 KiB"
        );
    }
    let mut ids = HashSet::new();
    for (before, after) in current.iter().zip(candidate) {
        validate_identifier("view", &after.id)?;
        ensure!(
            ids.insert(&after.id)
                && before.id == after.id
                && before.schema_version == 1
                && after.schema_version == 1
                && before.allowed_roles == after.allowed_roles
                && !before.title.trim().is_empty()
                && !after.title.trim().is_empty(),
            "Invalid view, schema, order or role change"
        );
        validate_node(&before.root, &after.root, &mut HashSet::new())?;
    }
    Ok(())
}

// Restrict v1 to presentation edits so a release cannot redirect a control or binding.
fn validate_node<'a>(
    before: &Component,
    after: &'a Component,
    ids: &mut HashSet<&'a str>,
) -> Result<()> {
    ensure!(
        !after.id.trim().is_empty()
            && ids.insert(&after.id)
            && after.id == before.id
            && !after.kind.is_empty()
            && after.kind == before.kind
            && after.bindings == before.bindings
            && after.children.len() == before.children.len(),
        "Component identity, structure and bindings must stay unchanged"
    );
    if before.props != after.props {
        let mut expected = before.props.clone();
        ensure!(
            after.kind == "Label"
                && before.props["text"].is_string()
                && after.props["text"].is_string(),
            "Only static Label text can change"
        );
        expected["text"] = after.props["text"].clone();
        ensure!(
            after.props == expected && !after.bindings.iter().any(|binding| binding.prop == "text"),
            "Only static Label text can change"
        );
    }
    for (left, right) in before.children.iter().zip(&after.children) {
        validate_node(left, right, ids)?;
    }
    Ok(())
}
