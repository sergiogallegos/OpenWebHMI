use std::time::Duration;

use openwebhmi_historian::{Aggregation, HistorianStore, HistoryTagConfig, spawn_recorder};
use openwebhmi_protocol::{Quality, TagValue};
use openwebhmi_tag_engine::TagStore;
use tokio::time::{sleep, timeout};

#[test]
fn bucket_quality_cannot_hide_stale_or_bad_input_behind_recovery() {
    let store = HistorianStore::memory().unwrap();
    for (ts, quality) in [(1, Quality::Stale), (2, Quality::Bad), (3, Quality::Good)] {
        store
            .write_sample("flow", ts, &TagValue::Real(0.0), quality)
            .unwrap();
    }
    let quality = |aggregation, end| store.read("flow", 0, end, aggregation, 1).unwrap()[0].quality;
    assert_eq!(quality(Aggregation::First, 3), Quality::Stale);
    assert_eq!(quality(Aggregation::Last, 3), Quality::Good);
    for aggregation in [
        Aggregation::Avg,
        Aggregation::Sum,
        Aggregation::Min,
        Aggregation::Max,
        Aggregation::Count,
    ] {
        assert_eq!(quality(aggregation, 3), Quality::Bad);
    }
}

#[test]
fn raw_round_trip_preserves_order_and_quality() {
    let store = HistorianStore::memory().unwrap();
    store
        .write_sample("a", 10, &TagValue::Real(1.0), Quality::Good)
        .unwrap();
    store
        .write_sample("a", 20, &TagValue::Real(2.0), Quality::Stale)
        .unwrap();

    let points = store.read("a", 0, 100, Aggregation::Raw, 10).unwrap();
    assert_eq!(points.len(), 2);
    assert_eq!(points[0].ts_ms, 10);
    assert_eq!(points[1].quality, Quality::Stale);
}

#[test]
fn restore_from_path_replaces_existing_samples() {
    let source = HistorianStore::memory().unwrap();
    let target = HistorianStore::memory().unwrap();
    source
        .write_sample("a", 10, &TagValue::Real(2.0), Quality::Good)
        .unwrap();
    target
        .write_sample("target-only", 5, &TagValue::Real(1.0), Quality::Good)
        .unwrap();
    let snapshot = tempfile::NamedTempFile::new().unwrap();
    source.backup_to_path(snapshot.path()).unwrap();

    target.restore_from_path(snapshot.path()).unwrap();

    assert_eq!(
        values(target.read("a", 0, 20, Aggregation::Raw, 10).unwrap()),
        vec![2.0]
    );
    assert!(
        target
            .read("target-only", 0, 20, Aggregation::Raw, 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn merge_from_path_appends_and_ignores_duplicate_samples() {
    let source = HistorianStore::memory().unwrap();
    let target = HistorianStore::memory().unwrap();
    source
        .write_sample("a", 10, &TagValue::Real(2.0), Quality::Good)
        .unwrap();
    source
        .write_sample("a", 20, &TagValue::Real(3.0), Quality::Good)
        .unwrap();
    target
        .write_sample("a", 10, &TagValue::Real(1.0), Quality::Good)
        .unwrap();
    target
        .write_sample("b", 5, &TagValue::Real(4.0), Quality::Good)
        .unwrap();
    let snapshot = tempfile::NamedTempFile::new().unwrap();
    source.backup_to_path(snapshot.path()).unwrap();

    target.merge_from_path(snapshot.path()).unwrap();

    assert_eq!(
        values(target.read("a", 0, 30, Aggregation::Raw, 10).unwrap()),
        vec![1.0, 3.0]
    );
    assert_eq!(
        values(target.read("b", 0, 10, Aggregation::Raw, 10).unwrap()),
        vec![4.0]
    );
}

#[test]
fn aggregations_match_known_dataset() {
    let store = HistorianStore::memory().unwrap();
    for (ts, value) in [(0, 1.0), (10, 3.0), (20, 5.0), (30, 7.0)] {
        store
            .write_sample("a", ts, &TagValue::Real(value), Quality::Good)
            .unwrap();
    }

    assert_eq!(
        values(store.read("a", 0, 40, Aggregation::Avg, 2).unwrap()),
        vec![2.0, 6.0]
    );
    assert_eq!(
        values(store.read("a", 0, 40, Aggregation::Min, 2).unwrap()),
        vec![1.0, 5.0]
    );
    assert_eq!(
        values(store.read("a", 0, 40, Aggregation::Max, 2).unwrap()),
        vec![3.0, 7.0]
    );
    assert_eq!(
        values(store.read("a", 0, 40, Aggregation::Sum, 2).unwrap()),
        vec![4.0, 12.0]
    );
    assert_eq!(
        store
            .read("a", 0, 40, Aggregation::Count, 2)
            .unwrap()
            .into_iter()
            .map(|point| point.value)
            .collect::<Vec<_>>(),
        vec![TagValue::Int(2), TagValue::Int(2)]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn recorder_subscribes_before_returning_to_the_publisher() {
    let tags = TagStore::new();
    let mut handle = spawn_recorder(
        tags.clone(),
        HistorianStore::memory().unwrap(),
        vec![HistoryTagConfig {
            path: "flow".into(),
            rate_ms: 0,
            deadband: 0.0,
        }],
    );
    // An unpublished tag has a slot only once the recorder has subscribed.
    // No yield between registration and the first quality changes is guaranteed.
    assert_eq!(tags.len(), 1);
    handle.update_configs(vec![HistoryTagConfig {
        path: "pressure".into(),
        rate_ms: 0,
        deadband: 0.0,
    }]);
    assert_eq!(tags.len(), 2);
    handle.abort();
}

#[tokio::test(flavor = "current_thread")]
async fn recorder_does_not_block_current_thread_runtime() {
    let tag_store = TagStore::new();
    let historian = HistorianStore::memory().unwrap();
    let handle = spawn_recorder(
        tag_store.clone(),
        historian,
        vec![HistoryTagConfig {
            path: "fast".into(),
            rate_ms: 0,
            deadband: 0.0,
        }],
    );
    sleep(Duration::from_millis(10)).await;

    let publisher = tokio::spawn(async move {
        for idx in 0..2_000 {
            tag_store.publish("fast", TagValue::Int(idx), Quality::Good);
            tokio::task::yield_now().await;
        }
    });

    timeout(Duration::from_millis(200), async {
        for _ in 0..20 {
            sleep(Duration::from_millis(0)).await;
        }
    })
    .await
    .expect("unrelated timer should not be blocked by recorder writes");

    publisher.await.unwrap();
    handle.abort();
}

#[tokio::test]
async fn recorder_applies_deadband() {
    let tag_store = TagStore::new();
    let historian = HistorianStore::memory().unwrap();
    let handle = spawn_recorder(
        tag_store.clone(),
        historian.clone(),
        vec![HistoryTagConfig {
            path: "a".into(),
            rate_ms: 0,
            deadband: 0.1,
        }],
    );
    sleep(Duration::from_millis(10)).await;

    tag_store.publish("a", TagValue::Real(1.0), Quality::Good);
    sleep(Duration::from_millis(2)).await;
    tag_store.publish("a", TagValue::Real(1.0001), Quality::Good);
    sleep(Duration::from_millis(2)).await;
    tag_store.publish("a", TagValue::Real(1.5), Quality::Good);
    sleep(Duration::from_millis(50)).await;

    let points = historian
        .read("a", 0, i64::MAX as u64, Aggregation::Raw, 10)
        .unwrap();
    handle.abort();
    assert_eq!(values(points), vec![1.0, 1.5]);
}

#[tokio::test]
async fn recorder_applies_rate_limit() {
    let tag_store = TagStore::new();
    let historian = HistorianStore::memory().unwrap();
    let handle = spawn_recorder(
        tag_store.clone(),
        historian.clone(),
        vec![HistoryTagConfig {
            path: "a".into(),
            rate_ms: 1_000,
            deadband: 0.0,
        }],
    );
    sleep(Duration::from_millis(10)).await;

    for value in 0..10 {
        tag_store.publish("a", TagValue::Int(value), Quality::Good);
        sleep(Duration::from_millis(10)).await;
    }

    let points = historian
        .read("a", 0, i64::MAX as u64, Aggregation::Raw, 10)
        .unwrap();
    handle.abort();
    assert!(points.len() <= 2, "expected rate limit, got {points:?}");
}

#[tokio::test]
async fn recorder_hot_reload_removes_and_adds_tags() {
    let tag_store = TagStore::new();
    let historian = HistorianStore::memory().unwrap();
    let mut handle = spawn_recorder(
        tag_store.clone(),
        historian.clone(),
        vec![HistoryTagConfig {
            path: "a".into(),
            rate_ms: 0,
            deadband: 0.0,
        }],
    );
    sleep(Duration::from_millis(10)).await;

    tag_store.publish("a", TagValue::Real(1.0), Quality::Good);
    sleep(Duration::from_millis(5)).await;
    handle.update_configs(vec![HistoryTagConfig {
        path: "b".into(),
        rate_ms: 0,
        deadband: 0.0,
    }]);
    sleep(Duration::from_millis(10)).await;
    tag_store.publish("a", TagValue::Real(2.0), Quality::Good);
    tag_store.publish("b", TagValue::Real(3.0), Quality::Good);
    sleep(Duration::from_millis(20)).await;

    let a = historian
        .read("a", 0, i64::MAX as u64, Aggregation::Raw, 10)
        .unwrap();
    let b = historian
        .read("b", 0, i64::MAX as u64, Aggregation::Raw, 10)
        .unwrap();
    handle.abort();
    assert_eq!(values(a), vec![1.0]);
    assert_eq!(values(b), vec![3.0]);
}

#[tokio::test]
async fn recorder_hot_reload_restarts_changed_config() {
    let tag_store = TagStore::new();
    let historian = HistorianStore::memory().unwrap();
    let mut handle = spawn_recorder(
        tag_store.clone(),
        historian.clone(),
        vec![HistoryTagConfig {
            path: "a".into(),
            rate_ms: 1_000,
            deadband: 0.0,
        }],
    );
    sleep(Duration::from_millis(10)).await;

    tag_store.publish("a", TagValue::Real(1.0), Quality::Good);
    sleep(Duration::from_millis(5)).await;
    tag_store.publish("a", TagValue::Real(2.0), Quality::Good);
    sleep(Duration::from_millis(5)).await;
    handle.update_configs(vec![HistoryTagConfig {
        path: "a".into(),
        rate_ms: 0,
        deadband: 0.0,
    }]);
    sleep(Duration::from_millis(10)).await;
    tag_store.publish("a", TagValue::Real(3.0), Quality::Good);
    sleep(Duration::from_millis(20)).await;

    let points = historian
        .read("a", 0, i64::MAX as u64, Aggregation::Raw, 10)
        .unwrap();
    handle.abort();
    assert_eq!(values(points), vec![1.0, 2.0, 3.0]);
}

fn values(points: Vec<openwebhmi_historian::HistoryPoint>) -> Vec<f64> {
    points
        .into_iter()
        .map(|point| match point.value {
            TagValue::Real(value) => value,
            other => panic!("expected real value, got {other:?}"),
        })
        .collect()
}
