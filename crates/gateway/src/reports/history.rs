//! Per-project journal of private on-demand runs. Only the gateway writes these records.
use std::fs::{self, File};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

use anyhow::{Context, ensure};
use openwebhmi_protocol::{JobOrigin, ReportJob, ReportState};
use rusqlite::{Connection, OpenFlags, params};
use tracing::error;

#[derive(Clone)]
pub(super) struct History(Arc<Mutex<Journal>>);

struct Journal {
    connection: Connection,
    // A second gateway must never mark the first gateway's running jobs interrupted.
    _lock: File,
}

fn finish(job: &mut ReportJob, name: String, revision: String) {
    job.origin = Some(JobOrigin {
        name,
        revision,
        finished_at: super::now(),
    });
}

impl History {
    pub(super) async fn open(base: PathBuf) -> anyhow::Result<Self> {
        tokio::task::spawn_blocking(move || Self::initialize(&base)).await?
    }

    fn initialize(base: &Path) -> anyhow::Result<Self> {
        let project = base
            .file_name()
            .and_then(|name| name.to_str())
            .context("missing project id")?;
        let directory = base.join("job-history");
        if !directory.try_exists()? {
            let builder = &mut fs::DirBuilder::new();
            #[cfg(unix)]
            builder.mode(0o700);
            builder.create(&directory)?;
        }
        let metadata = directory.symlink_metadata()?;
        ensure!(metadata.is_dir(), "invalid job history directory");
        #[cfg(unix)]
        ensure!(metadata.mode() & 0o077 == 0, "expected private job history");
        let lock = openwebhmi_scripting::storage_lock_file(&directory)?;
        lock.try_lock().context("job history is already in use")?;
        let path = directory.join("runs.sqlite3");
        if path.try_exists()? {
            let metadata = path.symlink_metadata()?;
            ensure!(metadata.is_file(), "invalid job history file");
            #[cfg(unix)]
            ensure!(metadata.nlink() == 1, "linked history file");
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
            ensure!(count == 0, "unrelated job history database");
            transaction.execute_batch("PRAGMA application_id=1331111985;
                    CREATE TABLE project_identity(project TEXT NOT NULL) STRICT;
                    CREATE TABLE runs(id TEXT UNIQUE NOT NULL, owner TEXT NOT NULL, name TEXT NOT NULL,
                    revision TEXT NOT NULL, payload TEXT NOT NULL, finished INTEGER NOT NULL) STRICT;")?;
            transaction.execute("INSERT INTO project_identity VALUES(?)", [project])?;
        } else {
            ensure!(
                matches!(version, 1331111985 | 1331111986),
                "unknown job history format"
            );
            let stored: String =
                transaction
                    .query_row("SELECT project FROM project_identity", [], |row| row.get(0))?;
            ensure!(stored == project, "job history belongs to another project");
        }
        // Older gateways filter by owner alone, so they must reject the upgraded format.
        if version != 1331111986 {
            transaction.execute_batch(
                "ALTER TABLE runs ADD COLUMN job_id TEXT NOT NULL DEFAULT 'default';
                 PRAGMA application_id=1331111986;",
            )?;
        }
        let unfinished = transaction
            .prepare("SELECT name, revision, payload FROM runs WHERE finished=0")?
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (name, revision, payload) in unfinished {
            let mut job: ReportJob = serde_json::from_str(&payload)?;
            job.state = ReportState::Failed;
            job.error = Some(
                "Interrupted before completion was recorded. Check effects before retrying.".into(),
            );
            finish(&mut job, name, revision);
            transaction.execute(
                "UPDATE runs SET finished=1,payload=? WHERE id=?",
                params![serde_json::to_string(&job)?, job.id],
            )?;
        }
        transaction.commit()?;
        Ok(Self(Arc::new(Mutex::new(Journal {
            connection: database,
            _lock: lock,
        }))))
    }

    async fn access<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&mut Connection) -> anyhow::Result<T> + Send + 'static,
    ) -> Result<T, &'static str> {
        let mut journal = self.0.clone().lock_owned().await;
        tokio::task::spawn_blocking(move || operation(&mut journal.connection))
            .await
            .map_err(anyhow::Error::from)
            .and_then(|result| result)
            .map_err(|error| {
                error!(%error, "job history operation failed");
                "Job history unavailable"
            })
    }

    pub(super) async fn start(
        &self,
        owner: String,
        job_id: String,
        name: String,
        revision: String,
        job: ReportJob,
    ) -> Result<(), &'static str> {
        self.access(move |database| {
            let transaction = database.transaction()?;
            transaction.execute(
                "INSERT INTO runs(id,owner,name,revision,payload,finished,job_id) VALUES(?,?,?,?,?,0,?)",
                params![job.id, owner, name, revision, serde_json::to_string(&job)?,job_id],
            )?;
            transaction.execute(
                "DELETE FROM runs WHERE finished=1 AND rowid IN
                (SELECT rowid FROM runs ORDER BY rowid DESC LIMIT -1 OFFSET 500)",
                [],
            )?;
            let retained: u32 =
                transaction.query_row("SELECT count(*) FROM runs", [], |row| row.get(0))?;
            ensure!(retained <= 500, "too many unfinished jobs");
            transaction.commit()?;
            Ok(())
        })
        .await
    }

    pub(super) async fn complete(
        &self,
        mut job: ReportJob,
        name: String,
        revision: String,
    ) -> Result<(), &'static str> {
        finish(&mut job, name, revision);
        self.access(move |database| {
            let changed = database.execute(
                "UPDATE runs SET finished=1,payload=? WHERE id=? AND finished=0",
                params![serde_json::to_string(&job)?, job.id],
            )?;
            ensure!(changed == 1, "missing pending job");
            Ok(())
        })
        .await
    }

    pub(super) async fn search(
        &self,
        owner: String,
        job_id: String,
        query: String,
    ) -> Result<Vec<ReportJob>, &'static str> {
        if query.len() > 128 {
            return Err("Search is limited to 128 bytes");
        }
        let query = query.to_lowercase();
        self.access(move |database| {
            let mut statement = database.prepare(
                "SELECT payload FROM runs WHERE owner=? AND job_id=? AND finished=1 ORDER BY rowid DESC",
            )?;
            let mut rows = statement.query([owner, job_id])?;
            let mut results = Vec::new();
            while let Some(row) = rows.next()? {
                let job: ReportJob = serde_json::from_str(&row.get::<_, String>(0)?)?;
                let origin = job.origin.as_ref().context("missing job origin")?;
                if [
                    job.id.as_str(),
                    &origin.name,
                    &origin.revision,
                    &job.log,
                    job.result.as_deref().unwrap_or(""),
                    job.error.as_deref().unwrap_or(""),
                    &format!("{:?}", job.state),
                ]
                .iter()
                .any(|field| field.to_lowercase().contains(&query))
                {
                    results.push(job);
                    if results.len() == 50 {
                        break;
                    }
                }
            }
            Ok(results)
        })
        .await
    }
}
