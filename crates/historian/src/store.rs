//! SQLite store for historical tag samples.

use std::path::Path;
use std::sync::{Arc, Mutex};

use openwebhmi_protocol::{Quality, TagPath, TagValue};
use rusqlite::functions::{Aggregate, Context, FunctionFlags};
use rusqlite::{Connection, MAIN_DB, OptionalExtension, params};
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

/// SQLite-backed historian store.
#[derive(Clone)]
pub struct HistorianStore {
    conn: Arc<Mutex<Connection>>,
}

impl HistorianStore {
    /// Open a historian database and create the schema if needed.
    pub fn open(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let conn = Connection::open(path)?;
        init_schema(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Open an in-memory historian database.
    pub fn memory() -> anyhow::Result<Self> {
        let conn = Connection::open_in_memory()?;
        init_schema(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Write one sample at its gateway observation time. Only the last written
    /// sample per tag and millisecond survives, including quality transitions
    /// with identical timestamps. Driver timestamps are not stored.
    pub fn write_sample(
        &self,
        tag_path: impl Into<TagPath>,
        ts_ms: u64,
        value: &TagValue,
        quality: Quality,
    ) -> anyhow::Result<()> {
        let tag_path = tag_path.into();
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let tag_id = intern_tag(&tx, &tag_path)?;
        tx.execute(
            "INSERT OR REPLACE INTO tag_history (tag_id, ts_ms, value, quality)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                tag_id,
                millis_to_i64(ts_ms),
                serde_json::to_string(value)?,
                serde_json::to_string(&quality)?.trim_matches('"')
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Read raw or aggregated samples for a tag.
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
        let connection = self.lock()?;
        let Some(tag_id) = tag_id(&connection, &tag_path)? else {
            return Ok(Vec::new());
        };
        let width = t_end_ms.saturating_sub(t_start_ms).max(1) as f64 / f64::from(max_points);
        let mut statement = connection.prepare(&read_sql(aggregation))?;
        let start = millis_to_i64(t_start_ms);
        let end = millis_to_i64(t_end_ms);
        let mut rows = if aggregation == Aggregation::Raw {
            statement.query(params![tag_id, start, end, max_points])?
        } else {
            statement.query(params![tag_id, start, end, max_points, width])?
        };
        let mut points = Vec::new();
        while let Some(row) = rows.next()? {
            #[cfg(test)]
            READ_ROWS.set(READ_ROWS.get() + 1);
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
        Ok(points)
    }

    /// Snapshot the live SQLite database to `path` using SQLite's online backup API.
    pub fn backup_to_path(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        self.lock()?.backup(MAIN_DB, path, None)?;
        Ok(())
    }

    /// Replace this historian database from `path` using SQLite's online restore API.
    pub fn restore_from_path(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let mut conn = self.lock()?;
        conn.restore(
            MAIN_DB,
            path,
            Option::<fn(rusqlite::backup::Progress)>::None,
        )?;
        Ok(())
    }

    /// Merge samples from another historian database, ignoring duplicate `(tag, timestamp)` rows.
    pub fn merge_from_path(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let path = path.as_ref().to_string_lossy().replace('\'', "''");
        let mut conn = self.lock()?;
        conn.execute_batch(&format!("ATTACH DATABASE '{path}' AS source_history;"))?;
        {
            let tx = conn.transaction()?;
            tx.execute_batch(
                "INSERT OR IGNORE INTO tag_dictionary (tag_path)
                 SELECT tag_path FROM source_history.tag_dictionary;
                 INSERT OR IGNORE INTO tag_history (tag_id, ts_ms, value, quality)
                 SELECT target.tag_id, sample.ts_ms, sample.value, sample.quality
                 FROM source_history.tag_history AS sample
                 JOIN source_history.tag_dictionary AS source_tag
                    ON source_tag.tag_id = sample.tag_id
                 JOIN main.tag_dictionary AS target
                    ON target.tag_path = source_tag.tag_path;",
            )?;
            tx.commit()?;
        }
        conn.execute_batch("DETACH DATABASE source_history;")?;
        Ok(())
    }

    /// Delete samples for a tag older than `cutoff_ms`.
    pub fn prune_older_than(
        &self,
        tag_path: impl Into<TagPath>,
        cutoff_ms: u64,
    ) -> anyhow::Result<usize> {
        let tag_path = tag_path.into();
        let conn = self.lock()?;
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
        let Some(tag_id) = tag_id(&conn, &tag_path)? else {
            return Ok(0);
        };
        conn.execute(
            "DELETE FROM tag_history
             WHERE tag_id = ?1
               AND ts_ms NOT IN (
                   SELECT ts_ms FROM tag_history
                   WHERE tag_id = ?1
                   ORDER BY ts_ms DESC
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

fn read_sql(mode: Aggregation) -> String {
    const RANGE: &str = "FROM tag_history WHERE tag_id = ?1 AND ts_ms BETWEEN ?2 AND ?3";
    const WORST: &str = "CASE max(CASE quality WHEN 'good' THEN 0 WHEN 'uncertain' THEN 1
        WHEN 'stale' THEN 2 WHEN 'bad' THEN 3 ELSE 4 END)
        WHEN 0 THEN 'good' WHEN 1 THEN 'uncertain' WHEN 2 THEN 'stale' WHEN 3 THEN 'bad' END";

    let projection = match mode {
        Aggregation::Raw => {
            return format!("SELECT ts_ms, value, quality {RANGE} ORDER BY ts_ms LIMIT ?4");
        }
        // With a single min/max, SQLite takes bare columns from the unique extremum row.
        Aggregation::First => "value, quality, min(ts_ms)".to_owned(),
        Aggregation::Last => "value, quality, max(ts_ms)".to_owned(),
        Aggregation::Count => format!("count(*), {WORST}"),
        _ => format!("history_{}(value ORDER BY ts_ms), {WORST}", mode.as_str()),
    };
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

fn init_schema(conn: &Connection) -> anyhow::Result<()> {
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
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS tag_dictionary (
            tag_id INTEGER PRIMARY KEY AUTOINCREMENT,
            tag_path TEXT UNIQUE NOT NULL
        );
        CREATE TABLE IF NOT EXISTS tag_history (
            tag_id INTEGER NOT NULL,
            ts_ms  INTEGER NOT NULL,
            value  TEXT    NOT NULL,
            quality TEXT   NOT NULL,
            PRIMARY KEY (tag_id, ts_ms)
        ) WITHOUT ROWID;",
    )?;
    Ok(())
}

fn intern_tag(conn: &Connection, tag_path: &TagPath) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT OR IGNORE INTO tag_dictionary (tag_path) VALUES (?1)",
        params![tag_path.as_str()],
    )?;
    tag_id(conn, tag_path)?.ok_or_else(|| anyhow::anyhow!("failed to intern tag path"))
}

fn tag_id(conn: &Connection, tag_path: &TagPath) -> anyhow::Result<Option<i64>> {
    conn.query_row(
        "SELECT tag_id FROM tag_dictionary WHERE tag_path = ?1",
        params![tag_path.as_str()],
        |row| row.get(0),
    )
    .optional()
    .map_err(Into::into)
}

#[cfg(test)]
thread_local! {
    static READ_ROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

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
