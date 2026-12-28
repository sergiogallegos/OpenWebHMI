//! Gateway-backed tag write sink for Python scripts.

use openwebhmi_audit_log::{AuditEvent, AuditLog, WriteSource};
use openwebhmi_driver_api::TagAddress;
use openwebhmi_protocol::{Quality, TagPath, TagValue};
use openwebhmi_scripting::{TagWriteError, TagWriteSink};
use openwebhmi_tag_engine::TagStore;
use tracing::warn;

use crate::project::{DriverHandles, WriteCommand, WriteEnqueueError};

/// Routes script-driven tag writes through driver queues or memory tags.
#[derive(Clone)]
pub struct GatewayTagWriteSink {
    driver_handles: DriverHandles,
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
        Self {
            driver_handles,
            store,
            audit_log,
        }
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
            self.store.publish(path, value.clone(), Quality::Good);
            Self::audit(self.audit_log.as_ref(), path, value, true, None);
            return Ok(());
        };

        let Some(driver) = self.driver_handles.get(driver_id) else {
            self.store.publish(path, value.clone(), Quality::Good);
            Self::audit(self.audit_log.as_ref(), path, value, true, None);
            return Ok(());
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
                Self::audit(
                    self.audit_log.as_ref(),
                    path,
                    value,
                    false,
                    Some(write_error.to_string()),
                );
                Err(write_error)
            }
        }
    }
}

fn split_tag_path(path: &str) -> Option<(&str, &str)> {
    let (driver_id, address) = path.split_once('/')?;
    (!driver_id.is_empty() && !address.is_empty()).then_some((driver_id, address))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project;

    #[test]
    fn offline_script_write_is_rejected_and_audited() {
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
        let store = TagStore::new();
        let handles = project::spawn_project(project, store.clone()).unwrap();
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
