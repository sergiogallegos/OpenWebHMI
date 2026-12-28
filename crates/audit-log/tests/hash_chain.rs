use openwebhmi_audit_log::{AuditEvent, AuditLog, AuditQuery, WriteSource};
use openwebhmi_protocol::{TagPath, TagValue};
use rusqlite::{Connection, params};
use sha2::Digest;

const KEY: &[u8] = b"fixture-0123456789abcdef0123456789abcdef";

#[test]
fn verifies_hundred_entry_hash_chain() {
    let log = AuditLog::memory().unwrap();
    append_events(&log, 100);

    assert_eq!(log.verify_chain().unwrap(), 100);
}

#[test]
fn detects_payload_tampering() {
    let tempdir = tempfile::tempdir().unwrap();
    let path = tempdir.path().join("audit.sqlite");
    let log = AuditLog::open(&path, 0, KEY).unwrap();
    append_events(&log, 100);

    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "UPDATE audit_log SET payload = ?1 WHERE id = 50",
        [r#"{"type":"AuthLogout","username":"mallory"}"#],
    )
    .unwrap();

    let broken = log.verify_chain().unwrap_err();
    assert_eq!(broken.first_bad_id, 50);
}

#[test]
fn detects_deleted_row() {
    let tempdir = tempfile::tempdir().unwrap();
    let path = tempdir.path().join("audit.sqlite");
    let log = AuditLog::open(&path, 0, KEY).unwrap();
    append_events(&log, 100);

    let conn = Connection::open(&path).unwrap();
    conn.execute("DELETE FROM audit_log WHERE id = 30", [])
        .unwrap();

    let broken = log.verify_chain().unwrap_err();
    assert_eq!(broken.first_bad_id, 31);
}

#[test]
fn detects_reordered_ids() {
    let tempdir = tempfile::tempdir().unwrap();
    let path = tempdir.path().join("audit.sqlite");
    let log = AuditLog::open(&path, 0, KEY).unwrap();
    append_events(&log, 100);

    let mut conn = Connection::open(&path).unwrap();
    let tx = conn.transaction().unwrap();
    tx.execute("UPDATE audit_log SET id = -5 WHERE id = 5", [])
        .unwrap();
    tx.execute("UPDATE audit_log SET id = 5 WHERE id = 6", [])
        .unwrap();
    tx.execute("UPDATE audit_log SET id = 6 WHERE id = -5", [])
        .unwrap();
    tx.commit().unwrap();

    let broken = log.verify_chain().unwrap_err();
    assert_eq!(broken.first_bad_id, 5);
}

#[test]
fn migrates_pre_hash_schema_and_records_migration_event() {
    let tempdir = tempfile::tempdir().unwrap();
    let path = tempdir.path().join("audit.sqlite");
    create_pre_hash_schema(&path);

    let log = AuditLog::open(&path, 0, KEY).unwrap();
    assert_eq!(log.verify_chain().unwrap(), 52);

    let mut query = AuditQuery::default();
    query.kinds = vec!["MigrationCompleted".into()];
    query.limit = 10;
    let (entries, total) = log.query(&query).unwrap();
    assert_eq!(total, 1);
    match &entries[0].kind {
        AuditEvent::MigrationCompleted { rows } => assert_eq!(*rows, 50),
        other => panic!("expected migration event, got {other:?}"),
    }

    query.kinds.clear();
    assert_eq!(log.query(&query).unwrap().1, 52);
}

fn append_events(log: &AuditLog, count: u64) {
    for idx in 0..count {
        let event = if idx % 2 == 0 {
            AuditEvent::AuthLogin {
                username: format!("user-{idx}"),
                success: true,
                reason: None,
            }
        } else {
            AuditEvent::TagWrite {
                path: TagPath::new(format!("driver/tag-{idx}")),
                value: TagValue::Int(idx as i64),
                success: true,
                source: WriteSource::WebSocket,
                error: None,
            }
        };
        log.append_at(1_000 + idx, Some(format!("user-{idx}")), None, None, event)
            .unwrap();
    }
}

fn create_pre_hash_schema(path: &std::path::Path) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "CREATE TABLE meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        INSERT INTO meta (key, value) VALUES ('schema_version', '1');
        CREATE TABLE audit_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            ts_ms INTEGER NOT NULL,
            user TEXT,
            session_id TEXT,
            source_ip TEXT,
            kind TEXT NOT NULL,
            payload TEXT NOT NULL
        );",
    )
    .unwrap();
    for idx in 0..50_u64 {
        let payload = serde_json::to_string(&AuditEvent::AuthLogin {
            username: format!("user-{idx}"),
            success: true,
            reason: None,
        })
        .unwrap();
        conn.execute(
            "INSERT INTO audit_log (ts_ms, user, session_id, source_ip, kind, payload)
             VALUES (?1, ?2, NULL, NULL, ?3, ?4)",
            params![
                1_000_i64 + idx as i64,
                format!("user-{idx}"),
                "AuthLogin",
                payload
            ],
        )
        .unwrap();
    }
}

#[test]
fn rejects_recomputed_legacy_digest_after_edit() {
    let tempdir = tempfile::tempdir().unwrap();
    let path = tempdir.path().join("audit.sqlite");
    let log = AuditLog::open(&path, 0, KEY).unwrap();
    append_events(&log, 1);
    let conn = Connection::open(&path).unwrap();
    replace_with_legacy_row(&conn);
    assert_eq!(log.verify_chain().unwrap_err().first_bad_id, 1);
}

fn replace_with_legacy_row(conn: &Connection) {
    let payload = r#"{"type":"AuthLogout","username":"mallory"}"#;
    let canonical = r#"{"id":1,"ts_ms":1000,"user":null,"session_id":null,"source_ip":null,"kind":"AuthLogout","payload":"{\"type\":\"AuthLogout\",\"username\":\"mallory\"}","prev_hash":null}"#;
    let hash = sha2::Sha256::new()
        .chain_update([0; 32])
        .chain_update(canonical)
        .finalize();
    assert_eq!(
        conn.execute(
            "UPDATE audit_log SET user=NULL,kind='AuthLogout',payload=?1,hash=?2 WHERE id=1",
            params![payload, openwebhmi_audit_log::encode_hash(&hash.into())]
        )
        .unwrap(),
        1
    );
}

#[test]
fn migrates_legacy_digest_once_and_rejects_wrong_key_before_retention() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("legacy.sqlite");
    let log = AuditLog::open(&path, 0, KEY).unwrap();
    append_events(&log, 1);
    drop(log);
    let conn = Connection::open(&path).unwrap();
    replace_with_legacy_row(&conn);
    conn.execute_batch(
        "DELETE FROM meta WHERE key LIKE 'retention_%';
        UPDATE meta SET value='1' WHERE key='schema_version';",
    )
    .unwrap();
    assert!(AuditLog::verify_file(&path, Some(KEY)).is_err());
    assert_eq!(AuditLog::verify_file(&path, None).unwrap().unwrap(), 1);
    let log = AuditLog::open(&path, 0, KEY).unwrap();
    assert_eq!(log.verify_chain().unwrap(), 2);
    let (entries, _) = log.query(&AuditQuery::default()).unwrap();
    assert!(
        matches!(&entries[0].kind, AuditEvent::HmacMigrationCompleted{rows:1,notice} if notice.contains("unauthenticated"))
    );
    assert_eq!(
        openwebhmi_audit_log::encode_hash(&entries[1].hash),
        "4efc982dc77f1c0431b94f1d76ce7ea25356104aa7572daab49d92e72e5c7549"
    );
    drop(log);
    assert!(AuditLog::open(&path, 1, &[7; 32]).is_err());
    let reopened = AuditLog::open(&path, 0, KEY).unwrap();
    assert_eq!(reopened.verify_chain().unwrap(), 2);
    conn.execute("UPDATE meta SET value='1' WHERE key='schema_version'", [])
        .unwrap();
    assert!(AuditLog::open(&path, 0, KEY).is_err());
}

#[test]
fn retention_preserves_anchored_head_and_authenticates_boundary() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("retained.sqlite");
    let log = AuditLog::open(&path, 0, KEY).unwrap();
    let mut anchors = Vec::new();
    log.write_anchor(&mut anchors).unwrap();
    assert!(anchors.is_empty());
    append_events(&log, 2);
    let head = log
        .append(
            None,
            None,
            None,
            AuditEvent::AuthLogout {
                username: "operator".into(),
            },
        )
        .unwrap();
    log.write_anchor(&mut anchors).unwrap();
    let line = format!("3 {}\n", openwebhmi_audit_log::encode_hash(&head.hash));
    assert_eq!(anchors, line.as_bytes());
    drop(log);
    let reopened = AuditLog::open(&path, 1, KEY).unwrap();
    assert_eq!(reopened.verify_chain().unwrap(), 1);
    reopened.write_anchor(&mut anchors).unwrap();
    assert_eq!(anchors, line.repeat(2).as_bytes());
    append_events(&reopened, 1);
    assert_eq!(AuditLog::verify_file(&path, Some(KEY)).unwrap().unwrap(), 2);
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "UPDATE meta SET value=hex(zeroblob(32)) WHERE key='retention_mac'",
        [],
    )
    .unwrap();
    assert!(reopened.write_anchor(&mut anchors).is_err());
    assert_eq!(anchors, line.repeat(2).as_bytes());
    assert!(AuditLog::open(&path, 1, KEY).is_err());
}

#[test]
fn interrupted_migration_and_append_roll_back_all_writes() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("legacy.sqlite");
    create_pre_hash_schema(&path);
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "INSERT INTO audit_log(ts_ms,kind,payload)
        SELECT a.ts_ms,a.kind,a.payload FROM audit_log a CROSS JOIN audit_log b LIMIT 500;
        CREATE TRIGGER interrupt_migration BEFORE UPDATE ON audit_log WHEN NEW.id=514
        BEGIN SELECT RAISE(ABORT,'interrupted migration'); END;",
    )
    .unwrap();
    assert!(AuditLog::open(&path, 0, KEY).is_err());
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM pragma_table_info('audit_log') WHERE name='hash'",
            [],
            |row| row.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    conn.execute_batch("DROP TRIGGER interrupt_migration")
        .unwrap();
    let log = AuditLog::open(&path, 0, KEY).unwrap();
    assert_eq!(log.verify_chain().unwrap(), 552);
    conn.execute_batch(
        "CREATE TRIGGER interrupt_append BEFORE UPDATE OF hash ON audit_log
        BEGIN SELECT RAISE(ABORT,'interrupted append'); END;",
    )
    .unwrap();
    assert!(
        log.append(
            None,
            None,
            None,
            AuditEvent::AuthLogout {
                username: "operator".into()
            }
        )
        .is_err()
    );
    assert_eq!(log.verify_chain().unwrap(), 552);
}
