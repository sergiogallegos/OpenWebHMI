use openwebhmi_audit_log::{AuditEvent, AuditLog, AuditQuery, CommandIntent, WriteSource};
use openwebhmi_protocol::{CommandOutcome, CommandStatus, TagPath, TagValue};

#[test]
fn interrupted_command_is_visible_only_after_restart_without_rewriting_history() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("commands.sqlite");
    let open = || AuditLog::open(&path, 0, b"command-restart-audit-key-for-tests").unwrap();
    let event = |id: &str, stage: &str, reason: &str, intent: bool| AuditEvent::MachineCommand {
        request_id: id.into(),
        project_id: "cell".into(),
        view_id: "home".into(),
        action: "pump.speed".into(),
        stage: stage.into(),
        reason: reason.into(),
        dispatch_intent: intent.then(|| {
            Box::new(CommandIntent {
                requested: Some(12.5),
                unit: Some("rpm".into()),
            })
        }),
        decision: (reason == "accepted").then(|| {
            Box::new(CommandStatus {
                request_id: id.into(),
                action: "pump.speed".into(),
                outcome: CommandOutcome::Accepted,
                reason: reason.into(),
                requested: Some(10.),
                accepted: Some(10.),
                unit: Some("rpm".into()),
            })
        }),
    };
    let log = open();
    for row in [
        event("prior", "authorization", "allowed", true),
        event("prior", "result", "accepted", false),
        event("lost", "authorization", "allowed", true),
        event("lost", "result", "not_authorized", false),
        event("denied", "authorization", "denied", false),
        event("legacy", "authorization", "allowed", false),
    ] {
        log.append(None, None, None, row).unwrap();
    }
    let lookup = |log: &AuditLog, id: Option<&str>| {
        log.command_decision("cell", "home", "pump.speed", id)
            .unwrap()
    };
    assert!(lookup(&log, Some("lost")).is_none());
    assert_eq!(lookup(&log, None).unwrap().1.request_id, "prior");
    let count = log.verify_chain().unwrap();
    drop(log);
    for _ in 0..2 {
        let log = open();
        let interrupted =
            lookup(&log, Some("lost")).expect("retained intent should survive restart");
        assert_eq!(lookup(&log, None).unwrap(), interrupted);
        let status = interrupted.1;
        assert_eq!(status.outcome, CommandOutcome::Timeout);
        assert_eq!(status.reason, "gateway_interrupted");
        assert_eq!(status.requested, Some(12.5));
        assert_eq!(status.unit.as_deref(), Some("rpm"));
        assert_eq!(status.accepted, None);
        assert_eq!(
            lookup(&log, Some("prior")).unwrap().1.outcome,
            CommandOutcome::Accepted
        );
        for id in ["denied", "legacy", "missing"] {
            assert!(lookup(&log, Some(id)).is_none());
        }
        assert!(
            log.command_decision("cell", "other", "pump.speed", Some("lost"))
                .unwrap()
                .is_none()
        );
        assert_eq!(log.verify_chain().unwrap(), count);
    }
}

#[test]
fn audit_events_round_trip_and_query_filters() {
    let log = AuditLog::memory().unwrap();
    for idx in 0..50_u64 {
        let user = format!("user-{}", idx % 5);
        let event = match idx % 4 {
            0 => AuditEvent::AuthLogin {
                username: user.clone(),
                success: true,
                reason: None,
            },
            1 => AuditEvent::TagWrite {
                path: TagPath::new(format!("driver/tag-{idx}")),
                value: TagValue::Int(idx as i64),
                success: true,
                source: WriteSource::WebSocket,
                error: None,
            },
            2 => AuditEvent::ProjectSave {
                project_id: "demo".into(),
                artifact_kind: "view".into(),
            },
            _ => AuditEvent::AuthLogout {
                username: user.clone(),
            },
        };
        log.append_at(1_000 + idx, Some(user), None, None, event)
            .unwrap();
    }

    let mut query = AuditQuery::default();
    query.user = Some("user-1".into());
    query.limit = 100;
    let (entries, total) = log.query(&query).unwrap();
    assert_eq!(total, 10);
    assert!(
        entries
            .iter()
            .all(|entry| entry.user.as_deref() == Some("user-1"))
    );

    let mut query = AuditQuery::default();
    query.kinds = vec!["TagWrite".into()];
    query.limit = 5;
    query.offset = 2;
    let (entries, total) = log.query(&query).unwrap();
    assert_eq!(total, 13);
    assert_eq!(entries.len(), 5);
    assert!(
        entries
            .iter()
            .all(|entry| entry.kind.kind_name() == "TagWrite")
    );

    let mut query = AuditQuery::default();
    query.from_ts_ms = Some(1_010);
    query.to_ts_ms = Some(1_019);
    query.limit = 100;
    let (entries, total) = log.query(&query).unwrap();
    assert_eq!(total, 10);
    assert_eq!(entries.len(), 10);
}
