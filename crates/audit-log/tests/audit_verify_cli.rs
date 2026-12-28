use std::process::Command;

use openwebhmi_audit_log::{AuditEvent, AuditLog};
use rusqlite::Connection;

const KEY: &str = "test-audit-key-only-26753482097145689";
const KEY_ENV: &str = "OPENWEBHMI_AUDIT_HMAC_KEY";

fn verifier() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_audit-verify"));
    command.env_remove(KEY_ENV);
    command
}

#[test]
fn verification_does_not_create_missing_databases() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("absent.sqlite");
    let result = verifier().arg(&path).output().unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(!path.exists());
}

#[test]
fn without_a_key_only_linkage_is_checked() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("audit.sqlite");
    write_log(&path);
    let result = verifier().arg(&path).output().unwrap();
    assert!(result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stdout)
            .contains("linkage OK; authenticity not verified (no key)")
    );

    Connection::open(&path)
        .unwrap()
        .execute(
            "UPDATE audit_log SET prev_hash = hex(zeroblob(32)) WHERE id = 2",
            [],
        )
        .unwrap();
    let result = verifier().arg(&path).output().unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stdout).contains("BROKEN at id 2"));
}

#[test]
fn empty_journal_does_not_attest_to_any_rows() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("empty.sqlite");
    drop(AuditLog::open(&path, 0, KEY.as_bytes()).unwrap());
    let result = verifier().arg(&path).env(KEY_ENV, KEY).output().unwrap();
    assert!(result.status.success());
    assert!(String::from_utf8_lossy(&result.stdout).contains("No entries to authenticate"));

    let wrong = verifier()
        .arg(&path)
        .env(KEY_ENV, "incorrect-test-secret-123456789012345")
        .output()
        .unwrap();
    assert_eq!(wrong.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&wrong.stdout).contains("BROKEN retention boundary"));
}

#[test]
fn invalid_and_incorrect_keys_never_fall_back_to_linkage() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("audit.sqlite");
    write_log(&path);
    for (key, code) in [
        ("short-secret", 2),
        ("incorrect-test-secret-123456789012345", 1),
    ] {
        let result = verifier().arg(&path).env(KEY_ENV, key).output().unwrap();
        assert_eq!(result.status.code(), Some(code));
        assert!(!String::from_utf8_lossy(&result.stdout).contains(key));
        assert!(!String::from_utf8_lossy(&result.stderr).contains(key));
    }
}

#[test]
fn audit_verify_cli_reports_good_and_tampered_databases() {
    let tempdir = tempfile::tempdir().unwrap();
    let good_path = tempdir.path().join("good.sqlite");
    let tampered_path = tempdir.path().join("tampered.sqlite");

    write_log(&good_path);
    write_log(&tampered_path);
    Connection::open(&tampered_path)
        .unwrap()
        .execute(
            "UPDATE audit_log SET payload = ?1 WHERE id = 2",
            [r#"{"type":"AuthLogout","username":"mallory"}"#],
        )
        .unwrap();

    let good = verifier()
        .env(KEY_ENV, KEY)
        .arg(&good_path)
        .output()
        .unwrap();
    assert!(good.status.success());
    assert!(String::from_utf8_lossy(&good.stdout).contains("3 entries verified with HMAC-SHA256"));

    let override_key = verifier()
        .env(KEY_ENV, "wrong-key")
        .arg(&good_path)
        .arg(format!("--audit-hmac-key={KEY}"))
        .output()
        .unwrap();
    assert!(override_key.status.success());
    assert_eq!(override_key.stdout, good.stdout);

    let tampered = verifier()
        .args(["--audit-hmac-key", KEY])
        .arg(&tampered_path)
        .output()
        .unwrap();
    assert_eq!(tampered.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&tampered.stdout).contains("BROKEN at id 2"));
}

fn write_log(path: &std::path::Path) {
    let log = AuditLog::open(path, 0, KEY.as_bytes()).unwrap();
    for idx in 0..3 {
        log.append_at(
            1_000 + idx,
            Some(format!("user-{idx}")),
            None,
            None,
            AuditEvent::AuthLogin {
                username: format!("user-{idx}"),
                success: true,
                reason: None,
            },
        )
        .unwrap();
    }
}
