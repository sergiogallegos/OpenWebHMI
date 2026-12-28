use std::time::Duration;

use jsonwebtoken::{EncodingKey, Header, encode};
use openwebhmi_auth::{
    Permission, Role, SessionManager, UserError, UserPatch, UserStore, ViewAcl, can_write_in_view,
};
use rusqlite::Connection;
use tempfile::tempdir;

#[test]
fn draft_author_has_no_runtime_or_general_authoring_permissions() {
    let author = "DraftAuthor".parse::<Role>().unwrap();
    assert_eq!(author.as_str(), "DraftAuthor");
    for role in [author, Role::Administrator, Role::Designer] {
        assert!(role.allows(Permission::StageRevision));
    }
    for role in [Role::Operator, Role::Viewer] {
        assert!(!role.allows(Permission::StageRevision));
    }
    for permission in [
        Permission::ReadTags,
        Permission::WriteTags,
        Permission::ReadViews,
        Permission::AuthorProject,
        Permission::ManageUsers,
    ] {
        assert!(!author.allows(permission), "{permission:?}");
    }
    assert!(!can_write_in_view(&[author], None));
    let users = UserStore::memory().unwrap();
    let user = users
        .create_user("author", "fixture-only", vec![author])
        .unwrap();
    let manager = SessionManager::new(b"fixture-only".to_vec(), Duration::from_secs(60));
    let token = manager.issue_user(&user).unwrap();
    let session = manager.verify(&token).unwrap();
    assert_eq!(session.roles, vec![author]);
    assert!(users.session_guard(&session).unwrap().is_some());
}

#[test]
fn draft_author_must_be_standalone_on_assignment_storage_and_login() {
    let author = "DraftAuthor".parse::<Role>().unwrap();
    let directory = tempdir().unwrap();
    let path = directory.path().join("users.sqlite");
    let users = UserStore::open(&path).unwrap();
    let user = users
        .create_user("author", "fixture-only", vec![author])
        .unwrap();
    let secret = b"fixture-only";
    let manager = SessionManager::new(secret.to_vec(), Duration::from_secs(60));
    for role in [
        Role::Administrator,
        Role::Designer,
        Role::Operator,
        Role::Viewer,
        author,
    ] {
        let mixed = vec![role, author];
        assert!(!can_write_in_view(&mixed, None));
        assert!(
            users
                .create_user("other", "fixture-only", mixed.clone())
                .is_err()
        );
        assert!(
            users
                .upsert_user(UserPatch {
                    username: user.username.clone(),
                    password: None,
                    roles: mixed.clone(),
                })
                .is_err()
        );
        assert!(manager.issue(&user.id, &user.username, &mixed).is_err());
        let token = encode(&Header::default(), &serde_json::json!({
            "sub":user.id, "username":user.username, "roles":mixed, "iat":1, "exp":4102444800_u64,
        }), &EncodingKey::from_secret(secret)).unwrap();
        assert!(manager.verify(&token).is_err());
    }
    assert_eq!(users.list_users().unwrap(), vec![user]);
    Connection::open(path)
        .unwrap()
        .execute(
            r#"UPDATE users SET roles='["DraftAuthor","Administrator"]'"#,
            [],
        )
        .unwrap();
    assert!(users.find_by_username("author").is_err());
}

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
