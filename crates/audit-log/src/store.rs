//! SQLite audit-log store.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use hmac::{Hmac, Mac};
use openwebhmi_protocol::{CommandOutcome, CommandStatus};
use rand::Rng;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::broadcast;

use crate::event::{decode_hash, encode_hash};
use crate::{AuditEntry, AuditEvent, AuditQuery};

type AuditMac = Hmac<Sha256>;
const SCHEMA_VERSION: &str = "2";

/// Require a separate operator-provisioned secret for persistent logs.
pub fn validate_audit_key(key: &[u8]) -> anyhow::Result<()> {
    anyhow::ensure!(
        key.len() >= 32 && !key.iter().all(u8::is_ascii_whitespace),
        "audit HMAC key must contain at least 32 bytes and cannot be blank"
    );
    Ok(())
}

fn audit_mac(key: &[u8]) -> anyhow::Result<AuditMac> {
    validate_audit_key(key)?;
    AuditMac::new_from_slice(key).map_err(|_| anyhow::anyhow!("invalid audit HMAC key"))
}

const MAX_LIMIT: usize = 1000;
const ZERO_HASH: [u8; 32] = [0; 32];

/// First hash-chain divergence found by audit verification.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error(
    "audit hash chain broken at id {first_bad_id}: expected {expected_hash}, found {found_hash}"
)]
pub struct ChainBroken {
    /// First row whose stored hash or previous hash did not match.
    pub first_bad_id: u64,
    /// Expected integrity condition. Never expose the computed MAC for rejected data.
    pub expected_hash: String,
    /// Failure description from the database or integrity check.
    pub found_hash: String,
}

/// SQLite-backed append-only audit log.
#[derive(Clone)]
pub struct AuditLog {
    conn: Arc<Mutex<Connection>>,
    events: broadcast::Sender<AuditEntry>,
    mac: AuditMac,
    opened_through: i64,
}

impl AuditLog {
    /// Authenticate or migrate a persistent journal before applying retention.
    pub fn open(path: impl AsRef<Path>, retention_days: u64, key: &[u8]) -> anyhow::Result<Self> {
        let mac = audit_mac(key)?;
        Self::initialize(Connection::open(path)?, retention_days, mac)
    }

    /// Open an ephemeral journal with an independent random key.
    pub fn memory() -> anyhow::Result<Self> {
        let mut key = [0; 32];
        rand::rng().fill_bytes(&mut key);
        Self::initialize(Connection::open_in_memory()?, 0, audit_mac(&key)?)
    }

    fn initialize(
        mut conn: Connection,
        retention_days: u64,
        mac: AuditMac,
    ) -> anyhow::Result<Self> {
        let transaction = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        init_schema(&transaction, &mac)?;
        verify_chain(&transaction, Some(&mac))??;
        prune_retention(&transaction, retention_days, &mac)?;
        // Active dispatches share this handle. Only older intents can be
        // classified as interrupted, independent of gateway clock changes.
        let opened_through =
            transaction.query_row("SELECT COALESCE(MAX(id), 0) FROM audit_log", [], |row| {
                row.get(0)
            })?;
        transaction.commit()?;
        let (events, _) = broadcast::channel(1024);
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            events,
            mac,
            opened_through,
        })
    }

    /// Inspect a read-only snapshot. Without a key only structural linkage is checked.
    /// Database errors are separate from the first detected chain divergence.
    pub fn verify_file(
        path: impl AsRef<Path>,
        key: Option<&[u8]>,
    ) -> anyhow::Result<Result<u64, ChainBroken>> {
        let mac = key.map(audit_mac).transpose()?;
        let mut conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let snapshot = conn.transaction()?;
        verify_chain(&snapshot, mac.as_ref())
    }

    /// Write a verified nonempty head as decimal id, space, hex MAC and newline.
    /// The caller owns scheduling and the independently protected append-only sink.
    pub fn write_anchor(&self, sink: &mut impl std::io::Write) -> anyhow::Result<()> {
        let head = {
            let mut conn = self.lock()?;
            let snapshot = conn.transaction()?;
            verify_chain(&snapshot, Some(&self.mac))??;
            snapshot
                .query_row(
                    "SELECT id, hash FROM audit_log ORDER BY id DESC LIMIT 1",
                    [],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
                )
                .optional()?
        };
        if let Some((id, hash)) = head {
            writeln!(sink, "{id} {hash}")?;
        }
        Ok(())
    }

    /// Subscribe to newly appended entries.
    pub fn subscribe(&self) -> broadcast::Receiver<AuditEntry> {
        self.events.subscribe()
    }

    /// Append a new audit event with current timestamp.
    pub fn append(
        &self,
        user: Option<String>,
        session_id: Option<String>,
        source_ip: Option<String>,
        event: AuditEvent,
    ) -> anyhow::Result<AuditEntry> {
        self.append_at(now_ms(), user, session_id, source_ip, event)
    }

    /// Append a new audit event with an explicit timestamp.
    pub fn append_at(
        &self,
        ts_ms: u64,
        user: Option<String>,
        session_id: Option<String>,
        source_ip: Option<String>,
        event: AuditEvent,
    ) -> anyhow::Result<AuditEntry> {
        let mut conn = self.lock()?;
        let transaction = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let entry = append_entry(
            &transaction,
            &self.mac,
            ts_ms,
            user,
            session_id,
            source_ip,
            event,
        )?;
        transaction.commit()?;
        let _ = self.events.send(entry.clone());
        Ok(entry)
    }

    /// Query entries and total matching count.
    pub fn query(&self, query: &AuditQuery) -> anyhow::Result<(Vec<AuditEntry>, u64)> {
        let conn = self.lock()?;
        let entries = read_all(&conn)?;
        let mut filtered = filter_entries(entries, query);
        let total = filtered.len() as u64;
        let offset = query.offset.min(filtered.len());
        let limit = query.limit.min(MAX_LIMIT);
        filtered = filtered.into_iter().skip(offset).take(limit).collect();
        Ok((filtered, total))
    }

    /// Recover a committed decision or a prior run's unresolved dispatch intent.
    /// Use the gateway's shared startup handle. Opening a new handle establishes
    /// a new run boundary. Unsolicited requests never contribute a decision.
    pub fn command_decision(
        &self,
        project: &str,
        view: &str,
        action: &str,
        request: Option<&str>,
    ) -> anyhow::Result<Option<(u64, CommandStatus)>> {
        let row = self
            .lock()?
            .query_row(
                "SELECT id, payload FROM audit_log
             WHERE kind='MachineCommand'
               AND (json_type(payload,'$.decision')='object' OR
                    (id <= ?5 AND json_type(payload,'$.dispatch_intent')='object'
                     AND json_extract(payload,'$.stage')='authorization'
                     AND json_extract(payload,'$.reason')='allowed'))
               AND json_extract(payload,'$.project_id')=?1
               AND json_extract(payload,'$.view_id')=?2
               AND json_extract(payload,'$.action')=?3
               AND (?4 IS NULL OR json_extract(payload,'$.request_id')=?4)
             ORDER BY id DESC LIMIT 1",
                params![project, view, action, request, self.opened_through],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;
        row.map(|(id, json)| {
            let status = match serde_json::from_str::<AuditEvent>(&json)? {
                AuditEvent::MachineCommand {
                    decision: Some(status),
                    ..
                } => *status,
                AuditEvent::MachineCommand {
                    request_id,
                    action,
                    dispatch_intent: Some(intent),
                    ..
                } => CommandStatus {
                    request_id,
                    action,
                    outcome: CommandOutcome::Timeout,
                    reason: "gateway_interrupted".into(),
                    requested: intent.requested,
                    accepted: None,
                    unit: intent.unit,
                },
                _ => anyhow::bail!("invalid command audit record"),
            };
            Ok((u64::try_from(id)?, status))
        })
        .transpose()
    }

    /// Drop entries older than the retention cutoff.
    pub fn prune_retention(&self, retention_days: u64) -> anyhow::Result<()> {
        let mut conn = self.lock()?;
        let transaction = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        verify_chain(&transaction, Some(&self.mac))??;
        prune_retention(&transaction, retention_days, &self.mac)?;
        transaction.commit()?;
        Ok(())
    }

    /// Verify every audit row in id order against the authenticated chain.
    pub fn verify_chain(&self) -> Result<usize, ChainBroken> {
        let check = || -> anyhow::Result<_> {
            let mut conn = self.lock()?;
            let snapshot = conn.transaction()?;
            verify_chain(&snapshot, Some(&self.mac))
        };
        check()
            .map_err(|error| ChainBroken {
                first_bad_id: 0,
                expected_hash: "valid audit database".into(),
                found_hash: error.to_string(),
            })?
            .map(|count| count as usize)
    }

    fn lock(&self) -> anyhow::Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| anyhow::anyhow!("audit log sqlite lock poisoned"))
    }
}

fn init_schema(conn: &Connection, mac: &AuditMac) -> anyhow::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        INSERT OR IGNORE INTO meta (key, value) VALUES ('schema_version', '1');
        CREATE TABLE IF NOT EXISTS audit_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            ts_ms INTEGER NOT NULL,
            user TEXT,
            session_id TEXT,
            source_ip TEXT,
            kind TEXT NOT NULL,
            payload TEXT NOT NULL,
            prev_hash TEXT,
            hash TEXT NOT NULL DEFAULT '0000000000000000000000000000000000000000000000000000000000000000'
        );
        CREATE INDEX IF NOT EXISTS idx_audit_ts_user ON audit_log(ts_ms, user);
        CREATE INDEX IF NOT EXISTS idx_audit_kind ON audit_log(kind, ts_ms);
        CREATE INDEX IF NOT EXISTS idx_command_history ON audit_log(
            json_extract(payload,'$.project_id'), json_extract(payload,'$.view_id'),
            json_extract(payload,'$.action'), id)
            WHERE kind='MachineCommand';
        CREATE UNIQUE INDEX IF NOT EXISTS idx_command_decision ON audit_log(json_extract(payload,'$.request_id'))
            WHERE kind='MachineCommand' AND json_type(payload,'$.decision')='object';",
    )?;
    match schema_version(conn)?.as_str() {
        SCHEMA_VERSION => Ok(()),
        "1" => migrate_hash_chain(conn, mac),
        version => anyhow::bail!("unsupported audit schema version {version}"),
    }
}

fn schema_version(conn: &Connection) -> anyhow::Result<String> {
    Ok(conn.query_row(
        "SELECT value FROM meta WHERE key='schema_version'",
        [],
        |row| row.get(0),
    )?)
}

fn migrate_hash_chain(conn: &Connection, mac: &AuditMac) -> anyhow::Result<()> {
    let columns = conn
        .prepare("PRAGMA table_info(audit_log)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    let pre_hash = !columns
        .iter()
        .any(|column| column == "prev_hash" || column == "hash");
    anyhow::ensure!(
        !conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM meta WHERE key='retention_mac')",
            [],
            |row| row.get::<_, bool>(0)
        )?,
        "refusing audit schema downgrade"
    );
    if pre_hash {
        conn.execute_batch("ALTER TABLE audit_log ADD COLUMN prev_hash TEXT;
            ALTER TABLE audit_log ADD COLUMN hash TEXT NOT NULL DEFAULT '0000000000000000000000000000000000000000000000000000000000000000';")?;
    }
    anyhow::ensure!(
        !conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM audit_log WHERE id <= 0)",
            [],
            |row| row.get::<_, bool>(0)
        )?,
        "invalid legacy audit id"
    );
    let mut legacy_previous = None;
    let mut migrated = 0_u64;
    let mut last_id = 0_i64;
    let mut select = conn.prepare(
        "SELECT id, ts_ms, user, session_id, source_ip, kind, payload, prev_hash, hash
        FROM audit_log WHERE id > ?1 ORDER BY id LIMIT 512",
    )?;
    let mut update = conn.prepare("UPDATE audit_log SET prev_hash=?1,hash=?2 WHERE id=?3")?;
    let mut previous_hash = None;
    // Finish each bounded read before mutating the same table.
    loop {
        let rows = select
            .query_map([last_id], raw_row_from_sql)?
            .collect::<Result<Vec<_>, _>>()?;
        if rows.is_empty() {
            break;
        }
        for row in &rows {
            if !pre_hash {
                // Legacy retention may have removed a prefix. Check every surviving digest.
                let legacy = Sha256::new()
                    .chain_update(row.prev_hash.unwrap_or(ZERO_HASH))
                    .chain_update(canonical_bytes(row.prev_hash.as_ref(), row)?)
                    .finalize();
                anyhow::ensure!(
                    (migrated == 0 || row.prev_hash == legacy_previous) && legacy[..] == row.hash,
                    "invalid legacy audit digest at id {}",
                    row.id
                );
                legacy_previous = Some(row.hash);
            }
            let hash = compute_mac(mac, previous_hash.as_ref(), row)?
                .finalize()
                .into_bytes()
                .into();
            last_id = i64::try_from(row.id)?;
            update.execute(params![
                previous_hash.as_ref().map(encode_hash),
                encode_hash(&hash),
                last_id
            ])?;
            previous_hash = Some(hash);
            migrated += 1;
        }
    }
    conn.execute(
        "UPDATE meta SET value=?1 WHERE key='schema_version'",
        [SCHEMA_VERSION],
    )?;
    store_boundary(conn, mac, None)?;
    if migrated > 0 {
        if pre_hash {
            append_entry(
                conn,
                mac,
                now_ms(),
                None,
                None,
                None,
                AuditEvent::MigrationCompleted { rows: migrated },
            )?;
        }
        append_entry(
            conn,
            mac,
            now_ms(),
            None,
            None,
            None,
            AuditEvent::HmacMigrationCompleted {
                rows: migrated,
                notice:
                    "HMAC authentication begins at migration. Earlier history was unauthenticated."
                        .into(),
            },
        )?;
    }
    Ok(())
}

fn read_all(conn: &Connection) -> anyhow::Result<Vec<AuditEntry>> {
    let mut stmt = conn.prepare(
        "SELECT id, ts_ms, user, session_id, source_ip, payload, prev_hash, hash
         FROM audit_log
         ORDER BY ts_ms DESC, id DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        let payload: String = row.get(5)?;
        let prev_hash_text: Option<String> = row.get(6)?;
        let hash_text: String = row.get(7)?;
        let event = serde_json::from_str(&payload).map_err(|err| {
            rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(err))
        })?;
        let prev_hash = prev_hash_text
            .as_deref()
            .map(decode_hash)
            .transpose()
            .map_err(|err| {
                rusqlite::Error::FromSqlConversionFailure(
                    6,
                    rusqlite::types::Type::Text,
                    err.into(),
                )
            })?;
        let hash = decode_hash(&hash_text).map_err(|err| {
            rusqlite::Error::FromSqlConversionFailure(7, rusqlite::types::Type::Text, err.into())
        })?;
        Ok(AuditEntry {
            id: row.get::<_, i64>(0)? as u64,
            ts_ms: row.get::<_, i64>(1)? as u64,
            user: row.get(2)?,
            session_id: row.get(3)?,
            source_ip: row.get(4)?,
            prev_hash,
            hash,
            kind: event,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

fn append_entry(
    conn: &Connection,
    mac: &AuditMac,
    ts_ms: u64,
    user: Option<String>,
    session_id: Option<String>,
    source_ip: Option<String>,
    event: AuditEvent,
) -> anyhow::Result<AuditEntry> {
    i64::try_from(ts_ms)?;
    let payload = serde_json::to_string(&event)?;
    let kind = event.kind_name();
    let previous_hash = latest_hash(conn)?;
    let previous_hash_text = previous_hash.as_ref().map(encode_hash);
    conn.execute(
        "INSERT INTO audit_log (ts_ms, user, session_id, source_ip, kind, payload, prev_hash, hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            millis_to_i64(ts_ms),
            user,
            session_id,
            source_ip,
            kind,
            payload,
            previous_hash_text,
            encode_hash(&ZERO_HASH),
        ],
    )?;
    let id = conn.last_insert_rowid() as u64;
    let row = RawAuditRow {
        id,
        ts_ms,
        user: user.clone(),
        session_id: session_id.clone(),
        source_ip: source_ip.clone(),
        kind: kind.to_string(),
        payload,
        prev_hash: previous_hash,
        hash: ZERO_HASH,
    };
    let hash = compute_mac(mac, row.prev_hash.as_ref(), &row)?
        .finalize()
        .into_bytes()
        .into();
    conn.execute(
        "UPDATE audit_log SET hash = ?1 WHERE id = ?2",
        params![encode_hash(&hash), id as i64],
    )?;
    Ok(AuditEntry {
        id,
        ts_ms,
        user,
        session_id,
        source_ip,
        prev_hash: row.prev_hash,
        hash,
        kind: event,
    })
}

fn latest_hash(conn: &Connection) -> anyhow::Result<Option<[u8; 32]>> {
    let result = conn.query_row(
        "SELECT hash FROM audit_log ORDER BY id DESC LIMIT 1",
        [],
        |row| row.get::<_, String>(0),
    );
    match result {
        Ok(hash) => decode_hash(&hash).map(Some).map_err(anyhow::Error::msg),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(err) => Err(err.into()),
    }
}

#[derive(Debug, Clone)]
struct RawAuditRow {
    id: u64,
    ts_ms: u64,
    user: Option<String>,
    session_id: Option<String>,
    source_ip: Option<String>,
    kind: String,
    payload: String,
    prev_hash: Option<[u8; 32]>,
    hash: [u8; 32],
}

#[derive(Serialize)]
struct CanonicalAuditRow<'a> {
    id: u64,
    ts_ms: u64,
    user: &'a Option<String>,
    session_id: &'a Option<String>,
    source_ip: &'a Option<String>,
    kind: &'a str,
    payload: &'a str,
    prev_hash: Option<String>,
}

fn compute_mac(
    mac: &AuditMac,
    previous_hash: Option<&[u8; 32]>,
    row: &RawAuditRow,
) -> Result<AuditMac, serde_json::Error> {
    let mut digest = mac.clone();
    digest.update(previous_hash.unwrap_or(&ZERO_HASH));
    digest.update(&canonical_bytes(previous_hash, row)?);
    Ok(digest)
}

fn canonical_bytes(
    previous_hash: Option<&[u8; 32]>,
    row: &RawAuditRow,
) -> Result<Vec<u8>, serde_json::Error> {
    let canonical = CanonicalAuditRow {
        id: row.id,
        ts_ms: row.ts_ms,
        user: &row.user,
        session_id: &row.session_id,
        source_ip: &row.source_ip,
        kind: &row.kind,
        payload: &row.payload,
        prev_hash: previous_hash.map(encode_hash),
    };
    serde_json::to_vec(&canonical)
}

fn raw_row_from_sql(row: &rusqlite::Row<'_>) -> rusqlite::Result<RawAuditRow> {
    let prev_hash_text: Option<String> = row.get(7)?;
    let hash_text: String = row.get(8)?;
    let prev_hash = prev_hash_text
        .as_deref()
        .map(decode_hash)
        .transpose()
        .map_err(|err| {
            rusqlite::Error::FromSqlConversionFailure(7, rusqlite::types::Type::Text, err.into())
        })?;
    let hash = decode_hash(&hash_text).map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(8, rusqlite::types::Type::Text, err.into())
    })?;
    Ok(RawAuditRow {
        id: row.get::<_, i64>(0)? as u64,
        ts_ms: row.get::<_, i64>(1)? as u64,
        user: row.get(2)?,
        session_id: row.get(3)?,
        source_ip: row.get(4)?,
        kind: row.get(5)?,
        payload: row.get(6)?,
        prev_hash,
        hash,
    })
}

fn boundary_mac(mac: &AuditMac, boundary: &str) -> AuditMac {
    let mut digest = mac.clone();
    digest.update(b"OpenWebHMI audit retention v2:");
    digest.update(boundary.as_bytes());
    digest
}

fn store_boundary(
    conn: &Connection,
    mac: &AuditMac,
    previous: Option<[u8; 32]>,
) -> anyhow::Result<()> {
    let boundary = previous.as_ref().map(encode_hash).unwrap_or_default();
    let signature = boundary_mac(mac, &boundary).finalize().into_bytes().into();
    conn.execute("INSERT OR REPLACE INTO meta(key,value) VALUES ('retention_boundary',?1),('retention_mac',?2)",
        params![boundary,encode_hash(&signature)])?;
    Ok(())
}

fn broken(id: u64, reason: &str) -> ChainBroken {
    ChainBroken {
        first_bad_id: id,
        expected_hash: reason.into(),
        found_hash: "invalid".into(),
    }
}

fn verify_chain(
    conn: &Connection,
    mac: Option<&AuditMac>,
) -> anyhow::Result<Result<u64, ChainBroken>> {
    let version = schema_version(conn)?;
    anyhow::ensure!(
        version == SCHEMA_VERSION || (version == "1" && mac.is_none()),
        "audit schema {version} cannot be authenticated; migrate with the gateway first"
    );
    let boundary: String = if version == SCHEMA_VERSION {
        conn.query_row(
            "SELECT value FROM meta WHERE key='retention_boundary'",
            [],
            |row| row.get(0),
        )?
    } else {
        String::new()
    };
    let mut previous_hash = if boundary.is_empty() {
        None
    } else {
        Some(decode_hash(&boundary).map_err(anyhow::Error::msg)?)
    };
    let mut statement = conn.prepare(
        "SELECT id, ts_ms, user, session_id, source_ip, kind, payload, prev_hash, hash
        FROM audit_log ORDER BY id",
    )?;
    let mut rows = statement.query([])?;
    let mut count = 0;
    while let Some(record) = rows.next()? {
        let Ok(row) = raw_row_from_sql(record) else {
            return Ok(Err(broken(
                record.get::<_, i64>(0)? as u64,
                "valid audit row",
            )));
        };
        if !(count == 0 && version == "1") && row.prev_hash != previous_hash {
            return Ok(Err(broken(row.id, "linked predecessor")));
        }
        if let Some(mac) = mac
            && compute_mac(mac, previous_hash.as_ref(), &row)?
                .verify_slice(&row.hash)
                .is_err()
        {
            return Ok(Err(broken(row.id, "valid HMAC-SHA256")));
        }
        previous_hash = Some(row.hash);
        count += 1;
    }
    if let Some(mac) = mac {
        let signature: String = conn.query_row(
            "SELECT value FROM meta WHERE key='retention_mac'",
            [],
            |row| row.get(0),
        )?;
        if boundary_mac(mac, &boundary)
            .verify_slice(&decode_hash(&signature).map_err(anyhow::Error::msg)?)
            .is_err()
        {
            return Ok(Err(broken(0, "authenticated retention boundary")));
        }
    }
    Ok(Ok(count))
}

fn filter_entries(entries: Vec<AuditEntry>, query: &AuditQuery) -> Vec<AuditEntry> {
    entries
        .into_iter()
        .filter(|entry| {
            query.from_ts_ms.is_none_or(|from| entry.ts_ms >= from)
                && query.to_ts_ms.is_none_or(|to| entry.ts_ms <= to)
                && query.user.as_ref().is_none_or(|user| {
                    entry
                        .user
                        .as_ref()
                        .is_some_and(|entry_user| entry_user == user)
                })
                && (query.kinds.is_empty()
                    || query
                        .kinds
                        .iter()
                        .any(|kind| kind == entry.kind.kind_name()))
        })
        .collect()
}

fn prune_retention(conn: &Connection, retention_days: u64, mac: &AuditMac) -> anyhow::Result<()> {
    if retention_days == 0 {
        return Ok(());
    }
    let retention_ms = retention_days.saturating_mul(24 * 60 * 60 * 1000);
    let cutoff = now_ms().saturating_sub(retention_ms);
    // Expire only a contiguous prefix so retained rows keep their original MACs.
    let removed = conn.execute(
        "DELETE FROM audit_log WHERE id < (
        SELECT min(id) FROM audit_log WHERE ts_ms >= ?1)
        OR NOT EXISTS (SELECT 1 FROM audit_log WHERE ts_ms >= ?1)",
        [millis_to_i64(cutoff)],
    )?;
    if removed > 0 {
        let boundary: Option<String> = conn
            .query_row(
                "SELECT prev_hash FROM audit_log ORDER BY id LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        store_boundary(
            conn,
            mac,
            boundary
                .as_deref()
                .map(decode_hash)
                .transpose()
                .map_err(anyhow::Error::msg)?,
        )?;
    }
    Ok(())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
}

fn millis_to_i64(value: u64) -> i64 {
    value.min(i64::MAX as u64) as i64
}
