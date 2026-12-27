//! Optional local SQLite records for managed projects. No caller-provided SQL.

use std::collections::BTreeMap;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use anyhow::{Context, ensure};
use rusqlite::{
    Connection, OpenFlags, limits::Limit, params, params_from_iter, types::Value as Parameter,
};
use serde::Deserialize;
use serde_json::{Map, Value};
use tokio::sync::Mutex;

const MAX_BYTES: usize = 65536;
const BUDGET: Duration = Duration::from_millis(250);
const DENIED: &str = "database access denied";
const INVALID: &str = "invalid database request";
const FAILED: &str = "database operation failed";
const CANCELLED: &str = "database timeout or cancellation";
type Row = Map<String, Value>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    schema_version: u32,
    connections: BTreeMap<String, Definition>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    readers: Vec<String>,
    writers: Vec<String>,
    tables: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Insert {
        connection: String,
        table: String,
        rows: Vec<Row>,
    },
    Query {
        connection: String,
        table: String,
        filters: Row,
        limit: u32,
    },
}

// Blocking calls can outlive a release, so the connection itself must keep the lock.
struct LockedConnection {
    sqlite: Connection,
    _directory: Arc<fs::File>,
}

struct Database {
    definition: Definition,
    connection: Arc<Mutex<LockedConnection>>,
}

/// Release-specific grants and one serialized connection per project database.
#[derive(Clone)]
pub struct Databases(Arc<BTreeMap<String, Database>>);

impl std::fmt::Debug for Databases {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Databases")
    }
}

fn identifier(value: &str) -> bool {
    (1..=32).contains(&value.len())
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

impl Databases {
    /// Open the private data directory alongside the verified release store.
    pub async fn open(project: &Path, config: Value) -> anyhow::Result<Self> {
        let base = project
            .ancestors()
            .nth(4)
            .context("expected a release store")?
            .to_owned();
        ensure!(
            base.file_name() == project.file_name()
                && project
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|name| name == "projects")
                && project.ancestors().nth(3) == Some(base.join("releases").as_path()),
            "invalid release layout"
        );
        tokio::task::spawn_blocking(move || Self::initialize(&base, config)).await?
    }

    fn initialize(base: &Path, config: Value) -> anyhow::Result<Self> {
        let config: Config = serde_json::from_value(config)
            .map_err(|_| anyhow::anyhow!("invalid database declaration"))?;
        ensure!(
            config.schema_version == 1 && (1..=8).contains(&config.connections.len()),
            "invalid database schema"
        );
        let directory = base.join("databases");
        if !directory.try_exists()? {
            let builder = &mut fs::DirBuilder::new();
            #[cfg(unix)]
            builder.mode(0o700);
            builder.create(&directory)?;
        }
        let metadata = directory.symlink_metadata()?;
        ensure!(metadata.is_dir(), "expected private database directory");
        #[cfg(unix)]
        ensure!(
            metadata.mode() & 0o077 == 0,
            "database directory must be private"
        );
        let lock = Arc::new(crate::storage_lock_file(&directory)?);
        lock.try_lock_shared()
            .context("database maintenance in progress")?;
        let mut connections = BTreeMap::new();
        for (name, definition) in config.connections {
            ensure!(
                identifier(&name)
                    && (1..=16).contains(&definition.tables.len())
                    && definition
                        .tables
                        .iter()
                        .all(|(table, columns)| identifier(table)
                            && (1..=16).contains(&columns.len())
                            && columns.iter().all(|column| identifier(column))),
                "invalid database identifiers"
            );
            let identity = serde_json::to_string(&(
                base.file_name().and_then(|name| name.to_str()),
                &name,
                &definition.tables,
            ))?;
            let connection = open_file(&directory.join(format!("{name}.sqlite3")), &identity)
                .map_err(|_| anyhow::anyhow!("database {name} unavailable or schema mismatch"))?;
            connections.insert(
                name,
                Database {
                    definition,
                    connection: Arc::new(Mutex::new(LockedConnection {
                        sqlite: connection,
                        _directory: lock.clone(),
                    })),
                },
            );
        }
        Ok(Self(Arc::new(connections)))
    }

    /// Fetch only the report's declared snapshot using its separate read identity.
    pub async fn report_rows(
        &self,
        connection: &str,
        table: &str,
        limit: u32,
    ) -> anyhow::Result<Value> {
        self.call(
            "@report",
            serde_json::json!({"operation":"query","connection":connection,"table":table,
            "filters":{},"limit":limit}),
        )
        .await
        .map_err(anyhow::Error::msg)
    }

    pub(crate) async fn call(&self, script: &str, args: Value) -> Result<Value, &'static str> {
        if serde_json::to_vec(&args).map_err(|_| INVALID)?.len() > MAX_BYTES {
            return Err(INVALID);
        }
        let request: Request = serde_json::from_value(args).map_err(|_| INVALID)?;
        let (name, table, writing) = match &request {
            Request::Query {
                connection, table, ..
            } => (connection, table, false),
            Request::Insert {
                connection, table, ..
            } => (connection, table, true),
        };
        let database = self.0.get(name).ok_or(DENIED)?;
        let grants = if writing {
            &database.definition.writers
        } else {
            &database.definition.readers
        };
        if !grants.iter().any(|id| id == script) {
            return Err(DENIED);
        }
        let columns = database.definition.tables.get(table).ok_or(DENIED)?.clone();
        let mut locked = database
            .connection
            .clone()
            .try_lock_owned()
            .map_err(|_| "database busy")?;
        let cancellation = CancelOnDrop(Arc::new(AtomicBool::new(false)));
        let cancelled = cancellation.0.clone();
        let deadline = Instant::now() + BUDGET;
        let task = tokio::task::spawn_blocking(move || {
            let connection = &mut locked.sqlite;
            let stopped = move || cancelled.load(Ordering::Acquire) || Instant::now() >= deadline;
            if stopped() {
                return Err(CANCELLED);
            }
            connection
                .progress_handler(500, Some(stopped.clone()))
                .map_err(|_| FAILED)?;
            let result = execute(connection, request, &columns, &stopped);
            connection
                .progress_handler(0, None::<fn() -> bool>)
                .map_err(|_| FAILED)?;
            if result.is_err() && stopped() {
                Err(CANCELLED)
            } else {
                result
            }
        });
        tokio::time::timeout(BUDGET, task)
            .await
            .map_err(|_| CANCELLED)?
            .map_err(|_| FAILED)?
    }
}

struct CancelOnDrop(Arc<AtomicBool>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

fn open_file(path: &Path, identity: &str) -> anyhow::Result<Connection> {
    let existing = path.try_exists()?;
    if existing {
        let metadata = path.symlink_metadata()?;
        ensure!(metadata.is_file(), "expected a regular file");
        #[cfg(unix)]
        ensure!(metadata.nlink() == 1, "linked database");
    } else {
        fs::File::create_new(path)?;
    }
    let mut connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    connection.busy_timeout(Duration::from_millis(50))?;
    connection.set_limit(Limit::SQLITE_LIMIT_LENGTH, 131072)?;
    connection.set_limit(Limit::SQLITE_LIMIT_SQL_LENGTH, 4096)?;
    connection.execute_batch(
        "PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY; PRAGMA max_page_count=16384;",
    )?;
    if !existing {
        let transaction = connection.transaction()?;
        transaction.execute_batch("CREATE TABLE project_identity (definition TEXT NOT NULL) STRICT;
          CREATE TABLE records (stream TEXT NOT NULL, record_key TEXT NOT NULL, payload TEXT NOT NULL, UNIQUE(stream,record_key)) STRICT;")?;
        transaction.execute("INSERT INTO project_identity VALUES (?)", [identity])?;
        transaction.commit()?;
    }
    let stored: String =
        connection.query_row("SELECT definition FROM project_identity", [], |row| {
            row.get(0)
        })?;
    ensure!(stored == identity, "wrong project or schema");
    Ok(connection)
}

fn scalar(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.len() <= 4096,
        Value::Number(number) => number.is_i64() || number.is_f64(),
        _ => false,
    }
}

fn execute(
    connection: &mut Connection,
    request: Request,
    columns: &[String],
    stopped: &impl Fn() -> bool,
) -> Result<Value, &'static str> {
    match request {
        Request::Insert { table, rows, .. } => {
            if !(1..=32).contains(&rows.len()) {
                return Err(INVALID);
            }
            let transaction = connection.transaction().map_err(|_| FAILED)?;
            for row in &rows {
                if stopped() {
                    return Err(CANCELLED);
                }
                if row.len() != columns.len()
                    || !columns.iter().all(|name| row.get(name).is_some_and(scalar))
                {
                    return Err(INVALID);
                }
                let key = row[&columns[0]]
                    .as_str()
                    .filter(|key| !key.is_empty())
                    .ok_or(INVALID)?;
                let payload = serde_json::to_string(row).map_err(|_| INVALID)?;
                transaction
                    .execute(
                        "INSERT INTO records(stream,record_key,payload) VALUES (?,?,?)",
                        params![table, key, payload],
                    )
                    .map_err(|_| FAILED)?;
            }
            if stopped() {
                return Err(CANCELLED);
            }
            transaction.commit().map_err(|_| FAILED)?;
            Ok(rows.len().into())
        }
        Request::Query {
            table,
            filters,
            limit,
            ..
        } => {
            if !(1..=100).contains(&limit) {
                return Err(INVALID);
            }
            let mut sql = String::from("SELECT payload FROM records WHERE stream=?");
            let mut values = vec![Parameter::Text(table)];
            for (key, value) in filters {
                if !columns.contains(&key) || !scalar(&value) {
                    return Err(INVALID);
                }
                sql.push_str(" AND json_extract(payload,?) IS json_extract(?,'$')");
                values.push(Parameter::Text(format!("$.{key}")));
                values.push(Parameter::Text(value.to_string()));
            }
            sql.push_str(" ORDER BY rowid DESC LIMIT ?");
            values.push(Parameter::Integer(limit.into()));
            let mut statement = connection.prepare(&sql).map_err(|_| FAILED)?;
            let mut rows = statement
                .query(params_from_iter(values))
                .map_err(|_| FAILED)?;
            let mut output = Vec::new();
            let mut bytes = 2;
            while let Some(row) = rows.next().map_err(|_| FAILED)? {
                if stopped() {
                    return Err(CANCELLED);
                }
                let payload: String = row.get(0).map_err(|_| FAILED)?;
                bytes += payload.len() + usize::from(!output.is_empty());
                if bytes > MAX_BYTES {
                    return Err("database result too large");
                }
                output.push(serde_json::from_str(&payload).map_err(|_| FAILED)?);
            }
            Ok(Value::Array(output))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::Cell;

    fn config() -> Value {
        json!({"schema_version":1,"connections":{"production":{
            "readers":["reader"],"writers":["writer"],"tables":{"batches":["id","value"]}
        }}})
    }
    fn insert(rows: Value) -> Value {
        json!({"operation":"insert","connection":"production","table":"batches","rows":rows})
    }
    fn query() -> Value {
        json!({"operation":"query","connection":"production","table":"batches","filters":{},"limit":100})
    }

    #[tokio::test]
    async fn grants_bind_values_and_rollback_the_whole_batch() {
        let directory = tempfile::tempdir().unwrap();
        let databases = Databases::initialize(directory.path(), config()).unwrap();
        let key = "O'Brien ? --";
        let rows = json!([{"id":key,"value":23.5}]);
        assert_eq!(
            databases.call("reader", insert(rows.clone())).await,
            Err(DENIED)
        );
        assert_eq!(databases.call("writer", query()).await, Err(DENIED));
        let mut forged = query();
        forged["script_id"] = json!("reader");
        assert_eq!(databases.call("writer", forged).await, Err(INVALID));
        assert_eq!(
            databases
                .call("writer", insert(rows.clone()))
                .await
                .unwrap(),
            1
        );
        let duplicate =
            insert(json!([{"id":"partial","value":1},{"id":key,"value":"fixture-secret"}]));
        assert_eq!(databases.call("writer", duplicate).await, Err(FAILED));
        let mut filtered = query();
        filtered["filters"] = json!({"id":key});
        assert_eq!(databases.call("reader", filtered).await.unwrap(), rows);
        drop(databases);
        let reopened = Databases::initialize(directory.path(), config()).unwrap();
        assert_eq!(reopened.call("reader", query()).await.unwrap(), rows);
        let mut changed = config();
        changed["connections"]["production"]["tables"]["batches"] = json!(["id", "other"]);
        assert!(Databases::initialize(directory.path(), changed).is_err());
    }

    #[tokio::test]
    async fn bounded_parameters_results_and_concurrency() {
        let directory = tempfile::tempdir().unwrap();
        let databases = Databases::initialize(directory.path(), config()).unwrap();
        let guard = databases.0["production"].connection.lock().await;
        assert_eq!(
            databases.call("reader", query()).await,
            Err("database busy")
        );
        drop(guard);
        for value in [json!([]), json!({}), json!(true), json!("a".repeat(4097))] {
            assert_eq!(
                databases
                    .call("writer", insert(json!([{"id":"a","value":value}])))
                    .await,
                Err(INVALID)
            );
        }
        for (field, value) in [
            ("limit", json!(101)),
            ("filters", json!({"unknown":1})),
            ("sql", json!("secret")),
        ] {
            let mut request = query();
            request[field] = value;
            assert_eq!(databases.call("reader", request).await, Err(INVALID));
        }
        for batch in 0..2 {
            let rows = (0..10)
                .map(|index| json!({"id":format!("{batch}-{index}"),"value":"a".repeat(4000)}))
                .collect::<Vec<_>>();
            databases.call("writer", insert(json!(rows))).await.unwrap();
        }
        assert_eq!(
            databases.call("reader", query()).await,
            Err("database result too large")
        );
    }

    #[test]
    fn maintenance_excludes_open_releases() {
        let directory = tempfile::tempdir().unwrap();
        let first = Databases::initialize(directory.path(), config()).unwrap();
        let second = Databases::initialize(directory.path(), config()).unwrap();
        let lock = crate::storage_lock_file(&directory.path().join("databases")).unwrap();
        drop(first);
        assert!(lock.try_lock().is_err());
        drop(second);
        lock.try_lock().unwrap();
        assert!(Databases::initialize(directory.path(), config()).is_err());
    }

    #[test]
    fn cancellation_before_commit_discards_inserts() {
        let directory = tempfile::tempdir().unwrap();
        let mut database = open_file(&directory.path().join("temp.sqlite3"), "test").unwrap();
        let request = serde_json::from_value(insert(json!([{"id":"one","value":1}]))).unwrap();
        let checks = Cell::new(false);
        let columns = ["id".into(), "value".into()];
        assert_eq!(
            execute(&mut database, request, &columns, &|| checks.replace(true)),
            Err(CANCELLED)
        );
        let rows = execute(
            &mut database,
            serde_json::from_value(query()).unwrap(),
            &columns,
            &|| false,
        )
        .unwrap();
        assert_eq!(rows, json!([]));
    }

    #[test]
    fn rejects_paths_and_unrelated_databases() {
        let directory = tempfile::tempdir().unwrap();
        let mut invalid = config();
        invalid["connections"]["../auth"] = invalid["connections"]["production"].clone();
        assert!(Databases::initialize(directory.path(), invalid).is_err());
        let path = directory.path().join("databases/production.sqlite3");
        Connection::open(&path)
            .unwrap()
            .execute_batch("CREATE TABLE users(name TEXT)")
            .unwrap();
        let original = fs::read(&path).unwrap();
        assert!(Databases::initialize(directory.path(), config()).is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        let other = tempfile::tempdir().unwrap();
        fs::create_dir(other.path().join("databases")).unwrap();
        #[cfg(unix)]
        {
            fs::set_permissions(
                other.path().join("databases"),
                path.parent().unwrap().metadata().unwrap().permissions(),
            )
            .unwrap();
            std::os::unix::fs::symlink(&path, other.path().join("databases/production.sqlite3"))
                .unwrap();
            assert!(Databases::initialize(other.path(), config()).is_err());
        }
    }
}
