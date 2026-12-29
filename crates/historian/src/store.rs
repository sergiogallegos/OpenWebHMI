//! SQLite store for historical tag samples.

use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::Context as AnyhowContext;
use openwebhmi_protocol::{Quality, TagPath, TagValue};
use openwebhmi_tag_engine::TagSnapshot;
use rusqlite::backup::{Backup, StepResult};
use rusqlite::functions::{Aggregate, Context, FunctionFlags};
use rusqlite::{Connection, MAIN_DB, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use crate::aggregations::{Aggregation, AggregationError};

/// A historical point returned to clients.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryPoint {
    /// Unix epoch milliseconds.
    pub ts_ms: u64,
    /// Recorded value.
    pub value: TagValue,
    /// Recorded quality.
    pub quality: Quality,
}

/// Optional limits for process history. All limits are disabled by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryPolicy {
    /// Retain samples at or after this many complete days before the maintenance time.
    pub retention_days: Option<NonZeroU64>,
    /// Maximum number of newest rows to keep for each tag.
    pub max_rows_per_tag: Option<NonZeroU64>,
    /// Stop new historian writes and maintenance below this available byte count.
    pub min_free_bytes: Option<NonZeroU64>,
}

/// One maintenance transaction. Resume with the returned tag identifier.
#[derive(Debug)]
pub struct RetentionStep {
    /// Last inspected dictionary identifier.
    pub tag_id: i64,
    /// Samples removed from this tag.
    pub deleted: usize,
    /// Another pass may find more eligible samples.
    pub more: bool,
}

/// SQLite-backed historian store.
#[derive(Clone)]
pub struct HistorianStore {
    // Drop read-only handles first so SQLite can checkpoint on final writer close.
    readers: Option<Arc<Readers>>,
    conn: Arc<Mutex<Connection>>,
    policy: HistoryPolicy,
    reserve: Option<Arc<SpaceReserve>>,
}

const PRUNE_LIMIT: usize = 4096;

struct SpaceReserve {
    directory: PathBuf,
    minimum: NonZeroU64,
    paused: AtomicBool,
}

impl SpaceReserve {
    fn check(&self) -> anyhow::Result<()> {
        let available = fs2::available_space(&self.directory)
            .with_context(|| format!("checking historian space at {}", self.directory.display()));
        self.check_available(available)
    }

    fn check_available(&self, available: anyhow::Result<u64>) -> anyhow::Result<()> {
        let minimum = self.minimum.get();
        let result = available.and_then(|bytes| {
            anyhow::ensure!(
                bytes >= minimum,
                "historian free space {bytes} bytes below minimum {minimum}"
            );
            Ok(())
        });
        let was_paused = self.paused.swap(result.is_err(), Ordering::Relaxed);
        match (&result, was_paused) {
            (Err(error), false) => {
                tracing::warn!(%error, minimum, "historian writes and pruning paused")
            }
            (Ok(()), true) => tracing::info!(minimum, "historian writes and pruning resumed"),
            _ => {}
        }
        result
    }
}

const MAX_READERS: usize = 8;

struct Readers {
    // Keep all trend slots available during long snapshot copies.
    backup: Mutex<Connection>,
    connections: Vec<Mutex<Connection>>,
    next: AtomicUsize,
}

impl Readers {
    fn acquire(&self) -> anyhow::Result<MutexGuard<'_, Connection>> {
        let first = self.next.fetch_add(1, Ordering::Relaxed) % self.connections.len();
        for reader in self.connections[first..]
            .iter()
            .chain(&self.connections[..first])
        {
            if let Ok(connection) = reader.try_lock() {
                return Ok(connection);
            }
        }
        self.connections[first]
            .lock()
            .map_err(|_| anyhow::anyhow!("historian reader lock poisoned"))
    }
}

impl HistorianStore {
    fn check_space(&self) -> anyhow::Result<()> {
        if let Some(reserve) = &self.reserve {
            reserve.check()?;
        }
        Ok(())
    }

    /// Inspect the next tag after the cursor, starting at zero. Each call checks
    /// the disk reserve and releases the writer lock before returning. A pass
    /// ends at `None`. Use the same gateway time for the entire pass.
    pub fn maintain_next(&self, now_ms: u64, after: i64) -> anyhow::Result<Option<RetentionStep>> {
        let mut connection = self.lock()?;
        self.check_space()?;
        if self.policy.retention_days.is_none() && self.policy.max_rows_per_tag.is_none() {
            return Ok(None);
        }
        let transaction = connection.transaction()?;
        let Some(tag_id) = transaction
            .query_row(
                "SELECT tag_id FROM tag_dictionary WHERE tag_id > ?1 ORDER BY tag_id LIMIT 1",
                [after],
                |row| row.get::<_, i64>(0),
            )
            .optional()?
        else {
            return Ok(None);
        };
        let age_cutoff = self.policy.retention_days.map(|days| {
            let age = days.get().saturating_mul(86_400_000);
            (millis_to_i64(now_ms.saturating_sub(age)), 0_i64)
        });
        let count_cutoff = if let Some(limit) = self.policy.max_rows_per_tag {
            transaction
                .query_row(
                    "SELECT ts_ms, sequence FROM tag_history WHERE tag_id = ?1
                 ORDER BY ts_ms DESC, sequence DESC LIMIT 1 OFFSET ?2",
                    params![tag_id, millis_to_i64(limit.get() - 1)],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
                )
                .optional()?
        } else {
            None
        };
        // Keep the boundary row itself. The later boundary enforces both limits.
        let deleted = if let Some((timestamp, sequence)) = age_cutoff.max(count_cutoff) {
            transaction.execute(
                "DELETE FROM tag_history WHERE (tag_id, ts_ms, sequence) IN (
                     SELECT tag_id, ts_ms, sequence FROM tag_history
                     WHERE tag_id = ?1 AND (ts_ms, sequence) < (?2, ?3)
                     ORDER BY ts_ms, sequence LIMIT ?4)",
                params![tag_id, timestamp, sequence, PRUNE_LIMIT as i64],
            )?
        } else {
            0
        };
        transaction.commit()?;
        Ok(Some(RetentionStep {
            tag_id,
            deleted,
            more: deleted == PRUNE_LIMIT,
        }))
    }

    /// Open a historian database and create the schema if needed.
    ///
    /// File-backed stores use SQLite WAL on local storage. The database directory
    /// must allow SQLite to create and maintain its shared memory and journal files.
    pub fn open(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        Self::open_with_policy(path, HistoryPolicy::default())
    }

    /// Open with a shared file-space guard. The caller schedules maintenance.
    pub fn open_with_policy(path: impl AsRef<Path>, policy: HistoryPolicy) -> anyhow::Result<Self> {
        let conn = Connection::open(path)?;
        let reserve = if let Some(minimum) = policy.min_free_bytes {
            let directory = conn
                .path()
                .and_then(|filename| Path::new(filename).parent())
                .context("historian free-space monitoring requires a file database")?
                .to_owned();
            let reserve = SpaceReserve {
                directory,
                minimum,
                paused: AtomicBool::new(false),
            };
            if conn.table_exists(None, "tag_history")? && !has_sequence(&conn, "main")? {
                reserve.check()?;
            }
            Some(Arc::new(reserve))
        } else {
            None
        };
        init_schema(&conn)?;
        let readers = if let Some(filename) = conn.path().filter(|name| !name.is_empty()) {
            let mode: String = conn.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
            anyhow::ensure!(
                mode == "wal",
                "historian requires WAL for concurrent file reads"
            );
            conn.pragma_update(None, "synchronous", "FULL")?;
            let mut connections = Vec::with_capacity(MAX_READERS);
            for _ in 0..MAX_READERS {
                let reader =
                    Connection::open_with_flags(filename, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                register_aggregates(&reader)?;
                connections.push(Mutex::new(reader));
            }
            Some(Arc::new(Readers {
                backup: Mutex::new(Connection::open_with_flags(
                    filename,
                    OpenFlags::SQLITE_OPEN_READ_ONLY,
                )?),
                connections,
                next: AtomicUsize::new(0),
            }))
        } else {
            register_aggregates(&conn)?;
            None
        };
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            policy,
            reserve,
            readers,
        })
    }

    /// Open an in-memory historian database.
    pub fn memory() -> anyhow::Result<Self> {
        Self::open(":memory:")
    }

    /// Append one sample without a driver timestamp, committing before return.
    pub fn write_sample(
        &self,
        tag_path: impl Into<TagPath>,
        ts_ms: u64,
        value: &TagValue,
        quality: Quality,
    ) -> anyhow::Result<()> {
        self.write_batch(&[TagSnapshot {
            path: tag_path.into(),
            ts: ts_ms,
            driver_ts_ms: None,
            value: value.clone(),
            quality,
        }])
    }

    /// Append an ordered batch atomically. Success follows the SQLite commit.
    pub fn write_batch(&self, samples: &[TagSnapshot]) -> anyhow::Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        let mut connection = self.lock()?;
        self.check_space()?;
        // Reserve the writer before dictionary reads to avoid upgrading a stale WAL snapshot.
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        {
            let mut insert = transaction.prepare_cached(
                "INSERT INTO tag_history(tag_id, ts_ms, sequence, driver_ts_ms, value, quality)
                 VALUES (?1, ?2, (SELECT coalesce(max(sequence) + 1, 0) FROM tag_history
                 WHERE tag_id = ?1 AND ts_ms = ?2), ?3, ?4, ?5)",
            )?;
            let mut tags = std::collections::HashMap::new();
            for sample in samples {
                let id = match tags.entry(&sample.path) {
                    std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        *entry.insert(intern_tag(&transaction, &sample.path)?)
                    }
                };
                insert.execute(params![
                    id,
                    i64::try_from(sample.ts)?,
                    sample.driver_ts_ms.map(i64::try_from).transpose()?,
                    serde_json::to_string(&sample.value)?,
                    serde_json::to_string(&sample.quality)?.trim_matches('"')
                ])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// Read raw or aggregated samples for a tag from a single SQLite snapshot.
    /// File-backed stores allow up to eight simultaneous reads alongside the writer.
    pub fn read(
        &self,
        tag_path: impl Into<TagPath>,
        t_start_ms: u64,
        t_end_ms: u64,
        aggregation: Aggregation,
        max_points: u32,
    ) -> anyhow::Result<Vec<HistoryPoint>> {
        let tag_path = tag_path.into();
        if max_points == 0 {
            return Ok(Vec::new());
        }
        let mut reader = match &self.readers {
            Some(readers) => readers.acquire()?,
            None => self.lock()?,
        };
        // Resolve the dictionary ID and read its samples from one snapshot across restores.
        let connection = reader.transaction()?;
        let Some(tag_id) = tag_id(&connection, &tag_path)? else {
            return Ok(Vec::new());
        };
        let width = t_end_ms.saturating_sub(t_start_ms).max(1) as f64 / f64::from(max_points);
        let indexed = max_points <= INDEXED_BUCKET_LIMIT
            && t_start_ms < t_end_ms
            && t_end_ms <= i64::MAX as u64;
        let mut statement = connection.prepare(&read_sql(aggregation, indexed))?;
        let start = millis_to_i64(t_start_ms);
        let end = millis_to_i64(t_end_ms);
        let mut points = Vec::new();
        let mut collect = |mut rows: rusqlite::Rows<'_>| -> anyhow::Result<()> {
            while let Some(row) = rows.next()? {
                #[cfg(test)]
                {
                    READ_ROWS.set(READ_ROWS.get() + 1);
                    if let Some(callback) = DURING_READ.take() {
                        callback();
                    }
                }
                let index = row.get::<_, i64>(0)? as u64;
                let ts_ms = if aggregation == Aggregation::Raw {
                    index
                } else {
                    t_start_ms + (index as f64 * width) as u64
                };
                let value = match aggregation {
                    Aggregation::Raw | Aggregation::First | Aggregation::Last => {
                        serde_json::from_str(&row.get::<_, String>(1)?)?
                    }
                    Aggregation::Count => TagValue::Int(row.get(1)?),
                    _ => TagValue::Real(
                        row.get::<_, Option<f64>>(1)?
                            .ok_or(AggregationError::NonNumeric)?,
                    ),
                };
                let quality = serde_json::from_value(serde_json::Value::String(row.get(2)?))?;
                points.push(HistoryPoint {
                    ts_ms,
                    value,
                    quality,
                });
            }
            Ok(())
        };
        if aggregation == Aggregation::Raw {
            collect(statement.query(params![tag_id, start, end, max_points])?)?;
        } else if indexed {
            let mut lower = start;
            for index in 0..max_points {
                let upper = if index + 1 == max_points {
                    end
                } else {
                    bucket_start(start, end, width, index + 1) - 1
                };
                if lower <= upper {
                    collect(statement.query(params![tag_id, lower, upper, index])?)?;
                }
                lower = upper.saturating_add(1);
            }
        } else {
            collect(statement.query(params![tag_id, start, end, max_points, width])?)?;
        }
        Ok(points)
    }

    /// Snapshot the live SQLite database to `path` using SQLite's online backup API.
    pub fn backup_to_path(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        self.backup_with_progress(path.as_ref(), None)
    }

    fn backup_with_progress(
        &self,
        path: &Path,
        progress: Option<fn(rusqlite::backup::Progress)>,
    ) -> anyhow::Result<()> {
        if let Some(readers) = &self.readers {
            let mut connection = readers
                .backup
                .lock()
                .map_err(|_| anyhow::anyhow!("historian backup lock poisoned"))?;
            // Pin the WAL snapshot across backup steps so writes cannot restart the copy.
            let snapshot = connection.transaction()?;
            snapshot.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))?;
            snapshot.backup(MAIN_DB, path, progress)?;
        } else {
            self.lock()?.backup(MAIN_DB, path, progress)?;
        }
        Ok(())
    }

    /// Replace this historian database from `path` using SQLite's online restore API.
    pub fn restore_from_path(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let source = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        // Creating missing tables in an unrelated archive would erase the live historian.
        source.prepare("SELECT tag_id, tag_path FROM tag_dictionary LIMIT 0")?;
        source.prepare("SELECT tag_id, ts_ms, value, quality FROM tag_history LIMIT 0")?;
        let mut staged;
        let snapshot = if has_sequence(&source, "main")? {
            source.prepare("SELECT sequence, driver_ts_ms FROM tag_history LIMIT 0")?;
            &source
        } else {
            // A failed legacy migration must leave both live data and the archive intact.
            staged = Connection::open("")?;
            copy_database(&source, &mut staged)?;
            init_schema(&staged)?;
            &staged
        };
        let mut connection = self.lock()?;
        self.check_space()?;
        copy_database(snapshot, &mut connection)
    }

    /// Merge samples by tag, timestamp and sequence, preferring existing rows.
    pub fn merge_from_path(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let mut connection = self.lock()?;
        self.check_space()?;
        connection.execute(
            "ATTACH DATABASE ? AS source_history",
            [path.as_ref().to_string_lossy()],
        )?;
        let result = (|| -> anyhow::Result<()> {
            let transaction = connection.transaction()?;
            let metadata = if has_sequence(&transaction, "source_history")? {
                "sample.sequence, sample.driver_ts_ms"
            } else {
                "0, NULL"
            };
            transaction.execute_batch(&format!(
                "INSERT OR IGNORE INTO tag_dictionary (tag_path)
                 SELECT tag_path FROM source_history.tag_dictionary;
                 INSERT OR IGNORE INTO tag_history (tag_id, ts_ms, sequence, driver_ts_ms, value, quality)
                 SELECT target.tag_id, sample.ts_ms, {metadata}, sample.value, sample.quality
                 FROM source_history.tag_history AS sample
                 JOIN source_history.tag_dictionary AS source_tag
                    ON source_tag.tag_id = sample.tag_id
                 JOIN main.tag_dictionary AS target
                    ON target.tag_path = source_tag.tag_path;"))?;
            transaction.commit()?;
            Ok(())
        })();
        connection.execute_batch("DETACH DATABASE source_history;")?;
        result
    }

    /// Delete samples for a tag older than `cutoff_ms`.
    pub fn prune_older_than(
        &self,
        tag_path: impl Into<TagPath>,
        cutoff_ms: u64,
    ) -> anyhow::Result<usize> {
        let tag_path = tag_path.into();
        let conn = self.lock()?;
        self.check_space()?;
        let Some(tag_id) = tag_id(&conn, &tag_path)? else {
            return Ok(0);
        };
        conn.execute(
            "DELETE FROM tag_history WHERE tag_id = ?1 AND ts_ms < ?2",
            params![tag_id, millis_to_i64(cutoff_ms)],
        )
        .map_err(Into::into)
    }

    /// Keep only the newest `max_rows` samples for a tag.
    pub fn prune_to_max_rows(
        &self,
        tag_path: impl Into<TagPath>,
        max_rows: u64,
    ) -> anyhow::Result<usize> {
        let tag_path = tag_path.into();
        let conn = self.lock()?;
        self.check_space()?;
        let Some(tag_id) = tag_id(&conn, &tag_path)? else {
            return Ok(0);
        };
        conn.execute(
            "DELETE FROM tag_history
             WHERE tag_id = ?1
               AND (ts_ms, sequence) NOT IN (
                   SELECT ts_ms, sequence FROM tag_history
                   WHERE tag_id = ?1
                   ORDER BY ts_ms DESC, sequence DESC
                   LIMIT ?2
               )",
            params![tag_id, max_rows.min(i64::MAX as u64) as i64],
        )
        .map_err(Into::into)
    }

    fn lock(&self) -> anyhow::Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| anyhow::anyhow!("historian sqlite lock poisoned"))
    }
}

fn millis_to_i64(value: u64) -> i64 {
    value.min(i64::MAX as u64) as i64
}

// Cap index seeks for large client limits and sparse histories.
const INDEXED_BUCKET_LIMIT: u32 = 4096;

// Invert the original floating-point test directly. Rounding index * width
// would split buckets differently when a sample is exactly on a boundary.
fn bucket_start(start: i64, end: i64, width: f64, index: u32) -> i64 {
    let mut lower = start;
    let mut upper = end;
    while lower < upper {
        let middle = lower.midpoint(upper);
        if ((middle - start) as f64 / width) < f64::from(index) {
            lower = middle + 1;
        } else {
            upper = middle;
        }
    }
    lower
}

fn read_sql(mode: Aggregation, indexed: bool) -> String {
    const RANGE: &str = "FROM tag_history WHERE tag_id = ?1 AND ts_ms BETWEEN ?2 AND ?3";
    const WORST: &str = "CASE max(CASE quality WHEN 'good' THEN 0 WHEN 'uncertain' THEN 1
        WHEN 'stale' THEN 2 WHEN 'bad' THEN 3 ELSE 4 END)
        WHEN 0 THEN 'good' WHEN 1 THEN 'uncertain' WHEN 2 THEN 'stale' WHEN 3 THEN 'bad' END";

    let projection = match mode {
        Aggregation::Raw => {
            return format!(
                "SELECT ts_ms, value, quality {RANGE} ORDER BY ts_ms, sequence LIMIT ?4"
            );
        }
        // With a single min/max, SQLite takes bare columns from the unique extremum row.
        Aggregation::First => {
            "value, quality, min(printf('%020d:%020d', ts_ms, sequence))".to_owned()
        }
        Aggregation::Last => {
            "value, quality, max(printf('%020d:%020d', ts_ms, sequence))".to_owned()
        }
        Aggregation::Count => format!("count(*), {WORST}"),
        // The ordered subquery streams one primary-key range into the aggregate.
        // LIMIT prevents flattening, avoiding a second per-bucket sort in SQLite.
        _ if indexed => {
            return format!(
                "SELECT ?4, history_{}(value), {WORST}
             FROM (SELECT value, quality {RANGE} ORDER BY ts_ms, sequence LIMIT -1)
             HAVING count(*) > 0",
                mode.as_str()
            );
        }
        _ => format!(
            "history_{}(value ORDER BY ts_ms, sequence), {WORST}",
            mode.as_str()
        ),
    };
    if indexed {
        return format!("SELECT ?4, {projection} {RANGE} GROUP BY tag_id");
    }
    format!("SELECT {BUCKET} AS bucket, {projection} {RANGE} GROUP BY bucket ORDER BY bucket")
}

// Integer multiplication before division changes fractional boundaries.
const BUCKET: &str = "min(CAST((ts_ms - ?2) / ?5 AS INTEGER), ?4 - 1)";

// SQLite's compensated sum and JSON number conversion differ from the wire oracle.
struct NumericAggregate(Aggregation);

// Skip enum decoding for the compact integer representation written by the recorder.
fn numeric_sample(json: &str) -> serde_json::Result<Option<f64>> {
    if let Some(number) = json
        .strip_prefix(r#"{"type":"int","value":"#)
        .and_then(|tail| tail.strip_suffix('}'))
    {
        return serde_json::from_str::<i64>(number).map(|value| Some(value as f64));
    }
    Ok(match serde_json::from_str::<TagValue>(json)? {
        TagValue::Int(number) => Some(number as f64),
        TagValue::Real(number) => Some(number),
        _ => None,
    })
}

struct NumericState {
    value: Option<f64>,
    count: u64,
}

impl Aggregate<NumericState, Option<f64>> for NumericAggregate {
    fn init(&self, _: &mut Context<'_>) -> rusqlite::Result<NumericState> {
        Ok(NumericState {
            value: Some(match self.0 {
                Aggregation::Min => f64::INFINITY,
                Aggregation::Max => f64::NEG_INFINITY,
                _ => 0.0,
            }),
            count: 0,
        })
    }

    fn step(&self, context: &mut Context<'_>, state: &mut NumericState) -> rusqlite::Result<()> {
        let Some(current) = state.value else {
            return Ok(());
        };
        let json = context
            .get_raw(0)
            .as_str()
            .map_err(|error| rusqlite::Error::UserFunctionError(Box::new(error)))?;
        let Some(value) = numeric_sample(json)
            .map_err(|error| rusqlite::Error::UserFunctionError(Box::new(error)))?
        else {
            state.value = None;
            return Ok(());
        };
        state.count += 1;
        state.value = Some(match self.0 {
            Aggregation::Min => current.min(value),
            Aggregation::Max => current.max(value),
            _ => current + value,
        });
        Ok(())
    }

    fn finalize(
        &self,
        _: &mut Context<'_>,
        state: Option<NumericState>,
    ) -> rusqlite::Result<Option<f64>> {
        Ok(state.and_then(|state| {
            state.value.map(|value| {
                if self.0 == Aggregation::Avg {
                    value / state.count as f64
                } else {
                    value
                }
            })
        }))
    }
}

fn register_aggregates(conn: &Connection) -> anyhow::Result<()> {
    for mode in [
        Aggregation::Sum,
        Aggregation::Avg,
        Aggregation::Min,
        Aggregation::Max,
    ] {
        conn.create_aggregate_function(
            format!("history_{}", mode.as_str()).as_str(),
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DIRECTONLY,
            NumericAggregate(mode),
        )?;
    }
    Ok(())
}

fn copy_database(source: &Connection, destination: &mut Connection) -> anyhow::Result<()> {
    let backup = Backup::new(source, destination)?;
    anyhow::ensure!(
        matches!(backup.step(-1)?, StepResult::Done),
        "historian restore incomplete"
    );
    Ok(())
}

fn has_sequence(connection: &Connection, schema: &str) -> rusqlite::Result<bool> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('tag_history', ?1) WHERE name = 'sequence')",
        [schema],
        |row| row.get(0),
    )
}

fn init_schema(conn: &Connection) -> anyhow::Result<()> {
    let transaction = conn.unchecked_transaction()?;
    let legacy =
        transaction.table_exists(None, "tag_history")? && !has_sequence(&transaction, "main")?;
    if legacy {
        transaction.execute_batch("ALTER TABLE tag_history RENAME TO legacy_history")?;
    }
    transaction.execute_batch(
        "CREATE TABLE IF NOT EXISTS tag_dictionary (
            tag_id INTEGER PRIMARY KEY AUTOINCREMENT,
            tag_path TEXT UNIQUE NOT NULL
        );
        CREATE TABLE IF NOT EXISTS tag_history (
            tag_id INTEGER NOT NULL,
            ts_ms INTEGER NOT NULL,
            sequence INTEGER NOT NULL DEFAULT 0,
            driver_ts_ms INTEGER,
            value TEXT NOT NULL,
            quality TEXT NOT NULL,
            PRIMARY KEY (tag_id, ts_ms, sequence)
        ) WITHOUT ROWID;",
    )?;
    if legacy {
        transaction.execute_batch(
            "INSERT INTO tag_history(tag_id, ts_ms, value, quality)
             SELECT tag_id, ts_ms, value, quality FROM legacy_history;
             DROP TABLE legacy_history;",
        )?;
    }
    transaction.commit()?;
    Ok(())
}

fn intern_tag(conn: &Connection, tag_path: &TagPath) -> anyhow::Result<i64> {
    // INSERT OR IGNORE advances sqlite_sequence even for an existing tag.
    if let Some(id) = tag_id(conn, tag_path)? {
        return Ok(id);
    }
    conn.prepare_cached("INSERT INTO tag_dictionary (tag_path) VALUES (?1)")?
        .execute([tag_path.as_str()])?;
    Ok(conn.last_insert_rowid())
}

fn tag_id(conn: &Connection, tag_path: &TagPath) -> anyhow::Result<Option<i64>> {
    conn.prepare_cached("SELECT tag_id FROM tag_dictionary WHERE tag_path = ?1")?
        .query_row([tag_path.as_str()], |row| row.get(0))
        .optional()
        .map_err(Into::into)
}

#[cfg(test)]
thread_local! {
    static DURING_READ: std::cell::Cell<Option<Box<dyn FnOnce()>>> = const { std::cell::Cell::new(None) };
    static READ_ROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserve_recovers_on_the_next_successful_probe() {
        let reserve = SpaceReserve {
            minimum: NonZeroU64::new(100).unwrap(),
            directory: PathBuf::new(),
            paused: AtomicBool::new(false),
        };
        assert!(reserve.check_available(Ok(99)).is_err());
        assert!(reserve.paused.load(Ordering::Relaxed));
        reserve.check_available(Ok(100)).unwrap();
        assert!(!reserve.paused.load(Ordering::Relaxed));
        assert!(
            reserve
                .check_available(Err(anyhow::anyhow!("probe unavailable")))
                .is_err()
        );
        assert!(reserve.paused.load(Ordering::Relaxed));
        reserve.check_available(Ok(101)).unwrap();
        assert!(!reserve.paused.load(Ordering::Relaxed));
    }

    #[test]
    fn sqlite_full_aborts_entire_batch() {
        let store = HistorianStore::memory().unwrap();
        let pages: i64 = store
            .lock()
            .unwrap()
            .query_row("PRAGMA page_count", [], |row| row.get(0))
            .unwrap();
        store
            .lock()
            .unwrap()
            .pragma_update(None, "max_page_count", pages)
            .unwrap();
        let mut sample = TagSnapshot {
            path: "flow".into(),
            value: TagValue::Int(1),
            quality: Quality::Good,
            ts: 7,
            driver_ts_ms: None,
        };
        let first = sample.clone();
        sample.value = TagValue::String("x".repeat(100_000));
        let error = store.write_batch(&[first, sample]).unwrap_err();
        assert_eq!(
            error
                .downcast_ref::<rusqlite::Error>()
                .unwrap()
                .sqlite_error_code(),
            Some(rusqlite::ErrorCode::DiskFull)
        );
        assert!(
            store
                .read("flow", 0, 10, Aggregation::Raw, 2)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn repeated_samples_leave_tag_dictionary_sequence_unchanged() {
        let store = HistorianStore::memory().unwrap();
        for time in 1..=5 {
            store
                .write_sample("flow", time, &TagValue::Int(1), Quality::Good)
                .unwrap();
        }
        let sequence: i64 = store
            .lock()
            .unwrap()
            .query_row(
                "SELECT seq FROM sqlite_sequence WHERE name='tag_dictionary'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(sequence, 1);
    }

    #[test]
    fn online_backup_keeps_one_snapshot_during_live_commits_and_pruning() {
        thread_local! {
            static DURING_COPY: std::cell::Cell<Option<HistorianStore>> = const { std::cell::Cell::new(None) };
        }
        let directory = tempfile::tempdir().unwrap();
        let store = HistorianStore::open_with_policy(
            directory.path().join("live.sqlite"),
            HistoryPolicy {
                retention_days: NonZeroU64::new(1),
                ..HistoryPolicy::default()
            },
        )
        .unwrap();
        let path = directory.path().join("backup.sqlite");
        store
            .write_sample(
                "flow",
                1,
                &TagValue::String("x".repeat(1_000_000)),
                Quality::Good,
            )
            .unwrap();
        DURING_COPY.set(Some(store.clone()));
        store
            .backup_with_progress(
                &path,
                Some(|progress| {
                    if let Some(writer) = DURING_COPY.take() {
                        assert!(progress.remaining > 0);
                        assert!(writer.conn.try_lock().is_ok(), "backup blocked writer");
                        writer
                            .write_sample("flow", 86_400_001, &TagValue::Int(2), Quality::Bad)
                            .unwrap();
                        assert_eq!(
                            writer
                                .maintain_next(172_800_000, 0)
                                .unwrap()
                                .unwrap()
                                .deleted,
                            1
                        );
                    }
                }),
            )
            .unwrap();
        assert!(DURING_COPY.take().is_none());
        let snapshot = HistorianStore::open(&path).unwrap();
        let timestamps = |store: &HistorianStore| {
            store
                .read("flow", 0, 172_800_000, Aggregation::Raw, 3)
                .unwrap()
                .into_iter()
                .map(|row| row.ts_ms)
                .collect::<Vec<_>>()
        };
        assert_eq!(timestamps(&snapshot), [1]);
        assert_eq!(timestamps(&store), [86_400_001]);
    }

    #[test]
    fn file_read_keeps_snapshot_while_writer_commits() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("history.sqlite");
        let store = HistorianStore::open(&path).unwrap();
        for timestamp in 1..=3 {
            store
                .write_sample("flow", timestamp, &TagValue::Int(1), Quality::Good)
                .unwrap();
        }
        let writer = store.clone();
        let backup = directory.path().join("snapshot.sqlite");
        let destination = backup.clone();
        DURING_READ.set(Some(Box::new(move || {
            writer
                .conn
                .try_lock()
                .expect("reader held the writer lock")
                .busy_timeout(std::time::Duration::ZERO)
                .unwrap();
            writer
                .write_sample("flow", 3, &TagValue::Int(9), Quality::Bad)
                .unwrap();
            writer.backup_to_path(&destination).unwrap();
        })));
        let points = store.read("flow", 1, 3, Aggregation::Avg, 2).unwrap();
        assert_eq!(points[1].value, TagValue::Real(1.0));
        assert_eq!(points[1].quality, Quality::Good);
        let average = store.read("flow", 1, 3, Aggregation::Avg, 1).unwrap();
        assert_eq!(average[0].value, TagValue::Real(3.0));
        assert_eq!(average[0].quality, Quality::Bad);

        store.prune_older_than("flow", 4).unwrap();
        store.restore_from_path(&backup).unwrap();
        assert_eq!(
            store.read("flow", 1, 3, Aggregation::Avg, 1).unwrap(),
            average
        );
    }

    #[test]
    fn last_store_close_checkpoints_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("history.sqlite");
        let store = HistorianStore::open(&path).unwrap();
        store
            .write_sample("flow", 1, &TagValue::Int(3), Quality::Good)
            .unwrap();
        store.read("flow", 1, 2, Aggregation::Avg, 1).unwrap();
        drop(store);
        assert!(!path.with_extension("sqlite-wal").exists());
        let reopened = HistorianStore::open(path).unwrap();
        assert_eq!(
            reopened.read("flow", 1, 2, Aggregation::Count, 1).unwrap()[0].value,
            TagValue::Int(1)
        );
    }

    #[test]
    fn trend_plan_avoids_sorting_the_whole_month() {
        let store = HistorianStore::memory().unwrap();
        let connection = store.lock().unwrap();
        let sql = read_sql(Aggregation::Avg, true);
        let mut statement = connection
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .unwrap();
        let plan = statement
            .query_map(
                rusqlite::params_from_iter(vec![1; statement.parameter_count()]),
                |row| row.get::<_, String>(3),
            )
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(
            plan.iter().any(|line| line.contains("USING PRIMARY KEY")),
            "{plan:?}"
        );
        assert!(
            !plan.iter().any(|line| line.contains("TEMP B-TREE")),
            "{plan:?}"
        );
    }

    #[test]
    fn sqlite_returns_only_requested_rows() {
        let store = HistorianStore::memory().unwrap();
        for timestamp in 0..2048 {
            store
                .write_sample("flow", timestamp, &TagValue::Int(1), Quality::Good)
                .unwrap();
        }
        for mode in [
            Aggregation::Avg,
            Aggregation::Sum,
            Aggregation::Min,
            Aggregation::Max,
            Aggregation::Count,
            Aggregation::First,
            Aggregation::Last,
            Aggregation::Raw,
        ] {
            for limit in [7, 0] {
                READ_ROWS.set(0);
                store.read("flow", 0, 2047, mode, limit).unwrap();
                assert_eq!(READ_ROWS.get(), limit as usize, "{mode:?}");
            }
        }
    }
}
