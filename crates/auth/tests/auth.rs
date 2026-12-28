use std::time::Duration;

use jsonwebtoken::{EncodingKey, Header, encode};
use openwebhmi_auth::{
    Permission, Role, SessionManager, UserError, UserPatch, UserStore, ViewAcl, can_write_in_view,
};
use rusqlite::Connection;
use tempfile::tempdir;

#[test]
fn password_reset_revokes_legacy_sessions_across_restart() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("users.sqlite");
    Connection::open(&path)
        .unwrap()
        .execute_batch(
            r#"CREATE TABLE users (
            id TEXT PRIMARY KEY, username TEXT UNIQUE NOT NULL,
            password_hash TEXT NOT NULL, roles TEXT NOT NULL
        );
        INSERT INTO users VALUES ('legacy-id', 'alice', 'unused', '["Operator"]');"#,
        )
        .unwrap();
    let users = UserStore::open(&path).unwrap();
    let secret = b"fixture-only";
    let sessions = SessionManager::new(secret.to_vec(), Duration::from_secs(60));
    let legacy = encode(&Header::default(), &serde_json::json!({
        "sub":"legacy-id", "username":"alice", "roles":["Operator"], "iat":1, "exp":4102444800_u64,
    }), &EncodingKey::from_secret(secret)).unwrap();
    let old = sessions.verify(&legacy).unwrap();
    let sockets = [
        users.session_guard(&old).unwrap().unwrap(),
        users.session_guard(&old).unwrap().unwrap(),
    ];
    let mut patch = UserPatch {
        username: "alice".into(),
        password: None,
        roles: vec![Role::Operator],
    };
    users.upsert_user(patch.clone()).unwrap();
    assert!(sockets.iter().all(|token| !token.is_cancelled()));
    patch.password = Some("new-test-password".into());
    users.upsert_user(patch).unwrap();
    assert!(sockets.iter().all(|token| token.is_cancelled()));
    drop(users);

    let users = UserStore::open(&path).unwrap();
    assert!(users.session_guard(&old).unwrap().is_none());
    let current = users
        .authenticate("alice", "new-test-password")
        .unwrap()
        .unwrap();
    let issued = sessions.issue_user(&current).unwrap();
    let verified = sessions.verify(&issued).unwrap();
    let socket = users.session_guard(&verified).unwrap().unwrap();
    let stale = || !sockets[0].is_cancelled();
    let update = UserPatch {
        username: current.username.clone(),
        password: None,
        roles: vec![Role::Viewer],
    };
    assert!(matches!(
        users.upsert_user_if(update, stale),
        Err(UserError::Revoked)
    ));
    assert!(matches!(
        users.delete_user_if(&current.id, stale),
        Err(UserError::Revoked)
    ));
    assert_eq!(users.find_by_username("alice").unwrap().unwrap(), current);
    assert!(!socket.is_cancelled());
    users.delete_user(&current.id).unwrap();
    assert!(socket.is_cancelled());
    assert!(users.session_guard(&verified).unwrap().is_none());
}

#[test]
fn bcrypt_round_trip_accepts_right_password_and_rejects_wrong_password() {
    let store = UserStore::memory().unwrap();
    store
        .create_user(
            "alice",
            "correct horse battery staple",
            vec![Role::Operator],
        )
        .unwrap();

    assert!(
        store
            .authenticate("alice", "correct horse battery staple")
            .unwrap()
            .is_some()
    );
    assert!(store.authenticate("alice", "wrong").unwrap().is_none());
}

#[test]
fn jwt_issue_verify_rejects_tampered_and_expired_tokens() {
    let manager = SessionManager::new(b"secret".to_vec(), Duration::from_secs(60));
    let token = manager
        .issue("user-1", "alice", &[Role::Administrator])
        .unwrap();
    let session = manager.verify(&token).unwrap();
    assert_eq!(session.user_id, "user-1");
    assert_eq!(session.roles, vec![Role::Administrator]);

    let mut tampered = token.clone();
    tampered.push('x');
    assert!(manager.verify(&tampered).is_err());

    let expired = SessionManager::new(b"secret".to_vec(), Duration::from_secs(0))
        .issue("user-1", "alice", &[Role::Viewer])
        .unwrap();
    assert!(manager.verify(&expired).is_err());
}

#[test]
fn acl_operator_write_defaults_to_allowed_but_can_be_restricted() {
    assert!(Role::Operator.allows(Permission::WriteTags));
    assert!(can_write_in_view(&[Role::Operator], None));
    assert!(!can_write_in_view(
        &[Role::Operator],
        Some(&ViewAcl {
            allowed_roles: Some(vec![Role::Designer])
        })
    ));
    assert!(can_write_in_view(
        &[Role::Designer],
        Some(&ViewAcl {
            allowed_roles: Some(vec![Role::Designer])
        })
    ));
}

#[test]
fn bootstrap_admin_creates_once_and_upsert_preserves_existing_without_password() {
    let store = UserStore::memory().unwrap();
    let admin = store.bootstrap_admin(Some("admin-pass")).unwrap();
    assert_eq!(admin.user.username, "admin");
    assert_eq!(admin.generated_password, None);

    let updated = store
        .upsert_user(UserPatch {
            username: "admin".into(),
            password: None,
            roles: vec![Role::Administrator, Role::Designer],
        })
        .unwrap();
    assert_eq!(updated.roles, vec![Role::Administrator, Role::Designer]);
    assert!(
        store
            .bootstrap_admin(None)
            .unwrap()
            .generated_password
            .is_none()
    );
}
