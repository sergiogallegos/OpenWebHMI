//! Authenticated, revision-pinned observations of a single running project.
use super::{AuthContext, ProjectStore, ScriptEvent, TagStore};
use crate::project::{DriverHandles, DriverHealth};
use openwebhmi_protocol::{DiagnosticReport, SignalDiagnostic};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{Semaphore, broadcast, watch};

const LIMIT: usize = 256;

#[derive(Clone)]
pub(super) struct Sources {
    monitor: Option<DriverHealth>,
    failures: Option<watch::Receiver<u64>>,
    checks: Arc<Semaphore>,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            monitor: None,
            failures: None,
            checks: Arc::new(Semaphore::new(4)),
        }
    }
}

impl AuthContext {
    /// Include the read-only input service in diagnostic driver slots.
    pub fn set_monitor_health(&mut self, monitor: Option<DriverHealth>) {
        self.diagnostics.monitor = monitor;
    }

    /// Monitor errors independently of collection. Lag invalidates the count until restart.
    pub fn observe_script_errors(
        &mut self,
        mut events: broadcast::Receiver<ScriptEvent>,
    ) -> impl Future<Output = ()> + use<> {
        let (sender, receiver) = watch::channel(0u64);
        self.diagnostics.failures = Some(receiver);
        let selected = self.deployment_project.clone();
        async move {
            while let Ok(event) = events.recv().await {
                if let ScriptEvent::Error { project_id, .. } = event
                    && selected.as_ref() == Some(&project_id)
                {
                    sender.send_modify(|count| *count = count.saturating_add(1));
                }
            }
        }
    }
}

pub(super) fn driver_health(
    handles: &DriverHandles,
    monitor: Option<DriverHealth>,
) -> Vec<DriverHealth> {
    let mut sorted: Vec<_> = handles.iter().collect();
    sorted.sort_unstable_by_key(|(id, _)| id.as_str());
    sorted
        .into_iter()
        .map(|(_, handle)| handle.health())
        .chain(monitor)
        .collect()
}

impl Sources {
    pub(super) async fn collect(
        &self,
        projects: &ProjectStore,
        tags: &TagStore,
        drivers: &DriverHandles,
        id: &str,
        expected: (u64, u64),
    ) -> Result<DiagnosticReport, &'static str> {
        if drivers.len() + usize::from(self.monitor.is_some()) > LIMIT {
            return Err("too_large");
        }
        let permit = self
            .checks
            .clone()
            .try_acquire_owned()
            .map_err(|_| "unavailable")?;
        let projects = projects.clone();
        let id = id.to_owned();
        let tags = tags.clone();
        let drivers = driver_health(drivers, self.monitor.clone());
        let failures = self.failures.clone();
        let task = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            projects
                .observe_revision(&id, |mut project, generation| {
                    if (project.version, generation) != expected {
                        return Err("revision_conflict");
                    }
                    if project.tags.len() > LIMIT {
                        return Err("too_large");
                    }
                    project
                        .tags
                        .sort_unstable_by(|left, right| left.path.cmp(&right.path));
                    let observed_at_ms = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_err(|_| "unavailable")?
                        .as_millis()
                        .try_into()
                        .map_err(|_| "unavailable")?;
                    let signals = tags.is_healthy().then(|| {
                        project
                            .tags
                            .iter()
                            .map(|tag| {
                                let history = tags.quality_history(tag.path.as_str());
                                SignalDiagnostic {
                                    quality: history.map(|(quality, _)| quality),
                                    changes: history.map_or(0, |(_, count)| count),
                                }
                            })
                            .collect()
                    });
                    let drivers = (!drivers.is_empty() || project.tags.is_empty())
                        .then(|| drivers.iter().map(DriverHealth::is_connected).collect());
                    let script_failures = failures
                        .and_then(|counter| counter.has_changed().ok().map(|_| *counter.borrow()));
                    Ok(DiagnosticReport {
                        version: project.version,
                        generation,
                        observed_at_ms,
                        drivers,
                        signals,
                        script_failures,
                    })
                })
                .map_err(|_| "unavailable")?
        });
        tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .map_err(|_| "unavailable")?
            .map_err(|_| "unavailable")?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openwebhmi_auth::{SessionManager, UserStore};
    use openwebhmi_protocol::{Quality, TagValue};

    #[tokio::test]
    async fn diagnostics_count_only_selected_errors_and_signal_transitions() {
        let root = tempfile::tempdir().unwrap();
        let projects = ProjectStore::open(root.path()).unwrap();
        std::fs::create_dir_all(root.path().join("demo/views")).unwrap();
        std::fs::write(
            root.path().join("demo/project.toml"),
            r#"schema_version = 1
name = "Demo"
[[drivers]]
id = "device"
type = "modbus"
[drivers.config]
[[tags]]
driver = "device"
path = "device/private"
address = "pressure"
"#,
        )
        .unwrap();
        let mut auth = AuthContext::new(
            UserStore::memory().unwrap(),
            SessionManager::new(b"diagnostics-test".to_vec(), Duration::from_secs(60)),
        )
        .with_deployment_project("demo".into());
        let (sender, receiver) = broadcast::channel(2);
        let observer = tokio::spawn(auth.observe_script_errors(receiver));
        let mut count = auth.diagnostics.failures.clone().unwrap();
        let event = |id: &str| ScriptEvent::Error {
            project_id: id.into(),
            script_id: "private".into(),
            message: "private".into(),
        };
        sender.send(event("other")).unwrap();
        sender.send(event("demo")).unwrap();
        count.changed().await.unwrap();
        let tags = TagStore::new();
        tags.publish(
            "device/private",
            TagValue::String("private".into()),
            Quality::Good,
        );
        tags.invalidate("device/private", Quality::Stale, "private");
        let handles = DriverHandles::new();
        let sample = || {
            auth.diagnostics
                .collect(&projects, &tags, &handles, "demo", (0, 0))
        };
        let report = sample().await.unwrap();
        assert_eq!(report.script_failures, Some(1));
        assert!(!serde_json::to_string(&report).unwrap().contains("private"));
        assert_eq!(
            report.signals.unwrap(),
            vec![SignalDiagnostic {
                quality: Some(Quality::Stale),
                changes: 1
            }]
        );
        assert_eq!(tags.updates_total(), 2);
        drop(sender);
        observer.await.unwrap();
        assert!(sample().await.unwrap().script_failures.is_none());
    }
}
