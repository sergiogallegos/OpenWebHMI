//! JWT session issuing and verification.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};

use crate::roles::Role;
use crate::users::User;

/// JWT claims used by OpenWebHMI sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionClaims {
    /// Subject user id.
    pub sub: String,
    /// Username.
    pub username: String,
    /// Role names.
    pub roles: Vec<Role>,
    /// Account revision when authenticated. Older accounts and tokens start at zero.
    #[serde(default)]
    pub session_revision: i64,
    /// Issued-at Unix epoch seconds.
    pub iat: u64,
    /// Expiration Unix epoch seconds.
    pub exp: u64,
}

/// Verified session data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedSession {
    /// User id.
    pub user_id: String,
    /// Username.
    pub username: String,
    /// Roles assigned to this session.
    pub roles: Vec<Role>,
    /// Revision that must still match the stored account.
    pub session_revision: i64,
}

/// JWT issue/verify helper.
#[derive(Clone)]
pub struct SessionManager {
    secret: Vec<u8>,
    ttl: Duration,
}

impl SessionManager {
    /// Create a session manager.
    pub fn new(secret: impl Into<Vec<u8>>, ttl: Duration) -> Self {
        Self {
            secret: secret.into(),
            ttl,
        }
    }

    /// Issue a signed JWT for an initial, unmodified account.
    pub fn issue(
        &self,
        user_id: &str,
        username: &str,
        roles: &[Role],
    ) -> Result<String, SessionError> {
        self.issue_user(&User {
            id: user_id.to_owned(),
            username: username.to_owned(),
            roles: roles.to_vec(),
            session_revision: 0,
        })
    }

    /// Issue a JWT bound to the account revision that passed authentication.
    pub fn issue_user(&self, user: &User) -> Result<String, SessionError> {
        if !Role::valid_assignment(&user.roles) {
            return Err(SessionError::InvalidRoles);
        }
        let iat = now_epoch_seconds();
        let claims = SessionClaims {
            sub: user.id.clone(),
            username: user.username.clone(),
            roles: user.roles.clone(),
            session_revision: user.session_revision,
            iat,
            exp: iat.saturating_add(self.ttl.as_secs()),
        };
        Ok(encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(&self.secret),
        )?)
    }

    /// Verify a signed JWT and return its session.
    pub fn verify(&self, token: &str) -> Result<VerifiedSession, SessionError> {
        self.verify_with_lifetime(token).map(|(session, _)| session)
    }

    /// Verify a token and return the time left until its signed expiration.
    /// A reconnect must use this remaining lifetime instead of restarting the TTL.
    pub fn verify_with_lifetime(
        &self,
        token: &str,
    ) -> Result<(VerifiedSession, Duration), SessionError> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 0;
        let data =
            decode::<SessionClaims>(token, &DecodingKey::from_secret(&self.secret), &validation)?;
        if !Role::valid_assignment(&data.claims.roles) {
            return Err(SessionError::InvalidRoles);
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| SessionError::Expired)?;
        let lifetime = Duration::from_secs(data.claims.exp)
            .checked_sub(now)
            .filter(|remaining| !remaining.is_zero())
            .ok_or(SessionError::Expired)?;
        Ok((
            VerifiedSession {
                user_id: data.claims.sub,
                username: data.claims.username,
                roles: data.claims.roles,
                session_revision: data.claims.session_revision,
            },
            lifetime,
        ))
    }
}

/// Session error.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SessionError {
    /// The token's role assignment is invalid.
    #[error("invalid role assignment")]
    InvalidRoles,
    /// The session has no remaining lifetime.
    #[error("session expired")]
    Expired,
    /// JWT library error.
    #[error(transparent)]
    Jwt(#[from] jsonwebtoken::errors::Error),
}

fn now_epoch_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
