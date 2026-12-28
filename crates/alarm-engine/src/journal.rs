//! SQLite alarm transition journal.

use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::ensure;
use rusqlite::{Connection, MAIN_DB, OptionalExtension, TransactionBehavior, params};

use crate::types::{AlarmDefinition, AlarmEvent, AlarmState, AlarmTransition};

/// SQLite-backed alarm journal.
#[derive(Clone)]
pub struct AlarmJournal {
    conn: Arc<Mutex<Connection>>,
}

impl AlarmJournal {
    /// Open a journal database and create schema if needed.
    pub fn open(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let mut conn = Connection::open(path)?;
        init_schema(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Open an in-memory journal.
    pub fn memory() -> anyhow::Result<Self> {
        let mut conn = Connection::open_in_memory()?;
        init_schema(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Commit the occurrence and its optional journal transition together.
    pub(crate) fn commit_event(
        &self,
        event: &AlarmEvent,
        from: Option<AlarmState>,
        definition: &AlarmDefinition,
        project_id: &str,
    ) -> anyhow::Result<()> {
        ensure!(
            !event.occurrence_id.is_empty()
                && event.alarm_id == definition.id
                && event.tag_path == definition.tag_path
                && event.activated_at_ms.is_some(),
            "invalid alarm occurrence"
        );
        if definition.require_ack && event.state == AlarmState::Cleared {
            ensure!(
                event.acknowledged_at_ms.is_some(),
                "unacknowledged alarm cannot close"
            );
        }
        let encoded = serde_json::to_string(event)?;
        let config = serde_json::to_string(definition)?;
        let mut conn = self.lock()?;
        // Serialize the read and state check across independent SQLite connections.
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if from == Some(AlarmState::Clear) {
            ensure!(
                event.state == AlarmState::Active
                    && event.cleared_at_ms.is_none()
                    && event.acknowledged_at_ms.is_none(),
                "invalid alarm activation"
            );
            tx.execute(
                "INSERT INTO alarm_occurrences (project_id, occurrence_id, alarm_id, definition, event, terminal)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0)",
                params![project_id, event.occurrence_id, event.alarm_id, config, encoded],
            )?;
        } else {
            let prior: Option<String> = tx
                .query_row(
                    "SELECT event FROM alarm_occurrences
                 WHERE project_id=?1 AND occurrence_id=?2 AND definition=?3 AND terminal=0",
                    params![project_id, event.occurrence_id, config],
                    |row| row.get(0),
                )
                .optional()?;
            let previous: AlarmEvent = serde_json::from_str(
                &prior.ok_or_else(|| anyhow::anyhow!("unknown or closed alarm occurrence"))?,
            )?;
            // Restart marks live values stale in memory only. The first healthy
            // reading may exactly match the durable snapshot.
            if from.is_none() && previous == *event {
                return Ok(());
            }
            check_change(&previous, event, from)?;
            tx.execute(
                "UPDATE alarm_occurrences SET event=?3, terminal=?4
                 WHERE project_id=?1 AND occurrence_id=?2",
                params![
                    project_id,
                    event.occurrence_id,
                    encoded,
                    event.state == AlarmState::Cleared
                ],
            )?;
        }
        if let Some(from) = from {
            // A later automatic clear retains the original operator on the
            // occurrence, but the operator did not perform that transition.
            let acknowledged = from == AlarmState::Active && event.acknowledged_at_ms.is_some();
            tx.execute(
                "INSERT INTO alarm_journal (project_id, occurrence_id, alarm_id, ts_ms, from_state, to_state, who, note)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![project_id, event.occurrence_id, event.alarm_id,
                    millis_to_i64(event.transitioned_at_ms), from.as_str(), event.state.as_str(),
                    event.who.as_deref().filter(|_| acknowledged), event.note.as_deref().filter(|_| acknowledged)],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Load active and normalized unacknowledged occurrences in activation order.
    pub(crate) fn open_events(
        &self,
        definition: &AlarmDefinition,
        project_id: &str,
    ) -> anyhow::Result<Vec<AlarmEvent>> {
        let conn = self.lock()?;
        let mut statement = conn.prepare(
            "SELECT event FROM alarm_occurrences
             WHERE project_id=?1 AND alarm_id=?2 AND definition=?3 AND terminal=0
             ORDER BY rowid",
        )?;
        let rows = statement.query_map(
            params![
                project_id,
                definition.id,
                serde_json::to_string(definition)?
            ],
            |row| row.get::<_, String>(0),
        )?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    /// Write one transition.
    pub fn write_transition(&self, transition: &AlarmTransition) -> anyhow::Result<()> {
        self.lock()?.execute(
            "INSERT INTO alarm_journal (alarm_id, ts_ms, from_state, to_state, who, note)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                transition.alarm_id,
                millis_to_i64(transition.ts_ms),
                transition.from_state.as_str(),
                transition.to_state.as_str(),
                transition.who,
                transition.note,
            ],
        )?;
        Ok(())
    }

    /// Read transitions for one alarm across all projects, including legacy rows.
    pub fn read_alarm(&self, alarm_id: &str) -> anyhow::Result<Vec<JournalEntry>> {
        self.read_transitions(alarm_id, None)
    }

    /// Read transitions for a single project. Legacy rows belong to the empty scope.
    pub fn read_alarm_for_project(
        &self,
        alarm_id: &str,
        project_id: &str,
    ) -> anyhow::Result<Vec<JournalEntry>> {
        self.read_transitions(alarm_id, Some(project_id))
    }

    fn read_transitions(
        &self,
        alarm_id: &str,
        project_id: Option<&str>,
    ) -> anyhow::Result<Vec<JournalEntry>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT alarm_id, ts_ms, from_state, to_state, who, note, occurrence_id
             FROM alarm_journal
             WHERE alarm_id = ?1 AND (?2 IS NULL OR project_id = ?2)
             ORDER BY ts_ms ASC, rowid ASC",
        )?;
        let rows = stmt.query_map(params![alarm_id, project_id], |row| {
            Ok(JournalEntry {
                alarm_id: row.get(0)?,
                ts_ms: row.get::<_, i64>(1)? as u64,
                from_state: parse_state(row.get::<_, String>(2)?.as_str())?,
                to_state: parse_state(row.get::<_, String>(3)?.as_str())?,
                who: row.get(4)?,
                note: row.get(5)?,
                occurrence_id: row.get(6)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Snapshot the live SQLite database to `path` using SQLite's online backup API.
    pub fn backup_to_path(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        self.lock()?.backup(MAIN_DB, path, None)?;
        Ok(())
    }

    /// Replace this alarm journal database from `path` using SQLite's online restore API.
    pub fn restore_from_path(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let mut conn = self.lock()?;
        conn.restore(
            MAIN_DB,
            path,
            Option::<fn(rusqlite::backup::Progress)>::None,
        )?;
        init_schema(&mut conn)
    }

    /// Append transitions from another alarm journal database.
    pub fn merge_from_path(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let mut conn = self.lock()?;
        conn.execute(
            "ATTACH DATABASE ?1 AS source_alarm",
            [path.as_ref().to_string_lossy().as_ref()],
        )?;
        let result = (|| -> anyhow::Result<()> {
            let tx = conn.transaction()?;
            if tx
                .prepare("SELECT * FROM source_alarm.alarm_journal LIMIT 0")?
                .column_names()
                .contains(&"occurrence_id")
            {
                // Import history only. A merge cannot change the live state of
                // the receiving gateway or revive an outstanding remote alarm.
                tx.execute_batch(
                    "INSERT INTO alarm_journal (project_id, occurrence_id, alarm_id, ts_ms, from_state, to_state, who, note)
                     SELECT project_id, occurrence_id, alarm_id, ts_ms, from_state, to_state, who, note
                     FROM source_alarm.alarm_journal AS source
                     WHERE NOT EXISTS (SELECT 1 FROM main.alarm_occurrences AS local
                        WHERE local.project_id = source.project_id AND local.occurrence_id = source.occurrence_id AND local.terminal = 0)
                     ON CONFLICT DO NOTHING;
                     INSERT INTO alarm_occurrences(project_id, occurrence_id, alarm_id, definition, event, terminal)
                     SELECT project_id, occurrence_id, alarm_id, definition, event, 1
                     FROM source_alarm.alarm_occurrences WHERE true ON CONFLICT DO NOTHING;"
                )?;
            } else {
                tx.execute_batch(
                    "INSERT INTO alarm_journal (alarm_id, ts_ms, from_state, to_state, who, note)
                     SELECT alarm_id, ts_ms, from_state, to_state, who, note
                     FROM source_alarm.alarm_journal;",
                )?;
            }
            tx.commit()?;
            Ok(())
        })();
        let detached = conn.execute_batch("DETACH DATABASE source_alarm;");
        result?;
        detached?;
        Ok(())
    }

    fn lock(&self) -> anyhow::Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| anyhow::anyhow!("alarm journal sqlite lock poisoned"))
    }
}

/// Persisted alarm transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalEntry {
    /// Durable episode identity. Absent for historical definition-only records.
    pub occurrence_id: Option<String>,
    /// Alarm id.
    pub alarm_id: String,
    /// Transition timestamp.
    pub ts_ms: u64,
    /// Previous state.
    pub from_state: AlarmState,
    /// New state.
    pub to_state: AlarmState,
    /// Actor.
    pub who: Option<String>,
    /// Note.
    pub note: Option<String>,
}

fn check_change(
    previous: &AlarmEvent,
    event: &AlarmEvent,
    from: Option<AlarmState>,
) -> anyhow::Result<()> {
    let valid = match (from, event.state) {
        (None, state) => {
            state == previous.state
                && previous.transitioned_at_ms == event.transitioned_at_ms
                && previous.acknowledged_at_ms == event.acknowledged_at_ms
                && previous.who == event.who
                && previous.note == event.note
                && (state == AlarmState::Active || event.cleared_at_ms.is_none())
        }
        (Some(AlarmState::Active), AlarmState::Acked) => {
            event.acknowledged_at_ms.is_some() && event.cleared_at_ms.is_none()
        }
        (Some(AlarmState::Active), AlarmState::Cleared) => event.cleared_at_ms.is_some(),
        (Some(AlarmState::Acked), AlarmState::Cleared) => {
            event.cleared_at_ms.is_some()
                && previous.acknowledged_at_ms == event.acknowledged_at_ms
                && previous.who == event.who
                && previous.note == event.note
        }
        _ => false,
    };
    ensure!(
        valid
            && from.is_none_or(|state| state == previous.state)
            && previous.activated_at_ms == event.activated_at_ms
            && (previous.cleared_at_ms.is_none() || previous.cleared_at_ms == event.cleared_at_ms),
        "stale or duplicate alarm transition"
    );
    Ok(())
}

fn init_schema(conn: &mut Connection) -> anyhow::Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS alarm_journal (
            alarm_id TEXT NOT NULL,
            ts_ms INTEGER NOT NULL,
            from_state TEXT NOT NULL,
            to_state TEXT NOT NULL,
            who TEXT,
            note TEXT,
            occurrence_id TEXT,
            project_id TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX IF NOT EXISTS idx_alarm_journal_alarm_ts
            ON alarm_journal(alarm_id, ts_ms);",
    )?;
    if !tx
        .prepare("SELECT * FROM alarm_journal LIMIT 0")?
        .column_names()
        .contains(&"occurrence_id")
    {
        tx.execute_batch(
            "ALTER TABLE alarm_journal ADD COLUMN occurrence_id TEXT;
             ALTER TABLE alarm_journal ADD COLUMN project_id TEXT NOT NULL DEFAULT '';",
        )?;
    }
    tx.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_alarm_journal_occurrence_transition
            ON alarm_journal(project_id, occurrence_id, to_state) WHERE occurrence_id IS NOT NULL;
         CREATE TABLE IF NOT EXISTS alarm_occurrences (
            project_id TEXT NOT NULL,
            occurrence_id TEXT NOT NULL,
            alarm_id TEXT NOT NULL,
            definition TEXT NOT NULL,
            event TEXT NOT NULL,
            terminal INTEGER NOT NULL,
            PRIMARY KEY(project_id, occurrence_id)
         );
         CREATE INDEX IF NOT EXISTS idx_alarm_occurrences_open
            ON alarm_occurrences(project_id, alarm_id) WHERE terminal = 0;
         CREATE UNIQUE INDEX IF NOT EXISTS idx_alarm_occurrences_current
            ON alarm_occurrences(project_id, alarm_id, definition)
            WHERE terminal=0 AND json_extract(event, '$.cleared_at_ms') IS NULL;",
    )?;
    tx.commit()?;
    Ok(())
}

fn millis_to_i64(value: u64) -> i64 {
    value.min(i64::MAX as u64) as i64
}

fn parse_state(value: &str) -> Result<AlarmState, rusqlite::Error> {
    match value {
        "clear" => Ok(AlarmState::Clear),
        "active" => Ok(AlarmState::Active),
        "acked" => Ok(AlarmState::Acked),
        "cleared" => Ok(AlarmState::Cleared),
        _ => Err(rusqlite::Error::InvalidColumnType(
            0,
            "state".to_string(),
            rusqlite::types::Type::Text,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::AlarmCondition;
    use openwebhmi_protocol::{Quality, TagValue};

    fn fixture() -> (AlarmDefinition, AlarmEvent) {
        let definition = AlarmDefinition {
            id: "level".into(),
            label: "Level".into(),
            priority: 1,
            tag_path: "tank/full".into(),
            condition: AlarmCondition::Digital { active_when: true },
            message: "Full".into(),
            enabled: true,
            require_ack: true,
        };
        let event = AlarmEvent {
            occurrence_id: "first".into(),
            alarm_id: definition.id.clone(),
            label: definition.label.clone(),
            priority: definition.priority,
            tag_path: definition.tag_path.clone(),
            message: definition.message.clone(),
            value: TagValue::Bool(true),
            quality: Quality::Good,
            state: AlarmState::Active,
            activated_at_ms: Some(10),
            transitioned_at_ms: 10,
            acknowledged_at_ms: None,
            cleared_at_ms: None,
            who: None,
            note: None,
        };
        (definition, event)
    }

    #[test]
    fn identical_refresh_after_restart_is_a_noop_but_duplicate_activation_is_rejected() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("alarms.sqlite");
        let (definition, event) = fixture();
        AlarmJournal::open(&path)
            .unwrap()
            .commit_event(&event, Some(AlarmState::Clear), &definition, "")
            .unwrap();
        let reopened = AlarmJournal::open(&path).unwrap();
        reopened
            .commit_event(&event, None, &definition, "")
            .unwrap();
        assert!(
            reopened
                .commit_event(&event, Some(AlarmState::Clear), &definition, "")
                .is_err()
        );
        assert_eq!(reopened.read_alarm("level").unwrap().len(), 1);
        assert_eq!(reopened.open_events(&definition, "").unwrap(), [event]);
    }

    #[test]
    fn normalization_survives_restore_and_history_merge_never_reopens_an_alarm() {
        let folder = tempfile::tempdir().unwrap();
        let backup = folder.path().join("backup.sqlite");
        let source = AlarmJournal::memory().unwrap();
        let (definition, mut first) = fixture();
        source
            .commit_event(&first, Some(AlarmState::Clear), &definition, "north")
            .unwrap();
        let mut second = first.clone();
        second.occurrence_id = "second".into();
        assert!(
            source
                .commit_event(&second, Some(AlarmState::Clear), &definition, "north")
                .is_err()
        );
        first.cleared_at_ms = Some(11);
        first.value = TagValue::Bool(false);
        source
            .commit_event(&first, None, &definition, "north")
            .unwrap();
        source
            .commit_event(&second, Some(AlarmState::Clear), &definition, "north")
            .unwrap();
        source.backup_to_path(&backup).unwrap();
        let restored = AlarmJournal::memory().unwrap();
        restored.restore_from_path(&backup).unwrap();
        assert_eq!(
            restored.open_events(&definition, "north").unwrap(),
            [first.clone(), second.clone()]
        );
        assert!(
            restored
                .open_events(&definition, "south")
                .unwrap()
                .is_empty()
        );
        let mut edited = definition.clone();
        edited.require_ack = false;
        assert!(restored.open_events(&edited, "north").unwrap().is_empty());
        assert!(
            restored
                .commit_event(&first, None, &edited, "north")
                .is_err()
        );

        first.state = AlarmState::Cleared;
        first.acknowledged_at_ms = Some(13);
        first.transitioned_at_ms = 13;
        first.who = Some("operator".into());
        first.note = Some("observed".into());
        restored
            .commit_event(&first, Some(AlarmState::Active), &definition, "north")
            .unwrap();
        assert!(
            restored
                .commit_event(&first, Some(AlarmState::Active), &definition, "north")
                .is_err()
        );
        assert_eq!(
            restored.open_events(&definition, "north").unwrap(),
            [second]
        );
        let rows = restored.read_alarm_for_project("level", "north").unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2].occurrence_id, Some(first.occurrence_id));
        assert_eq!(rows[2].who, first.who);
        assert_eq!(rows[2].note, first.note);
        assert!(
            restored
                .read_alarm_for_project("level", "south")
                .unwrap()
                .is_empty()
        );

        let merged = AlarmJournal::memory().unwrap();
        merged.merge_from_path(&backup).unwrap();
        merged.merge_from_path(&backup).unwrap();
        assert_eq!(merged.read_alarm("level").unwrap().len(), 2);
        assert!(merged.open_events(&definition, "north").unwrap().is_empty());
    }

    #[test]
    fn failed_journal_write_rolls_back_snapshot_and_ack_is_committed_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("alarms.sqlite");
        let journal = AlarmJournal::open(&path).unwrap();
        let competitor = AlarmJournal::open(&path).unwrap();
        let (definition, mut event) = fixture();
        journal
            .commit_event(&event, Some(AlarmState::Clear), &definition, "")
            .unwrap();
        let active = event.clone();
        event.state = AlarmState::Acked;
        event.acknowledged_at_ms = Some(12);
        event.transitioned_at_ms = 12;
        event.who = Some("alex".into());
        event.note = Some("seen".into());
        journal
            .lock()
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER deny BEFORE INSERT ON alarm_journal
             BEGIN SELECT RAISE(ABORT, 'journal unavailable'); END;",
            )
            .unwrap();
        assert!(
            journal
                .commit_event(&event, Some(AlarmState::Active), &definition, "")
                .is_err()
        );
        assert_eq!(competitor.open_events(&definition, "").unwrap(), [active]);
        journal
            .lock()
            .unwrap()
            .execute_batch("DROP TRIGGER deny")
            .unwrap();
        journal
            .commit_event(&event, Some(AlarmState::Active), &definition, "")
            .unwrap();
        assert!(
            competitor
                .commit_event(&event, Some(AlarmState::Active), &definition, "")
                .is_err()
        );
        event.state = AlarmState::Cleared;
        event.cleared_at_ms = Some(15);
        event.transitioned_at_ms = 15;
        journal
            .commit_event(&event, Some(AlarmState::Acked), &definition, "")
            .unwrap();
        let rows = competitor.read_alarm("level").unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].who, event.who);
        assert_eq!(rows[2].who, None);
        assert_eq!(rows[2].note, None);
        let persisted: String = competitor
            .lock()
            .unwrap()
            .query_row(
                "SELECT event FROM alarm_occurrences WHERE terminal=1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<AlarmEvent>(&persisted).unwrap(),
            event
        );
    }

    #[test]
    fn legacy_database_opens_and_restores_without_inventing_occurrence_ids() {
        let folder = tempfile::tempdir().unwrap();
        let legacy = folder.path().join("legacy.sqlite");
        Connection::open(&legacy)
            .unwrap()
            .execute_batch(
                "CREATE TABLE alarm_journal (
                alarm_id TEXT NOT NULL, ts_ms INTEGER NOT NULL,
                from_state TEXT NOT NULL, to_state TEXT NOT NULL, who TEXT, note TEXT
             );
             INSERT INTO alarm_journal VALUES ('level', 10, 'clear', 'active', NULL, NULL);",
            )
            .unwrap();
        let restored = AlarmJournal::memory().unwrap();
        restored.restore_from_path(&legacy).unwrap();
        let merged = AlarmJournal::memory().unwrap();
        merged.merge_from_path(&legacy).unwrap();
        for journal in [restored, merged, AlarmJournal::open(&legacy).unwrap()] {
            let conn = journal.lock().unwrap();
            let count: u32 = conn
                .query_row(
                    "SELECT COUNT(*) FROM alarm_journal WHERE alarm_id='level'
                 AND occurrence_id IS NULL AND project_id=''",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 1);
        }
    }
}
