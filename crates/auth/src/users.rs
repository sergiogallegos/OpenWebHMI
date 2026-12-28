//! SQLite-backed local user store.

use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

use base64::Engine;
use bcrypt::{DEFAULT_COST, hash, verify};
use rand::Rng;
use rusqlite::{Connection, OptionalExtension, params};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::roles::Role;
use crate::sessions::VerifiedSession;

/// User returned by the local user store.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct User {
    /// Stable user id.
    pub id: String,
    /// Login username.
    pub username: String,
    /// Assigned roles.
    pub roles: Vec<Role>,
    /// Persistent revision invalidating tokens after an account change.
    #[serde(default)]
    pub session_revision: i64,
}

/// User mutation payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserPatch {
    /// Login username.
    pub username: String,
    /// Optional new plaintext password.
    pub password: Option<String>,
    /// Assigned roles.
    pub roles: Vec<Role>,
}

/// Result of first-run admin bootstrap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootstrapAdmin {
    /// Admin user.
    pub user: User,
    /// Generated password to show exactly once, or `None` when the user already existed.
    pub generated_password: Option<String>,
}

/// SQLite-backed local user store.
#[derive(Clone)]
pub struct UserStore {
    state: Arc<Mutex<StoreState>>,
}

struct StoreState {
    conn: Connection,
    sessions: HashMap<String, CancellationToken>,
}

impl UserStore {
    /// Open or create a user store at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, UserError> {
        Self::init(Connection::open(path)?)
    }

    /// Open an in-memory user store.
    pub fn memory() -> Result<Self, UserError> {
        Self::init(Connection::open_in_memory()?)
    }

    /// Create a first-run admin if no users exist.
    pub fn bootstrap_admin(
        &self,
        override_password: Option<&str>,
    ) -> Result<BootstrapAdmin, UserError> {
        if let Some(user) = self.find_by_username("admin")? {
            return Ok(BootstrapAdmin {
                user,
                generated_password: None,
            });
        }
        if self.user_count()? > 0 {
            return Err(UserError::AdminMissing);
        }

        let password = override_password
            .map(ToOwned::to_owned)
            .unwrap_or_else(generate_password);
        let user = self.create_user("admin", &password, vec![Role::Administrator])?;
        Ok(BootstrapAdmin {
            user,
            generated_password: override_password.is_none().then_some(password),
        })
    }

    /// Create a user.
    pub fn create_user(
        &self,
        username: &str,
        password: &str,
        roles: Vec<Role>,
    ) -> Result<User, UserError> {
        validate_username(username)?;
        validate_roles(&roles)?;
        let password_hash = hash(password, DEFAULT_COST)?;
        Self::insert(&self.lock()?.conn, username, password_hash, roles)
    }

    fn insert(
        conn: &Connection,
        username: &str,
        password_hash: String,
        roles: Vec<Role>,
    ) -> Result<User, UserError> {
        let id = Uuid::new_v4().to_string();
        let roles_json = serde_json::to_string(&roles)?;
        conn.execute(
            "INSERT INTO users (id, username, password_hash, roles)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, username, password_hash, roles_json],
        )?;
        Ok(User {
            id,
            username: username.to_string(),
            roles,
            session_revision: 0,
        })
    }

    /// Upsert a user by username.
    pub fn upsert_user(&self, patch: UserPatch) -> Result<User, UserError> {
        self.upsert_user_if(patch, || true).map(|(user, _)| user)
    }

    /// Check authority after hashing, then return the saved and previous accounts for audit.
    /// The predicate runs under the store lock and must not reenter this store.
    pub fn upsert_user_if(
        &self,
        patch: UserPatch,
        authorized: impl FnOnce() -> bool,
    ) -> Result<(User, Option<User>), UserError> {
        validate_username(&patch.username)?;
        validate_roles(&patch.roles)?;
        let password_hash = patch
            .password
            .map(|password| hash(password, DEFAULT_COST))
            .transpose()?;
        let mut state = self.lock()?;
        if !authorized() {
            return Err(UserError::Revoked);
        }
        let Some((existing, _)) = Self::find_with_hash(&state.conn, &patch.username)? else {
            let password_hash = password_hash.ok_or(UserError::PasswordRequired)?;
            return Self::insert(&state.conn, &patch.username, password_hash, patch.roles)
                .map(|user| (user, None));
        };
        if password_hash.is_none() && patch.roles == existing.roles {
            return Ok((existing.clone(), Some(existing)));
        }
        let roles_json = serde_json::to_string(&patch.roles)?;
        let session_revision = state.conn.query_row(
            "UPDATE users SET password_hash = COALESCE(?1, password_hash), roles = ?2,
                session_revision = session_revision + 1 WHERE id = ?3 RETURNING session_revision",
            params![password_hash, roles_json, existing.id],
            |row| row.get(0),
        )?;
        if let Some(token) = state.sessions.remove(&existing.id) {
            token.cancel();
        }
        Ok((
            User {
                roles: patch.roles,
                session_revision,
                ..existing.clone()
            },
            Some(existing),
        ))
    }

    /// Delete a user by id.
    pub fn delete_user(&self, user_id: &str) -> Result<(), UserError> {
        self.delete_user_if(user_id, || true)
    }

    /// Recheck the caller's authority under the store lock before deleting an account.
    /// The predicate must not reenter this store.
    pub fn delete_user_if(
        &self,
        user_id: &str,
        authorized: impl FnOnce() -> bool,
    ) -> Result<(), UserError> {
        let mut state = self.lock()?;
        if !authorized() {
            return Err(UserError::Revoked);
        }
        state
            .conn
            .execute("DELETE FROM users WHERE id = ?1", params![user_id])?;
        if let Some(token) = state.sessions.remove(user_id) {
            token.cancel();
        }
        Ok(())
    }

    /// Check the signed identity and register for revocation under the same lock.
    pub fn session_guard(
        &self,
        session: &VerifiedSession,
    ) -> Result<Option<CancellationToken>, UserError> {
        let mut state = self.lock()?;
        let Some((user, _)) = Self::find_with_hash(&state.conn, &session.username)? else {
            return Ok(None);
        };
        if user.id != session.user_id
            || user.roles != session.roles
            || user.session_revision != session.session_revision
        {
            return Ok(None);
        }
        Ok(Some(
            state.sessions.entry(user.id).or_default().child_token(),
        ))
    }

    /// List users ordered by username.
    pub fn list_users(&self) -> Result<Vec<User>, UserError> {
        let state = self.lock()?;
        let mut stmt = state
            .conn
            .prepare("SELECT id, username, roles, session_revision FROM users ORDER BY username")?;
        let rows = stmt.query_map([], |row| {
            let roles_json: String = row.get(2)?;
            let roles = parse_roles_json(&roles_json)?;
            Ok(User {
                id: row.get(0)?,
                username: row.get(1)?,
                roles,
                session_revision: row.get(3)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Authenticate a username and password.
    pub fn authenticate(&self, username: &str, password: &str) -> Result<Option<User>, UserError> {
        let found = Self::find_with_hash(&self.lock()?.conn, username)?;
        let Some((user, password_hash)) = found else {
            return Ok(None);
        };
        if verify(password, &password_hash)? {
            Ok(Some(user))
        } else {
            Ok(None)
        }
    }

    /// Find a user by username.
    pub fn find_by_username(&self, username: &str) -> Result<Option<User>, UserError> {
        Self::find_with_hash(&self.lock()?.conn, username).map(|user| user.map(|(user, _)| user))
    }

    fn init(mut conn: Connection) -> Result<Self, UserError> {
        let transaction =
            conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE IF NOT EXISTS users (
                id TEXT PRIMARY KEY,
                username TEXT UNIQUE NOT NULL,
                password_hash TEXT NOT NULL,
                roles TEXT NOT NULL,
                session_revision INTEGER NOT NULL DEFAULT 0
            );",
        )?;
        if !transaction
            .prepare("SELECT * FROM users LIMIT 0")?
            .column_names()
            .contains(&"session_revision")
        {
            transaction.execute_batch(
                "ALTER TABLE users ADD COLUMN session_revision INTEGER NOT NULL DEFAULT 0",
            )?;
        }
        transaction.commit()?;
        Ok(Self {
            state: Arc::new(Mutex::new(StoreState {
                conn,
                sessions: HashMap::new(),
            })),
        })
    }

    fn user_count(&self) -> Result<u64, UserError> {
        let count: i64 = self
            .lock()?
            .conn
            .query_row("SELECT COUNT(*) FROM users", [], |row| row.get(0))?;
        Ok(count.max(0) as u64)
    }

    fn find_with_hash(
        conn: &Connection,
        username: &str,
    ) -> Result<Option<(User, String)>, UserError> {
        conn
            .query_row(
                "SELECT id, username, password_hash, roles, session_revision FROM users WHERE username = ?1",
                params![username],
                |row| {
                    let roles_json: String = row.get(3)?;
                    let roles = parse_roles_json(&roles_json)?;
                    Ok((
                        User {
                            id: row.get(0)?,
                            username: row.get(1)?,
                            roles,
                            session_revision: row.get(4)?,
                        },
                        row.get(2)?,
                    ))
                },
            )
            .optional()
            .map_err(Into::into)
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, StoreState>, UserError> {
        self.state.lock().map_err(|_| UserError::Poisoned)
    }
}

/// User-store error.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum UserError {
    /// The actor is no longer authorized to make this change.
    #[error("session revoked")]
    Revoked,
    /// SQLite error.
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    /// Bcrypt error.
    #[error(transparent)]
    Bcrypt(#[from] bcrypt::BcryptError),
    /// Serde error.
    #[error(transparent)]
    Serde(#[from] serde_json::Error),
    /// The first user store has users but no admin account.
    #[error("user store contains users but no admin account")]
    AdminMissing,
    /// New users require a password.
    #[error("password is required for a new user")]
    PasswordRequired,
    /// Username is invalid.
    #[error("username must be 1-64 ASCII alphanumeric, dot, underscore, or hyphen characters")]
    InvalidUsername,
    /// Roles list is empty.
    #[error("at least one role is required")]
    EmptyRoles,
    /// A draft author cannot also hold another role.
    #[error("DraftAuthor must be the only role")]
    MixedDraftAuthor,
    /// SQLite lock is poisoned.
    #[error("user-store sqlite lock poisoned")]
    Poisoned,
}

fn parse_roles_json(json: &str) -> Result<Vec<Role>, rusqlite::Error> {
    let roles = serde_json::from_str::<Vec<Role>>(json)
        .map_err(|err| rusqlite::Error::ToSqlConversionFailure(Box::new(err)))?;
    validate_roles(&roles).map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(err))
    })?;
    Ok(roles)
}

fn validate_username(username: &str) -> Result<(), UserError> {
    let valid = !username.is_empty()
        && username.len() <= 64
        && username
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'));
    if valid {
        Ok(())
    } else {
        Err(UserError::InvalidUsername)
    }
}

fn validate_roles(roles: &[Role]) -> Result<(), UserError> {
    if roles.is_empty() {
        Err(UserError::EmptyRoles)
    } else if !Role::valid_assignment(roles) {
        Err(UserError::MixedDraftAuthor)
    } else {
        Ok(())
    }
}

fn generate_password() -> String {
    let mut bytes = [0_u8; 18];
    rand::rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

impl FromStr for User {
    type Err = UserError;

    fn from_str(_s: &str) -> Result<Self, Self::Err> {
        Err(UserError::InvalidUsername)
    }
}
