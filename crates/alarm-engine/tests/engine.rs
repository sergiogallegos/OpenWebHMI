use std::sync::Barrier;
use std::thread;
use std::time::Duration;

use openwebhmi_alarm_engine::{
    AckError, AlarmCondition, AlarmDefinition, AlarmJournal, AlarmState, AlarmTransition, evaluate,
    spawn_alarm_engine, spawn_project_alarm_engine,
};
use openwebhmi_protocol::{Quality, TagValue};
use openwebhmi_tag_engine::TagStore;
use tokio::time::timeout;

#[test]
fn conditions_evaluate_boundaries_and_types() {
    assert!(
        !evaluate(
            &AlarmCondition::HighLimit { threshold: 10.0 },
            &TagValue::Real(10.0),
        )
        .unwrap()
    );
    assert!(
        evaluate(
            &AlarmCondition::HighLimit { threshold: 10.0 },
            &TagValue::Real(10.1),
        )
        .unwrap()
    );
    assert!(
        !evaluate(
            &AlarmCondition::LowLimit { threshold: 10.0 },
            &TagValue::Int(10),
        )
        .unwrap()
    );
    assert!(
        evaluate(
            &AlarmCondition::LowLimit { threshold: 10.0 },
            &TagValue::Int(9),
        )
        .unwrap()
    );
    assert!(
        evaluate(
            &AlarmCondition::Equals {
                value: TagValue::String("fault".into()),
            },
            &TagValue::String("fault".into()),
        )
        .unwrap()
    );
    assert!(
        evaluate(
            &AlarmCondition::Deviation {
                setpoint: 100.0,
                tolerance: 5.0,
            },
            &TagValue::Real(106.0),
        )
        .unwrap()
    );
    assert!(
        !evaluate(
            &AlarmCondition::Deviation {
                setpoint: 100.0,
                tolerance: 5.0,
            },
            &TagValue::Real(105.0),
        )
        .unwrap()
    );
    assert!(
        evaluate(
            &AlarmCondition::Digital { active_when: true },
            &TagValue::Bool(true),
        )
        .unwrap()
    );
    assert!(
        evaluate(
            &AlarmCondition::Digital { active_when: true },
            &TagValue::Real(1.0),
        )
        .is_err()
    );
}

#[tokio::test]
async fn invalid_inputs_hold_the_active_episode_until_good_feedback() {
    let store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let engine = spawn_alarm_engine(store.clone(), journal.clone(), vec![definition(false)]);
    let mut events = engine.subscribe_events();
    let path = "rockwell-1/Pressure";
    store.publish(path, TagValue::Real(250.0), Quality::Good);
    let active = next_event(&mut events).await;
    assert_eq!(active.state, AlarmState::Active);
    for (value, quality, expected) in [
        (TagValue::Real(0.0), Quality::Stale, Quality::Stale),
        (TagValue::Real(0.0), Quality::Uncertain, Quality::Uncertain),
        (TagValue::String("lost".into()), Quality::Bad, Quality::Bad),
        (TagValue::Real(250.0), Quality::Good, Quality::Good),
        (
            TagValue::String("invalid".into()),
            Quality::Good,
            Quality::Bad,
        ),
    ] {
        store.publish(path, value.clone(), quality);
        store.publish(path, value, quality);
        let update = next_event(&mut events).await;
        assert_eq!(update.state, AlarmState::Active);
        assert_eq!(update.quality, expected);
        assert_eq!(update.value, active.value);
        assert_eq!(update.activated_at_ms, active.activated_at_ms);
        assert_eq!(update.transitioned_at_ms, active.transitioned_at_ms);
    }
    store.publish(path, TagValue::Real(0.0), Quality::Good);
    let cleared = next_event(&mut events).await;
    assert_eq!(cleared.state, AlarmState::Cleared);
    assert_eq!(cleared.quality, Quality::Good);
    assert_eq!(journal.read_alarm("pressure-high").unwrap().len(), 2);
}

#[tokio::test]
async fn equality_alarm_requires_a_type_compatible_sample_to_clear() {
    let store = TagStore::new();
    let mut alarm = definition(false);
    alarm.condition = AlarmCondition::Equals {
        value: TagValue::Int(4),
    };
    let engine = spawn_alarm_engine(store.clone(), AlarmJournal::memory().unwrap(), vec![alarm]);
    let mut events = engine.subscribe_events();
    let path = "rockwell-1/Pressure";
    store.publish(path, TagValue::Int(4), Quality::Good);
    assert_eq!(next_event(&mut events).await.state, AlarmState::Active);
    store.publish(path, TagValue::String("missing".into()), Quality::Good);
    let invalid = next_event(&mut events).await;
    assert_eq!(invalid.state, AlarmState::Active);
    assert_eq!(invalid.quality, Quality::Bad);
    store.publish(path, TagValue::Int(0), Quality::Good);
    assert_eq!(next_event(&mut events).await.state, AlarmState::Cleared);
}

#[tokio::test]
async fn stale_input_cannot_activate_or_acknowledge_as_good() {
    let store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let engine = spawn_alarm_engine(store.clone(), journal.clone(), vec![definition(true)]);
    let mut events = engine.subscribe_events();
    let path = "rockwell-1/Pressure";
    store.publish(path, TagValue::Real(250.0), Quality::Stale);
    store.publish(path, TagValue::Real(251.0), Quality::Good);
    let active = next_event(&mut events).await;
    assert_eq!(active.value, TagValue::Real(251.0));
    assert_eq!(active.quality, Quality::Good);
    store.publish(path, TagValue::Real(0.0), Quality::Stale);
    let stale = next_event(&mut events).await;
    assert_eq!(stale.state, AlarmState::Active);
    assert_eq!(stale.quality, Quality::Stale);
    engine.ack("pressure-high", "operator", None);
    let ack = next_event(&mut events).await;
    assert_eq!(ack.state, AlarmState::Acked);
    assert_eq!(ack.quality, Quality::Stale);
    assert_eq!(ack.value, active.value);
    assert_eq!(ack.activated_at_ms, active.activated_at_ms);
    store.publish(path, TagValue::Real(0.0), Quality::Bad);
    store.publish(path, TagValue::Real(0.0), Quality::Good);
    let mut seen_bad = false;
    loop {
        let update = next_event(&mut events).await;
        if update.state == AlarmState::Cleared {
            assert!(seen_bad);
            assert_eq!(update.quality, Quality::Good);
            break;
        }
        assert_eq!(update.state, AlarmState::Acked);
        seen_bad |= update.quality == Quality::Bad;
    }
}

#[tokio::test]
async fn restored_ack_is_scoped_to_the_project_and_occurrence() {
    let journal = AlarmJournal::memory().unwrap();
    let store = TagStore::new();
    let mut engine = spawn_project_alarm_engine(
        "cell".into(),
        store.clone(),
        journal.clone(),
        vec![definition(true)],
    );
    let mut events = engine.subscribe_events();
    let tag = "rockwell-1/Pressure";
    store.publish(tag, TagValue::Real(251.0), Quality::Good);
    let original = next_event(&mut events).await;
    engine
        .ack_occurrence(
            "pressure-high",
            &original.occurrence_id,
            "operator",
            Some("reviewed".into()),
        )
        .unwrap();
    let acknowledged = next_event(&mut events).await;
    engine.abort();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("snapshot.sqlite");
    journal.backup_to_path(&path).unwrap();
    let restored = AlarmJournal::memory().unwrap();
    restored.restore_from_path(&path).unwrap();
    let other = spawn_project_alarm_engine(
        "other".into(),
        TagStore::new(),
        restored.clone(),
        vec![definition(true)],
    );
    assert!(matches!(
        other.ack_occurrence("pressure-high", &original.occurrence_id, "other", None),
        Err(AckError::Stale)
    ));
    assert!(other.subscribe_with_snapshot().unwrap().0.is_empty());
    let store = TagStore::new();
    let engine = spawn_project_alarm_engine(
        "cell".into(),
        store.clone(),
        restored.clone(),
        vec![definition(true)],
    );
    let (initial, mut events) = engine.subscribe_with_snapshot().unwrap();
    let recovered = match initial.first() {
        Some(event) => event.clone(),
        None => next_event(&mut events).await,
    };
    assert_eq!(recovered.state, AlarmState::Acked);
    assert_eq!(recovered.quality, Quality::Stale);
    assert_eq!(recovered.occurrence_id, original.occurrence_id);
    assert_eq!(
        recovered.acknowledged_at_ms,
        acknowledged.acknowledged_at_ms
    );
    assert_eq!(recovered.who, acknowledged.who);
    assert_eq!(recovered.note, acknowledged.note);
    assert!(matches!(
        engine.ack_occurrence("pressure-high", &original.occurrence_id, "retry", None),
        Err(AckError::Stale)
    ));
    store.publish(tag, TagValue::Real(251.0), Quality::Good);
    assert_eq!(next_event(&mut events).await.quality, Quality::Good);
    store.publish(tag, TagValue::Real(0.0), Quality::Good);
    let clear = next_event(&mut events).await;
    assert_eq!(clear.state, AlarmState::Cleared);
    assert_eq!(clear.occurrence_id, original.occurrence_id);
    assert!(engine.subscribe_with_snapshot().unwrap().0.is_empty());
    let rows = restored
        .read_alarm_for_project("pressure-high", "cell")
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter()
            .all(|row| row.occurrence_id.as_ref() == Some(&original.occurrence_id))
    );
}

#[tokio::test(start_paused = true)]
async fn interrupted_clear_recovers_after_journal_failure_without_another_sample() {
    check_interrupted_clear(ClearRecovery::Silent).await;
}

#[tokio::test(start_paused = true)]
async fn interrupted_clear_precedes_disconnect_and_independent_recurrence() {
    check_interrupted_clear(ClearRecovery::Recurrence).await;
}

#[tokio::test(start_paused = true)]
async fn stopping_alarm_engine_cancels_pending_clear_retry() {
    check_interrupted_clear(ClearRecovery::Stop).await;
}

enum ClearRecovery {
    Silent,
    Recurrence,
    Stop,
}

async fn check_interrupted_clear(recovery: ClearRecovery) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("alarms.sqlite");
    let journal = AlarmJournal::open(&path).unwrap();
    let store = TagStore::new();
    let tag = "rockwell-1/Pressure";
    let mut engine = spawn_alarm_engine(store.clone(), journal.clone(), vec![definition(true)]);
    let mut events = engine.subscribe_events();
    store.publish(tag, TagValue::Real(250.0), Quality::Good);
    let trip = next_event(&mut events).await;
    engine
        .ack_occurrence("pressure-high", &trip.occurrence_id, "operator", None)
        .unwrap();
    assert_eq!(next_event(&mut events).await.state, AlarmState::Acked);
    engine.abort();

    let database = rusqlite::Connection::open(path).unwrap();
    database
        .execute_batch(
            "CREATE TRIGGER fail_clear BEFORE INSERT ON alarm_journal
        BEGIN SELECT RAISE(ABORT, 'full'); END;",
        )
        .unwrap();
    // A change-only source can be normal at restart and then remain silent.
    let store = TagStore::new();
    store.publish(tag, TagValue::Real(0.0), Quality::Good);
    let normal = store.get(tag).unwrap();
    let mut engine = spawn_alarm_engine(store.clone(), journal.clone(), vec![definition(true)]);
    let mut events = engine.subscribe_events();
    let restored = next_event(&mut events).await;
    assert_eq!(restored.state, AlarmState::Acked);
    assert_eq!(restored.quality, Quality::Stale);
    assert!(matches!(
        engine.ack_occurrence("pressure-high", &trip.occurrence_id, "peer", None),
        Err(AckError::Journal)
    ));
    assert_eq!(journal.read_alarm("pressure-high").unwrap().len(), 2);
    assert!(events.is_empty());
    match recovery {
        ClearRecovery::Silent => {}
        ClearRecovery::Recurrence => {
            store.invalidate(tag, Quality::Bad, "disconnected");
            store.publish(tag, TagValue::Real(251.0), Quality::Good);
        }
        ClearRecovery::Stop => engine.abort(),
    }
    database.execute_batch("DROP TRIGGER fail_clear").unwrap();
    if matches!(recovery, ClearRecovery::Stop) {
        tokio::time::advance(Duration::from_secs(5)).await;
        assert!(events.is_empty());
        assert_eq!(journal.read_alarm("pressure-high").unwrap().len(), 2);
        return;
    }
    let cleared = timeout(Duration::from_secs(5), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cleared.state, AlarmState::Cleared);
    assert_eq!(cleared.occurrence_id, trip.occurrence_id);
    assert_eq!(cleared.cleared_at_ms, Some(normal.ts));
    assert_eq!(cleared.who.as_deref(), Some("operator"));
    if matches!(recovery, ClearRecovery::Recurrence) {
        let next = next_event(&mut events).await;
        assert_ne!(next.occurrence_id, cleared.occurrence_id);
        assert_eq!(next.state, AlarmState::Active);
        assert_eq!(next.value, TagValue::Real(251.0));
        assert_eq!(engine.subscribe_with_snapshot().unwrap().0, vec![next]);
        assert_eq!(journal.read_alarm("pressure-high").unwrap().len(), 4);
    } else {
        assert_eq!(journal.read_alarm("pressure-high").unwrap().len(), 3);
        assert!(engine.subscribe_with_snapshot().unwrap().0.is_empty());
    }
}

#[tokio::test]
async fn failed_ack_journal_write_does_not_publish_or_consume_ack() {
    let store = TagStore::new();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("alarms.sqlite");
    let journal = AlarmJournal::open(&path).unwrap();
    let engine = spawn_alarm_engine(store.clone(), journal.clone(), vec![definition(true)]);
    let mut events = engine.subscribe_events();
    store.publish("rockwell-1/Pressure", TagValue::Real(250.0), Quality::Good);
    let active = next_event(&mut events).await;
    let database = rusqlite::Connection::open(path).unwrap();
    database.execute_batch("CREATE TRIGGER fail_ack BEFORE INSERT ON alarm_journal BEGIN SELECT RAISE(ABORT, 'full'); END;").unwrap();
    assert!(matches!(
        engine.ack_occurrence("pressure-high", &active.occurrence_id, "first", None),
        Err(AckError::Journal)
    ));
    assert!(events.is_empty());
    database.execute_batch("DROP TRIGGER fail_ack").unwrap();
    engine.ack("pressure-high", "retry", None);
    let ack = events.try_recv().unwrap();
    assert_eq!(ack.state, AlarmState::Acked);
    assert_eq!(ack.activated_at_ms, active.activated_at_ms);
    assert_eq!(ack.who.as_deref(), Some("retry"));
    assert_eq!(journal.read_alarm("pressure-high").unwrap().len(), 2);
}

#[tokio::test]
async fn simultaneous_operators_record_only_the_winning_ack() {
    let store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let engine = spawn_alarm_engine(store.clone(), journal.clone(), vec![definition(true)]);
    let mut events = engine.subscribe_events();
    store.publish("rockwell-1/Pressure", TagValue::Real(250.0), Quality::Good);
    let active = next_event(&mut events).await;
    let ready = Barrier::new(2);
    thread::scope(|scope| {
        for operator in ["first", "second"] {
            let engine = &engine;
            let ready = &ready;
            scope.spawn(move || {
                ready.wait();
                engine.ack("pressure-high", operator, Some(operator.to_string()));
            });
        }
    });
    let winner = events.try_recv().unwrap();
    assert_eq!(winner.state, AlarmState::Acked);
    assert!(events.is_empty());
    assert_eq!(winner.activated_at_ms, active.activated_at_ms);
    assert!(matches!(winner.who.as_deref(), Some("first" | "second")));
    let entries = journal.read_alarm("pressure-high").unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[1].who, winner.who);
    assert_eq!(entries[1].note, winner.who);
}

#[tokio::test]
async fn ack_does_not_cross_lost_samples_or_an_automatic_clear() {
    let store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let engine = spawn_alarm_engine(store.clone(), journal.clone(), vec![definition(false)]);
    let mut events = engine.subscribe_events();
    let path = "rockwell-1/Pressure";
    store.publish(path, TagValue::Real(250.0), Quality::Good);
    assert_eq!(next_event(&mut events).await.state, AlarmState::Active);
    // Keep the path worker parked while overflowing the 1024-slot tag receiver.
    for _ in 0..2048 {
        store.publish(path, TagValue::Real(250.0), Quality::Good);
    }
    engine.ack("pressure-high", "before-gap", None);
    assert!(events.is_empty());
    store.publish(path, TagValue::Real(150.0), Quality::Good);
    store.publish(path, TagValue::Real(260.0), Quality::Good);
    engine.ack("pressure-high", "before-retrip", None);
    assert_eq!(events.try_recv().unwrap().state, AlarmState::Cleared);
    assert_eq!(events.try_recv().unwrap().state, AlarmState::Active);
    assert!(events.is_empty());
    engine.ack("pressure-high", "current", None);
    assert_eq!(events.try_recv().unwrap().who.as_deref(), Some("current"));
    assert_eq!(journal.read_alarm("pressure-high").unwrap().len(), 4);
}

#[tokio::test]
async fn queued_normalization_precedes_ack_without_acknowledging_the_next_trip() {
    let store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let engine = spawn_alarm_engine(store.clone(), journal.clone(), vec![definition(true)]);
    let mut events = engine.subscribe_events();
    let path = "rockwell-1/Pressure";
    store.publish(path, TagValue::Real(250.0), Quality::Good);
    assert_eq!(next_event(&mut events).await.state, AlarmState::Active);
    store.publish(path, TagValue::Real(150.0), Quality::Good);
    engine.ack("pressure-high", "first", None);
    engine.ack("pressure-high", "second", None);
    store.publish(path, TagValue::Real(260.0), Quality::Good);
    let normalized = events.try_recv().unwrap();
    assert_eq!(normalized.state, AlarmState::Active);
    assert!(normalized.cleared_at_ms.is_some());
    let cleared = events.try_recv().unwrap();
    assert_eq!(cleared.state, AlarmState::Cleared);
    assert_eq!(normalized.occurrence_id, cleared.occurrence_id);
    let next = next_event(&mut events).await;
    assert_eq!(next.state, AlarmState::Active);
    assert_ne!(next.occurrence_id, cleared.occurrence_id);
    assert_eq!(journal.read_alarm("pressure-high").unwrap().len(), 3);
}

#[tokio::test]
async fn ack_normalized_latch_clears_without_another_scan() {
    let store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let engine = spawn_alarm_engine(store.clone(), journal.clone(), vec![definition(true)]);
    let mut events = engine.subscribe_events();
    let path = "rockwell-1/Pressure";
    store.publish(path, TagValue::Real(250.0), Quality::Good);
    let active = next_event(&mut events).await;
    assert_eq!(active.state, AlarmState::Active);
    // Quality refresh confirms the normalized scan has reached the latched alarm.
    store.publish(path, TagValue::Real(250.0), Quality::Stale);
    assert_eq!(next_event(&mut events).await.quality, Quality::Stale);
    store.publish(path, TagValue::Real(150.0), Quality::Good);
    let normalized = next_event(&mut events).await;
    assert_eq!(normalized.state, AlarmState::Active);
    assert_eq!(normalized.value, TagValue::Real(150.0));
    assert_eq!(normalized.quality, Quality::Good);

    engine.ack("pressure-high", "operator", Some("checked".into()));
    let cleared = events.try_recv().unwrap();
    assert_eq!(cleared.state, AlarmState::Cleared);
    assert_eq!(cleared.value, normalized.value);
    assert_eq!(cleared.activated_at_ms, active.activated_at_ms);
    assert_eq!(cleared.who.as_deref(), Some("operator"));
    assert_eq!(cleared.note.as_deref(), Some("checked"));
    engine.ack("pressure-high", "repeat", None);
    assert!(events.is_empty());
    let entries = journal.read_alarm("pressure-high").unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[1].from_state, AlarmState::Active);
    assert_eq!(entries[1].to_state, AlarmState::Cleared);
    assert_eq!(entries[1].who, cleared.who);
    assert_eq!(entries[1].note, cleared.note);

    store.publish(path, TagValue::Real(250.0), Quality::Good);
    assert_eq!(next_event(&mut events).await.state, AlarmState::Active);
}

#[tokio::test]
async fn ack_clear_unknown_and_cleared_are_silent() {
    let store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let engine = spawn_alarm_engine(store.clone(), journal.clone(), vec![definition(false)]);
    let mut events = engine.subscribe_events();
    for id in ["unknown", "pressure-high"] {
        engine.ack(id, "operator", None);
        assert!(journal.read_alarm(id).unwrap().is_empty());
        assert!(events.is_empty());
    }
    let path = "rockwell-1/Pressure";
    store.publish(path, TagValue::Real(250.0), Quality::Good);
    assert_eq!(next_event(&mut events).await.state, AlarmState::Active);
    store.publish(path, TagValue::Real(150.0), Quality::Good);
    assert_eq!(next_event(&mut events).await.state, AlarmState::Cleared);
    engine.ack("pressure-high", "operator", None);
    assert!(events.is_empty());
    assert_eq!(journal.read_alarm("pressure-high").unwrap().len(), 2);
}

#[tokio::test]
async fn ack_repeated_while_high_journals_only_one_ack_and_one_clear() {
    let store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let engine = spawn_alarm_engine(store.clone(), journal.clone(), vec![definition(true)]);
    let mut events = engine.subscribe_events();
    let path = "rockwell-1/Pressure";
    store.publish(path, TagValue::Real(250.0), Quality::Good);
    assert_eq!(next_event(&mut events).await.state, AlarmState::Active);
    engine.ack("pressure-high", "first", None);
    engine.ack("pressure-high", "second", None);
    let acked = events.try_recv().unwrap();
    assert_eq!(acked.state, AlarmState::Acked);
    assert_eq!(acked.who.as_deref(), Some("first"));
    assert!(events.is_empty());
    store.publish(path, TagValue::Real(150.0), Quality::Good);
    assert_eq!(next_event(&mut events).await.state, AlarmState::Cleared);
    engine.ack("pressure-high", "third", None);
    assert!(events.is_empty());
    let entries = journal.read_alarm("pressure-high").unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[1].who.as_deref(), Some("first"));
    assert_eq!(entries[1].to_state, AlarmState::Acked);
    assert_eq!(entries[2].from_state, AlarmState::Acked);
    assert_eq!(entries[2].to_state, AlarmState::Cleared);
}

#[tokio::test]
async fn state_machine_active_acked_cleared_and_journaled() {
    let tag_store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let engine = spawn_alarm_engine(tag_store.clone(), journal.clone(), vec![definition(true)]);
    let mut rx = engine.subscribe_events();

    tag_store.publish("rockwell-1/Pressure", TagValue::Real(250.0), Quality::Good);
    let active = next_event(&mut rx).await;
    assert_eq!(active.state, AlarmState::Active);
    let activated_at = active.activated_at_ms.unwrap();
    assert_eq!(
        activated_at,
        tag_store.get("rockwell-1/Pressure").unwrap().ts
    );

    engine.ack("pressure-high", "operator", Some("seen".into()));
    let acked = next_event(&mut rx).await;
    assert_eq!(acked.state, AlarmState::Acked);
    assert_eq!(acked.activated_at_ms, Some(activated_at));
    assert_eq!(acked.who.as_deref(), Some("operator"));

    tag_store.publish("rockwell-1/Pressure", TagValue::Real(150.0), Quality::Good);
    let cleared = next_event(&mut rx).await;
    assert_eq!(cleared.state, AlarmState::Cleared);
    assert_eq!(cleared.activated_at_ms, Some(activated_at));

    let entries = journal.read_alarm("pressure-high").unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].to_state, AlarmState::Active);
    assert_eq!(entries[1].to_state, AlarmState::Acked);
    assert_eq!(entries[2].from_state, AlarmState::Acked);
    assert_eq!(entries[2].to_state, AlarmState::Cleared);
}

#[tokio::test]
async fn state_machine_auto_clears_when_ack_not_required() {
    let tag_store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let engine = spawn_alarm_engine(tag_store.clone(), journal.clone(), vec![definition(false)]);
    let mut rx = engine.subscribe_events();

    tag_store.publish("rockwell-1/Pressure", TagValue::Real(250.0), Quality::Good);
    assert_eq!(next_event(&mut rx).await.state, AlarmState::Active);
    tag_store.publish("rockwell-1/Pressure", TagValue::Real(150.0), Quality::Good);
    assert_eq!(next_event(&mut rx).await.state, AlarmState::Cleared);
}

#[tokio::test]
async fn reentry_after_clear_uses_fresh_activation_timestamp() {
    let tag_store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let engine = spawn_alarm_engine(tag_store.clone(), journal, vec![definition(false)]);
    let mut rx = engine.subscribe_events();

    tag_store.publish("rockwell-1/Pressure", TagValue::Real(250.0), Quality::Good);
    let first = next_event(&mut rx).await.activated_at_ms.unwrap();
    tag_store.publish("rockwell-1/Pressure", TagValue::Real(150.0), Quality::Good);
    assert_eq!(next_event(&mut rx).await.state, AlarmState::Cleared);
    tokio::time::sleep(Duration::from_millis(2)).await;
    tag_store.publish("rockwell-1/Pressure", TagValue::Real(251.0), Quality::Good);
    let second = next_event(&mut rx).await.activated_at_ms.unwrap();

    assert!(second > first);
}

#[tokio::test]
async fn hot_reload_replaces_same_path_definition() {
    let tag_store = TagStore::new();
    let journal = AlarmJournal::memory().unwrap();
    let mut engine = spawn_alarm_engine(tag_store.clone(), journal, vec![definition(false)]);
    let mut rx = engine.subscribe_events();

    tag_store.publish("rockwell-1/Pressure", TagValue::Real(150.0), Quality::Good);
    assert!(
        timeout(Duration::from_millis(100), rx.recv())
            .await
            .is_err()
    );

    let mut updated = definition(false);
    updated.condition = AlarmCondition::HighLimit { threshold: 100.0 };
    engine.update_definitions(vec![updated]);
    tag_store.publish("rockwell-1/Pressure", TagValue::Real(150.0), Quality::Good);

    let active = next_event(&mut rx).await;
    assert_eq!(active.state, AlarmState::Active);
}

#[test]
fn journal_persists_transition_round_trip() {
    let journal = AlarmJournal::memory().unwrap();
    journal
        .write_transition(&AlarmTransition {
            alarm_id: "a".into(),
            ts_ms: 10,
            from_state: AlarmState::Active,
            to_state: AlarmState::Acked,
            who: Some("operator".into()),
            note: Some("checked".into()),
        })
        .unwrap();

    let entries = journal.read_alarm("a").unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].who.as_deref(), Some("operator"));
    assert_eq!(entries[0].note.as_deref(), Some("checked"));
}

#[test]
fn journal_restore_from_path_replaces_existing_transitions() {
    let source = AlarmJournal::memory().unwrap();
    let target = AlarmJournal::memory().unwrap();
    source.write_transition(&transition("a", 10)).unwrap();
    target
        .write_transition(&transition("target-only", 5))
        .unwrap();
    let snapshot = tempfile::NamedTempFile::new().unwrap();
    source.backup_to_path(snapshot.path()).unwrap();

    target.restore_from_path(snapshot.path()).unwrap();

    assert_eq!(target.read_alarm("a").unwrap().len(), 1);
    assert!(target.read_alarm("target-only").unwrap().is_empty());
}

#[test]
fn journal_merge_from_path_appends_transitions() {
    let source = AlarmJournal::memory().unwrap();
    let target = AlarmJournal::memory().unwrap();
    source.write_transition(&transition("a", 10)).unwrap();
    target.write_transition(&transition("b", 5)).unwrap();
    let snapshot = tempfile::NamedTempFile::new().unwrap();
    source.backup_to_path(snapshot.path()).unwrap();

    target.merge_from_path(snapshot.path()).unwrap();

    assert_eq!(target.read_alarm("a").unwrap().len(), 1);
    assert_eq!(target.read_alarm("b").unwrap().len(), 1);
}

fn definition(require_ack: bool) -> AlarmDefinition {
    AlarmDefinition {
        id: "pressure-high".into(),
        label: "High pressure".into(),
        priority: 2,
        tag_path: "rockwell-1/Pressure".into(),
        condition: AlarmCondition::HighLimit { threshold: 200.0 },
        message: "Pressure high: {value}".into(),
        enabled: true,
        require_ack,
    }
}

fn transition(alarm_id: &str, ts_ms: u64) -> AlarmTransition {
    AlarmTransition {
        alarm_id: alarm_id.into(),
        ts_ms,
        from_state: AlarmState::Clear,
        to_state: AlarmState::Active,
        who: Some("operator".into()),
        note: None,
    }
}

async fn next_event(
    rx: &mut tokio::sync::broadcast::Receiver<openwebhmi_alarm_engine::AlarmEvent>,
) -> openwebhmi_alarm_engine::AlarmEvent {
    timeout(Duration::from_millis(500), rx.recv())
        .await
        .expect("timed out waiting for alarm event")
        .expect("alarm event channel closed")
}
