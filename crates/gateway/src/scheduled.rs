//! Private SQLite state for managed scheduled Python invocations.
use std::fs::{self, File};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, ensure};
use openwebhmi_project_store::types::MissedRun;
use openwebhmi_scripting::schedule::{Change, Journal, Outcome, SharedJournal};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use tokio::sync::Mutex;

#[derive(Debug)]
struct Store {
    database: Connection,
    _lock: File,
}

pub(super) async fn open(base: PathBuf, enabled: bool) -> anyhow::Result<Option<SharedJournal>> {
    tokio::task::spawn_blocking(move || {
        if !enabled && !base.join("schedule-history").try_exists()? {
            return Ok(None);
        }
        let journal: Box<dyn Journal> = Box::new(Store::open(&base)?);
        Ok(Some(Arc::new(Mutex::new(journal))))
    })
    .await?
}

impl Store {
    fn open(base: &Path) -> anyhow::Result<Self> {
        let project = base
            .file_name()
            .and_then(|name| name.to_str())
            .context("missing project id")?;
        let directory = base.join("schedule-history");
        if !directory.try_exists()? {
            let builder = &mut fs::DirBuilder::new();
            #[cfg(unix)]
            builder.mode(0o700);
            builder.create(&directory)?;
        }
        let metadata = directory.symlink_metadata()?;
        ensure!(metadata.is_dir(), "invalid schedule directory");
        #[cfg(unix)]
        ensure!(
            metadata.mode() & 0o077 == 0,
            "expected private schedule directory"
        );
        let lock = openwebhmi_scripting::storage_lock_file(&directory)?;
        lock.try_lock()
            .context("another scheduler owns this project")?;
        let path = directory.join("runs.sqlite3");
        if path.try_exists()? {
            let metadata = path.symlink_metadata()?;
            ensure!(metadata.is_file(), "invalid schedule journal");
            #[cfg(unix)]
            ensure!(metadata.nlink() == 1, "linked schedule journal");
        }
        let mut database = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        database.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;")?;
        let transaction = database.transaction()?;
        let version: u32 = transaction.query_row("PRAGMA application_id", [], |row| row.get(0))?;
        if version == 0 {
            let count: u32 =
                transaction
                    .query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))?;
            ensure!(count == 0, "unrelated schedule database");
            transaction.execute_batch("PRAGMA application_id=1331112001;
                CREATE TABLE project_identity(project TEXT NOT NULL) STRICT;
                CREATE TABLE schedules(script TEXT PRIMARY KEY, revision TEXT NOT NULL, identity TEXT NOT NULL,
                    period_ms INTEGER NOT NULL, retries INTEGER NOT NULL, retry_ms INTEGER NOT NULL,
                    due_ms INTEGER, attempt INTEGER NOT NULL, missed TEXT NOT NULL) STRICT;
                CREATE TABLE runs(id INTEGER PRIMARY KEY AUTOINCREMENT, script TEXT NOT NULL,
                    revision TEXT NOT NULL, identity TEXT NOT NULL, due_ms INTEGER NOT NULL,
                    attempt INTEGER NOT NULL, started_ms INTEGER NOT NULL, finished_ms INTEGER, state TEXT NOT NULL) STRICT;
                CREATE UNIQUE INDEX one_active ON runs(script) WHERE finished_ms IS NULL;")?;
            transaction.execute("INSERT INTO project_identity VALUES(?)", [project])?;
        }
        ensure!(
            version == 0 || version == 1331112001,
            "unknown schedule database"
        );
        let stored: String =
            transaction.query_row("SELECT project FROM project_identity", [], |row| row.get(0))?;
        ensure!(
            stored == project,
            "schedule database belongs to another project"
        );
        transaction.commit()?;
        Ok(Self {
            database,
            _lock: lock,
        })
    }

    fn transition(&mut self, revision: &str, change: Change, now: i64) -> anyhow::Result<u64> {
        let transaction = self.database.transaction()?;
        let mut delay = 0;
        if matches!(change, Change::Activate(_) | Change::Stop) {
            // The script may have committed external effects before losing its acknowledgement.
            transaction.execute(
                "UPDATE runs SET state='interrupted',finished_ms=? WHERE finished_ms IS NULL",
                [now],
            )?;
        }
        let trim = matches!(
            change,
            Change::Finish(..) | Change::Activate(_) | Change::Stop
        );
        match change {
            Change::Activate(jobs) => {
                transaction.execute("DELETE FROM schedules WHERE revision<>?", [revision])?;
                for (script, job) in jobs {
                    let period = i64::try_from(job.every_seconds)? * 1000;
                    let (retries, retry_ms) = job.retry.map_or((0, 0), |policy| {
                        (policy.max_retries, policy.delay_seconds * 1000)
                    });
                    let once = job.missed == Some(MissedRun::RunOnce);
                    let pending = transaction.query_row(
                        "SELECT due_ms,attempt FROM schedules WHERE script=? AND due_ms IS NOT NULL",
                        [&script],
                        |row| Ok((row.get::<_, i64>(0)?,row.get::<_, u32>(1)?)),
                    ).optional()?;
                    let (due, attempt) = match pending {
                        Some((due, attempt)) if due > now || once => (due, attempt),
                        _ => (now + period, 1),
                    };
                    transaction.execute(
                        "INSERT OR REPLACE INTO schedules VALUES(?,?,?,?,?,?,?,?,?)",
                        params![
                            script,
                            revision,
                            job.identity,
                            period,
                            retries,
                            i64::try_from(retry_ms)?,
                            due,
                            attempt,
                            if once { "run_once" } else { "skip" }
                        ],
                    )?;
                }
            }
            Change::Stop => {}
            Change::Delay(script) => {
                let due: i64 = transaction.query_row(
                    "SELECT due_ms FROM schedules WHERE script=? AND revision=?",
                    params![script, revision],
                    |row| row.get(0),
                )?;
                delay = due.saturating_sub(now).max(0) as u64;
            }
            Change::Begin(script) => {
                let inserted = transaction.execute(
                    "INSERT INTO runs(script,revision,identity,due_ms,attempt,started_ms,state)
                     SELECT script,revision,identity,due_ms,attempt,?,'running'
                     FROM schedules WHERE script=? AND revision=? AND due_ms IS NOT NULL",
                    params![now, script, revision],
                )?;
                ensure!(inserted == 1, "schedule is unavailable");
                transaction.execute("UPDATE schedules SET due_ms=NULL WHERE script=?", [script])?;
            }
            Change::Finish(script, outcome) => {
                let (state, failed) = match outcome {
                    Outcome::Complete => ("complete", false),
                    Outcome::Cancelled => ("cancelled", false),
                    Outcome::Failed => ("failed", true),
                    Outcome::Timeout => ("timeout", true),
                };
                let changed = transaction.execute(
                    "UPDATE runs SET state=?,finished_ms=? WHERE script=? AND revision=? AND finished_ms IS NULL",
                    params![state,now,script,revision],
                )?;
                ensure!(changed == 1, "missing active scheduled attempt");
                transaction.execute(
                    "UPDATE schedules SET
                    due_ms=?1+CASE WHEN ?2 AND attempt<=retries THEN retry_ms ELSE period_ms END,
                    attempt=CASE WHEN ?2 AND attempt<=retries THEN attempt+1 ELSE 1 END
                    WHERE script=?3 AND revision=?4",
                    params![now, failed, script, revision],
                )?;
            }
        }
        if trim {
            transaction.execute("DELETE FROM runs WHERE id IN
                (SELECT id FROM runs WHERE finished_ms IS NOT NULL ORDER BY id DESC LIMIT -1 OFFSET 500)",[])?;
        }
        transaction.commit()?;
        Ok(delay)
    }
}

impl Journal for Store {
    fn apply(&mut self, revision: &str, change: Change) -> anyhow::Result<u64> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_millis()
            .try_into()?;
        self.transition(revision, change, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openwebhmi_project_store::types::{RetryPolicy, ScheduledJob};

    fn activate(missed: MissedRun) -> Change {
        Change::Activate(vec![(
            "flow".into(),
            ScheduledJob {
                schema_version: 1,
                identity: "service".into(),
                every_seconds: 30,
                reads: vec![],
                missed: Some(missed),
                retry: Some(RetryPolicy {
                    max_retries: 1,
                    delay_seconds: 2,
                }),
            },
        )])
    }

    #[test]
    fn restart_coalesces_misses_but_never_replays_interrupted_work() -> anyhow::Result<()> {
        let base = tempfile::tempdir()?;
        let mut journal = Store::open(base.path())?;
        assert!(Store::open(base.path()).is_err());
        let delay = || Change::Delay("flow".into());
        journal.transition("a", activate(MissedRun::Skip), 1000)?;
        journal.transition("a", activate(MissedRun::Skip), 2000)?;
        assert_eq!(journal.transition("a", delay(), 2000)?, 29000);
        journal.transition("a", activate(MissedRun::Skip), 98000)?;
        assert_eq!(journal.transition("a", delay(), 98000)?, 30000);
        journal.transition("b", activate(MissedRun::RunOnce), 99000)?;
        assert_eq!(journal.transition("b", delay(), 99000)?, 30000);
        journal.transition("b", activate(MissedRun::RunOnce), 250000)?;
        assert_eq!(journal.transition("b", delay(), 250000)?, 0);
        journal.transition("b", Change::Begin("flow".into()), 250000)?;
        journal.transition(
            "b",
            Change::Finish("flow".into(), Outcome::Complete),
            250001,
        )?;
        assert_eq!(journal.transition("b", delay(), 250001)?, 30000);
        journal.transition("b", Change::Begin("flow".into()), 280001)?;
        drop(journal);
        let mut journal = Store::open(base.path())?;
        journal.transition("b", activate(MissedRun::RunOnce), 320000)?;
        assert_eq!(journal.transition("b", delay(), 320000)?, 30000);
        let interrupted: String =
            journal
                .database
                .query_row("SELECT state FROM runs WHERE id=2", [], |row| row.get(0))?;
        assert_eq!(interrupted, "interrupted");
        Ok(())
    }

    #[test]
    fn retention_preserves_active_runs_and_rejects_a_moved_journal() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let base = root.path().join("station");
        fs::create_dir(&base)?;
        let mut journal = Store::open(&base)?;
        journal.transition("a", activate(MissedRun::Skip), 0)?;
        journal.transition("a", Change::Begin("flow".into()), 30000)?;
        journal.database.execute_batch(
            "WITH RECURSIVE sequence(n) AS
            (VALUES(1) UNION ALL SELECT n+1 FROM sequence WHERE n<501)
            INSERT INTO runs(script,revision,identity,due_ms,attempt,started_ms,finished_ms,state)
            SELECT 'other','a','service',n,1,n,n,'complete' FROM sequence;
            INSERT INTO runs(script,revision,identity,due_ms,attempt,started_ms,state)
            VALUES('other','a','service',31000,1,31000,'running');",
        )?;
        journal.transition(
            "a",
            Change::Finish("other".into(), Outcome::Complete),
            31000,
        )?;
        let count: i64 = journal
            .database
            .query_row("SELECT count(*) FROM runs", [], |row| row.get(0))?;
        assert_eq!(count, 501);
        journal.transition("a", Change::Finish("flow".into(), Outcome::Complete), 32000)?;
        drop(journal);
        let moved = root.path().join("other");
        fs::rename(base, &moved)?;
        assert!(Store::open(&moved).is_err());
        Ok(())
    }

    #[test]
    fn retries_survive_reopen_and_reset_after_exhaustion_or_cancellation() -> anyhow::Result<()> {
        let base = tempfile::tempdir()?;
        let mut journal = Store::open(base.path())?;
        journal.transition("a", activate(MissedRun::Skip), 0)?;
        let begin = || Change::Begin("flow".into());
        let finish = |state| Change::Finish("flow".into(), state);
        let delay = || Change::Delay("flow".into());
        journal.transition("a", begin(), 30000)?;
        assert!(journal.transition("a", begin(), 30000).is_err());
        journal.transition("a", finish(Outcome::Timeout), 31000)?;
        drop(journal);
        let mut journal = Store::open(base.path())?;
        journal.transition("a", activate(MissedRun::Skip), 32000)?;
        assert_eq!(journal.transition("a", delay(), 32000)?, 1000);
        journal.transition("a", begin(), 33000)?;
        journal.transition("a", finish(Outcome::Failed), 34000)?;
        assert_eq!(journal.transition("a", delay(), 34000)?, 30000);
        journal.transition("a", begin(), 64000)?;
        journal.transition("a", finish(Outcome::Cancelled), 65000)?;
        assert_eq!(journal.transition("a", delay(), 65000)?, 30000);
        let attempts: String = journal.database.query_row(
            "SELECT group_concat(attempt ORDER BY id) FROM runs",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(attempts, "1,2,1");
        Ok(())
    }
}
