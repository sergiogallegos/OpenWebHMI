//! Admission limits and in-memory login attempt tracking.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio::time::Instant;

const MAX_LOGIN_KEYS: usize = 4096;

/// Resource limits for the gateway's WebSocket listener.
#[derive(Debug, Clone, Copy, clap::Args)]
pub struct WebSocketLimits {
    /// Maximum simultaneous connections, including unauthenticated handshakes.
    #[arg(long, default_value_t = Self::default().max_connections, value_parser = clap::value_parser!(u32).range(1..))]
    pub max_connections: u32,
    /// Maximum size in bytes of an incoming WebSocket message or frame.
    #[arg(long, default_value_t = Self::default().max_message_bytes, value_parser = clap::value_parser!(u32).range(1..))]
    pub max_message_bytes: u32,
    /// Maximum active subscriptions of all kinds per WebSocket connection.
    #[arg(long, default_value_t = Self::default().max_subscriptions_per_connection, value_parser = clap::value_parser!(u32).range(1..))]
    pub max_subscriptions_per_connection: u32,
    /// Failed logins per source IP and username before a temporary lockout.
    #[arg(long, default_value_t = Self::default().login_max_attempts, value_parser = clap::value_parser!(u32).range(1..))]
    pub login_max_attempts: u32,
    /// Length in seconds of the login failure window and temporary lockout.
    #[arg(long, default_value_t = Self::default().login_lockout_secs, value_parser = clap::value_parser!(u32).range(1..))]
    pub login_lockout_secs: u32,
    /// Seconds allowed for TLS, WebSocket upgrade, and authentication combined.
    #[arg(long, default_value_t = Self::default().handshake_timeout_secs, value_parser = clap::value_parser!(u32).range(1..))]
    pub handshake_timeout_secs: u32,
}

impl Default for WebSocketLimits {
    fn default() -> Self {
        Self {
            max_connections: 50,
            max_message_bytes: 4 * 1024 * 1024,
            max_subscriptions_per_connection: 2048,
            login_max_attempts: 5,
            login_lockout_secs: 60,
            handshake_timeout_secs: 30,
        }
    }
}

impl WebSocketLimits {
    pub(super) fn validate(self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.max_connections > 0 && self.max_connections as usize <= Semaphore::MAX_PERMITS,
            "--max-connections must be between 1 and {}",
            Semaphore::MAX_PERMITS
        );
        anyhow::ensure!(
            self.max_message_bytes > 0
                && self.max_subscriptions_per_connection > 0
                && self.login_max_attempts > 0
                && self.login_lockout_secs > 0
                && self.handshake_timeout_secs > 0,
            "WebSocket resource limits must be positive"
        );
        Ok(())
    }

    pub(super) fn handshake_timeout(self) -> Duration {
        Duration::from_secs(self.handshake_timeout_secs.into())
    }
}

#[derive(Default)]
struct LoginWindow {
    failures: u32,
    pending: u32,
    expires_at: Option<Instant>,
}

impl LoginWindow {
    fn expire(&mut self, now: Instant) {
        if self.expires_at.is_some_and(|expires_at| now >= expires_at) {
            self.failures = 0;
            self.expires_at = None;
        }
    }
}

type LoginKey = (IpAddr, String);

#[derive(Default)]
struct LoginState {
    windows: HashMap<LoginKey, LoginWindow>,
    pending: u32,
    last_cleanup: Option<Instant>,
}

pub(super) struct LoginLimiter {
    limits: WebSocketLimits,
    state: Mutex<LoginState>,
}

pub(super) enum LoginRejection {
    Locked,
    Busy,
}

impl LoginLimiter {
    pub(super) fn new(limits: WebSocketLimits) -> Arc<Self> {
        Arc::new(Self {
            limits,
            state: Mutex::default(),
        })
    }

    pub(super) fn begin(
        self: &Arc<Self>,
        ip: IpAddr,
        username: &str,
    ) -> Result<LoginAttempt, LoginRejection> {
        let mut state = self.state.lock().map_err(|_| LoginRejection::Busy)?;
        let now = Instant::now();
        let key = (ip, username.to_owned());
        if let Some(window) = state.windows.get_mut(&key) {
            window.expire(now);
            if window.failures >= self.limits.login_max_attempts {
                return Err(LoginRejection::Locked);
            }
            if window.pending >= self.limits.login_max_attempts - window.failures {
                return Err(LoginRejection::Busy);
            }
        } else if state.windows.len() >= MAX_LOGIN_KEYS {
            if state
                .last_cleanup
                .is_none_or(|last| now - last >= Duration::from_secs(1))
            {
                state.windows.retain(|_, window| {
                    window.expire(now);
                    window.pending > 0 || window.failures > 0
                });
                state.last_cleanup = Some(now);
            }
            if state.windows.len() >= MAX_LOGIN_KEYS {
                return Err(LoginRejection::Busy);
            }
        }
        // A timed-out connection can leave a blocking verification running.
        if state.pending >= self.limits.max_connections {
            return Err(LoginRejection::Busy);
        }
        state.windows.entry(key.clone()).or_default().pending += 1;
        state.pending += 1;
        Ok(LoginAttempt {
            limiter: self.clone(),
            key: Some(key),
        })
    }
}

pub(super) struct LoginAttempt {
    limiter: Arc<LoginLimiter>,
    key: Option<LoginKey>,
}

impl LoginAttempt {
    /// Release the reservation and report whether this failure starts a lockout.
    pub(super) fn finish(mut self, success: bool) -> bool {
        self.release(Some(success))
    }

    fn release(&mut self, success: Option<bool>) -> bool {
        let Some(key) = self.key.take() else {
            return false;
        };
        let Ok(mut state) = self.limiter.state.lock() else {
            return false;
        };
        state.pending -= 1;
        let Some(window) = state.windows.get_mut(&key) else {
            return false;
        };
        window.pending -= 1;
        let now = Instant::now();
        window.expire(now);
        let mut locked = false;
        match success {
            Some(true) => {
                window.failures = 0;
                window.expires_at = None;
            }
            Some(false) => {
                window.failures += 1;
                locked = window.failures == self.limiter.limits.login_max_attempts;
                if window.failures == 1 || locked {
                    let duration =
                        Duration::from_secs(self.limiter.limits.login_lockout_secs.into());
                    window.expires_at = Some(now + duration);
                }
            }
            None => {}
        }
        if window.pending == 0 && window.failures == 0 {
            state.windows.remove(&key);
        }
        locked
    }
}

impl Drop for LoginAttempt {
    fn drop(&mut self) {
        self.release(None);
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn login_lockout_expires_and_success_clears_failures() {
        let limiter = LoginLimiter::new(WebSocketLimits {
            login_max_attempts: 2,
            login_lockout_secs: 10,
            ..WebSocketLimits::default()
        });
        let host = Ipv4Addr::LOCALHOST.into();
        let other_host = Ipv4Addr::new(127, 0, 0, 2).into();
        let check_password = |success| {
            limiter
                .begin(host, "operator")
                .ok()
                .unwrap()
                .finish(success)
        };

        assert!(!check_password(false));
        assert!(!check_password(true));
        assert!(!check_password(false));
        tokio::time::advance(Duration::from_secs(9)).await;
        assert!(check_password(false));
        assert!(limiter.begin(other_host, "operator").is_ok());
        assert!(limiter.begin(host, "engineer").is_ok());
        tokio::time::advance(Duration::from_secs(9)).await;
        assert!(matches!(
            limiter.begin(host, "operator"),
            Err(LoginRejection::Locked)
        ));
        tokio::time::advance(Duration::from_secs(1)).await;
        assert!(!check_password(false));
    }

    #[test]
    fn verification_requires_a_key_reservation_and_a_free_worker_slot() {
        let limiter = LoginLimiter::new(WebSocketLimits {
            max_connections: 2,
            login_max_attempts: 1,
            ..WebSocketLimits::default()
        });
        let host = Ipv4Addr::LOCALHOST.into();
        let operator = limiter.begin(host, "operator").ok().unwrap();
        assert!(matches!(
            limiter.begin(host, "operator"),
            Err(LoginRejection::Busy)
        ));
        let engineer = limiter.begin(host, "engineer").ok().unwrap();
        assert!(matches!(
            limiter.begin(host, "viewer"),
            Err(LoginRejection::Busy)
        ));
        drop(engineer);
        assert!(limiter.begin(host, "viewer").is_ok());
        assert!(operator.finish(false));
        assert!(matches!(
            limiter.begin(host, "operator"),
            Err(LoginRejection::Locked)
        ));
    }
}
