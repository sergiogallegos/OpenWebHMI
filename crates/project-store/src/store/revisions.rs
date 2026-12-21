//! Versioned presentation changes. One SQLite commit switches every view together.
use super::{
    ArtifactKind, ChangeAction, Ordering, ProjectChange, ProjectStore, View, now_epoch_seconds,
    validate_identifier,
};
use crate::Component;
use anyhow::{Result, ensure};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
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
pub struct RevisionState {
    /// Active project version.
    pub version: u64,
    /// Monotonic counter including unpublished changes.
    pub generation: u64,
    /// Private to authenticated authors.
    pub draft: Option<Vec<View>>,
    /// Last published set retained for rollback.
    pub previous: Option<Vec<View>>,
    /// SQLite owns the active views.
    pub managed: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct Slots {
    generation: u64,
    draft: Option<Vec<View>>,
    previous: Option<Vec<View>>,
    published: Option<Vec<View>>,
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
        let guard = self.writer()?;
        let slots = Slots::read(&*self.lock_conn()?, id)?;
        ensure!(
            slots.published.is_none() && slots.draft.is_none(),
            "Revision-controlled project: review the draft or published screens before editing"
        );
        Ok(guard)
    }

    pub(super) fn active_views(&self, id: &str) -> Result<Option<Vec<View>>> {
        Ok(Slots::read(&*self.lock_conn()?, id)?.published)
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
        let _guard = self.writer()?;
        let project = self.load_unlocked(id)?;
        let mut connection = self.lock_conn()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut slots = Slots::read(&transaction, id)?;
        let mut active = project.version;
        ensure!(
            (action == RevisionAction::Stage) == views.is_some(),
            "Only stage accepts a full view set"
        );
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
                    if let Some(candidate) = &views {
                        validate_set(&project.views, candidate)?;
                    }
                    slots.draft = views;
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
                    validate_set(&project.views, &next)?;
                    slots.previous = Some(project.views.clone());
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
            transaction.execute("INSERT INTO view_journal_v1(project_id,generation,version,actor,action,created) VALUES(?1,?2,?3,?4,?5,?6)",params![id,i64::try_from(slots.generation)?,i64::try_from(active)?,actor,format!("{action:?}"),now_epoch_seconds()])?;
        }
        transaction.commit()?;
        drop(connection);
        if activate {
            self.inner.artifact_revision.fetch_add(1, Ordering::Release);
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
        Ok(RevisionState {
            version: active,
            generation: slots.generation,
            draft: slots.draft,
            previous: slots.previous,
            managed: slots.published.is_some(),
        })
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
