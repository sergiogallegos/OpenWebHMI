//! Gateway-backed tag write sink for Python scripts.

use openwebhmi_audit_log::{AuditEvent, AuditLog, WriteSource};
use openwebhmi_driver_api::TagAddress;
use openwebhmi_protocol::{Quality, TagPath, TagValue};
use openwebhmi_scripting::{TagWriteError, TagWriteSink};
use openwebhmi_tag_engine::TagStore;
use tracing::warn;

use crate::project::{DriverHandles, WriteCommand, WriteEnqueueError};

/// Routes script writes through driver queues or the explicit `mem/` namespace.
#[derive(Clone)]
pub struct GatewayTagWriteSink {
    driver_handles: DriverHandles,
    memory_conflict: Option<String>,
    store: TagStore,
    audit_log: Option<AuditLog>,
}

impl GatewayTagWriteSink {
    /// Create a sink from the gateway's active driver handles and tag store.
    pub fn new(driver_handles: DriverHandles, store: TagStore) -> Self {
        Self::with_audit_log(driver_handles, store, None)
    }

    /// Create a sink with optional security audit logging.
    pub fn with_audit_log(
        driver_handles: DriverHandles,
        store: TagStore,
        audit_log: Option<AuditLog>,
    ) -> Self {
        // Embedded callers may provide handles without project validation.
        let memory_conflict = driver_handles
            .keys()
            .find(|id| id.as_str() == "mem" || id.starts_with("mem/"))
            .map(ToString::to_string);
        Self {
            driver_handles,
            memory_conflict,
            store,
            audit_log,
        }
    }

    fn reject(
        &self,
        path: &TagPath,
        value: TagValue,
        error: TagWriteError,
    ) -> Result<(), TagWriteError> {
        Self::audit(
            self.audit_log.as_ref(),
            path,
            value,
            false,
            Some(error.to_string()),
        );
        Err(error)
    }

    fn audit(
        audit_log: Option<&AuditLog>,
        path: &TagPath,
        value: TagValue,
        success: bool,
        error: Option<String>,
    ) {
        let Some(audit_log) = audit_log else {
            return;
        };
        if let Err(err) = audit_log.append(
            Some("script".to_string()),
            None,
            None,
            AuditEvent::TagWrite {
                path: path.clone(),
                value,
                success,
                source: WriteSource::Script,
                error,
            },
        ) {
            warn!(error = %err, "failed to append script tag-write audit event");
        }
    }
}

impl TagWriteSink for GatewayTagWriteSink {
    fn enqueue(&self, path: &TagPath, value: TagValue) -> Result<(), TagWriteError> {
        let Some((driver_id, address)) = split_tag_path(path) else {
            return self.reject(path, value, TagWriteError::InvalidPath(path.to_string()));
        };

        if driver_id == "mem" {
            if let Some(conflict) = &self.memory_conflict {
                return self.reject(
                    path,
                    value,
                    TagWriteError::Other(format!("driver '{conflict}' conflicts with memory tags")),
                );
            }
            self.store.publish(path, value.clone(), Quality::Good);
            Self::audit(self.audit_log.as_ref(), path, value, true, None);
            return Ok(());
        }

        let Some(driver) = self.driver_handles.get(driver_id) else {
            return self.reject(
                path,
                value,
                TagWriteError::UnknownDriver(driver_id.to_string()),
            );
        };

        let audit = self.audit_log.clone();
        let target = path.clone();
        let requested = value.clone();
        match driver.try_write_reporting(
            WriteCommand {
                address: TagAddress::new(address.to_string()),
                value: value.clone(),
            },
            move |result| {
                if let Some(audit) = audit {
                    tokio::task::spawn_blocking(move || {
                        Self::audit(
                            Some(&audit),
                            &target,
                            requested,
                            result.is_ok(),
                            result.err().map(String::from),
                        );
                    });
                } else if let Err(reason) = result {
                    warn!(%target, reason, "script write did not complete");
                }
            },
        ) {
            Ok(()) => Ok(()),
            Err(err) => {
                let write_error = match err {
                    WriteEnqueueError::Busy => TagWriteError::Busy(path.to_string()),
                    WriteEnqueueError::Closed => TagWriteError::Closed(path.to_string()),
                };
                self.reject(path, value, write_error)
            }
        }
    }
}

fn split_tag_path(path: &str) -> Option<(&str, &str)> {
    let (driver_id, address) = path.split_once('/')?;
    // Native addresses can contain meaningful slashes, including empty MQTT levels.
    if driver_id.trim().is_empty()
        || address.trim().is_empty()
        || (driver_id == "mem" && address.split('/').any(|part| part.trim().is_empty()))
    {
        return None;
    }
    Some((driver_id, address))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project;

    fn assert_routing_rejected(handles: DriverHandles, path: &str, expected: &str) {
        let store = TagStore::new();
        let audit = AuditLog::memory().unwrap();
        let sink = GatewayTagWriteSink::with_audit_log(handles, store.clone(), Some(audit.clone()));
        let target = TagPath::new(path);
        let result = sink.enqueue(&target, TagValue::Real(42.0));
        assert!(
            store.get(&target).is_none(),
            "unexpected publish to {path:?}"
        );
        assert_eq!(result.unwrap_err().to_string(), expected);
        let (entries, total) = audit
            .query(&openwebhmi_audit_log::AuditQuery::default())
            .unwrap();
        assert_eq!(total, 1);
        assert!(matches!(
            &entries[0].kind,
            AuditEvent::TagWrite {
                source: WriteSource::Script,
                success: false,
                path,
                value: TagValue::Real(42.0),
                error: Some(reason),
            } if path == &target && reason == expected
        ));
    }

    #[test]
    fn unknown_driver_never_creates_a_memory_tag() {
        assert_routing_rejected(
            DriverHandles::new(),
            "rockwel-1/Setpoint",
            "unknown driver 'rockwel-1'",
        );
    }

    #[test]
    fn malformed_paths_fail_without_publishing() {
        for path in [
            "Setpoint", "", "/a", " /a", "mem/", "mem/ ", "mem//a", "mem/a/ ", "plc/",
        ] {
            assert_routing_rejected(
                DriverHandles::new(),
                path,
                &format!("tag path '{path}' must be '<driver_id>/<address>' or 'mem/<name>'"),
            );
        }
    }

    #[test]
    fn ambiguous_memory_driver_fails_closed() {
        let driver = offline_handles(TagStore::new())
            .remove("rockwell-1")
            .unwrap();
        for id in ["mem", "mem/sub"] {
            let handles = DriverHandles::from([(id.into(), driver.clone())]);
            assert_routing_rejected(
                handles,
                &format!("{id}/Pressure"),
                &format!("driver '{id}' conflicts with memory tags"),
            );
        }
    }

    fn offline_handles(store: TagStore) -> DriverHandles {
        let project = project::load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/projects/phase1-demo/project.toml"
        ))
        .unwrap();
        // Enter without polling the runtime so the driver cannot connect.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let _guard = runtime.enter();
        project::spawn_project(project, store).unwrap()
    }

    #[test]
    fn offline_script_write_is_rejected_and_audited() {
        let store = TagStore::new();
        let handles = offline_handles(store.clone());
        let audit = AuditLog::memory().unwrap();
        let sink = GatewayTagWriteSink::with_audit_log(handles, store.clone(), Some(audit.clone()));
        let target = TagPath::new("rockwell-1/Pressure");
        let result = sink.enqueue(&target, TagValue::Real(42.0));

        let (entries, total) = audit
            .query(&openwebhmi_audit_log::AuditQuery::default())
            .unwrap();
        assert_eq!(total, 1);
        assert!(matches!(
            &entries[0].kind,
            AuditEvent::TagWrite {
                source: WriteSource::Script,
                success: false,
                path,
                value: TagValue::Real(42.0),
                error: Some(reason),
            } if path == &target && !reason.is_empty()
        ));
        assert!(matches!(result, Err(TagWriteError::Closed(_))));
        assert!(store.get(&target).is_none());
    }

    #[test]
    fn memory_paths_publish_to_store() {
        let store = TagStore::new();
        let sink = GatewayTagWriteSink::new(DriverHandles::new(), store.clone());

        sink.enqueue(&TagPath::new("mem/derived"), TagValue::Real(42.0))
            .unwrap();

        assert_eq!(
            store.get("mem/derived").unwrap().value,
            TagValue::Real(42.0)
        );
    }

    #[test]
    fn script_writes_append_audit_events() {
        let audit_log = AuditLog::memory().unwrap();
        let store = TagStore::new();
        let sink = GatewayTagWriteSink::with_audit_log(
            DriverHandles::new(),
            store,
            Some(audit_log.clone()),
        );

        sink.enqueue(&TagPath::new("mem/derived"), TagValue::Real(42.0))
            .unwrap();

        let (entries, total) = audit_log
            .query(&openwebhmi_audit_log::AuditQuery::default())
            .unwrap();
        assert_eq!(total, 1);
        assert!(matches!(
            &entries[0].kind,
            AuditEvent::TagWrite {
                source: WriteSource::Script,
                success: true,
                ..
            }
        ));
    }
}
