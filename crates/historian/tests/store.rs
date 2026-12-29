use std::time::Duration;

use openwebhmi_historian::{
    Aggregation, HistorianStore, HistoryPoint, HistoryTagConfig,
    aggregations::{AggregationError, aggregate},
    spawn_recorder,
};
use openwebhmi_protocol::{Quality, TagValue};
use openwebhmi_tag_engine::TagStore;
use rusqlite::Connection;
use tokio::time::{sleep, timeout};

#[test]
fn legacy_database_keeps_each_same_millisecond_transition() {
    let directory = tempfile::tempdir().unwrap();
    let legacy = directory.path().join("legacy.sqlite");
    Connection::open(&legacy).unwrap().execute_batch(
        r#"CREATE TABLE tag_dictionary(tag_id INTEGER PRIMARY KEY AUTOINCREMENT, tag_path TEXT UNIQUE NOT NULL);
         CREATE TABLE tag_history(tag_id INTEGER NOT NULL, ts_ms INTEGER NOT NULL, value TEXT NOT NULL,
            quality TEXT NOT NULL, PRIMARY KEY(tag_id,ts_ms)) WITHOUT ROWID;
         INSERT INTO tag_dictionary VALUES (1,'flow');
         INSERT INTO tag_history VALUES(1,7,'{"type":"int","value":1}','good');"#
    ).unwrap();
    let path = directory.path().join("history.sqlite");
    std::fs::copy(&legacy, &path).unwrap();
    let store = HistorianStore::open(&path).unwrap();
    for (value, quality) in [(2, Quality::Bad), (3, Quality::Good)] {
        store
            .write_sample("flow", 7, &TagValue::Int(value), quality)
            .unwrap();
    }
    drop(store);
    let store = HistorianStore::open(&path).unwrap();
    let read = |mode| store.read("flow", 0, 10, mode, 1).unwrap().remove(0);
    assert_eq!(read(Aggregation::Count).value, TagValue::Int(3));
    assert_eq!(read(Aggregation::First).value, TagValue::Int(1));
    assert_eq!(read(Aggregation::Last).value, TagValue::Int(3));
    assert_eq!(read(Aggregation::Avg).quality, Quality::Bad);
    let backup = directory.path().join("history-backup.sqlite");
    store.backup_to_path(&backup).unwrap();
    assert_eq!(store.prune_to_max_rows("flow", 2).unwrap(), 1);
    assert_eq!(read(Aggregation::First).value, TagValue::Int(2));
    let invalid = directory.path().join("unrelated.sqlite");
    Connection::open(&invalid)
        .unwrap()
        .execute_batch("CREATE TABLE unrelated(id INTEGER)")
        .unwrap();
    assert!(store.restore_from_path(&invalid).is_err());
    assert_eq!(read(Aggregation::Count).value, TagValue::Int(2));
    store.restore_from_path(&legacy).unwrap();
    assert_eq!(read(Aggregation::Count).value, TagValue::Int(1));
    store.merge_from_path(&backup).unwrap();
    store.merge_from_path(&legacy).unwrap();
    assert_eq!(
        store
            .read("flow", 7, 7, Aggregation::Raw, 10)
            .unwrap()
            .into_iter()
            .map(|point| point.value)
            .collect::<Vec<_>>(),
        vec![TagValue::Int(1), TagValue::Int(2), TagValue::Int(3)]
    );
}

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
fn store_matches_aggregate_for_dense_sparse_and_fractional_ranges() {
    let store = HistorianStore::memory().unwrap();
    let start = 1_700_000_000_003;
    let samples: Vec<_> = (0..=480)
        .filter(|offset| !(100..180).contains(offset))
        .map(|offset| HistoryPoint {
            ts_ms: start + offset,
            value: match offset {
                // Preserve the oracle's in-order sum even under severe cancellation.
                30 => TagValue::Real(1.0e16),
                31 => TagValue::Int(1),
                32 => TagValue::Real(-1.0e16),
                33 => TagValue::Real(-0.0),
                _ if offset % 3 == 0 => TagValue::Int(offset as i64 - 240),
                _ => TagValue::Real((offset % 17) as f64 * 0.25 - 1.5),
            },
            quality: [
                Quality::Good,
                Quality::Uncertain,
                Quality::Stale,
                Quality::Bad,
            ][offset as usize % 4],
        })
        .collect();
    // Storage must return timestamp order even if acquisition backfills earlier samples.
    for sample in samples.iter().rev() {
        store
            .write_sample("flow", sample.ts_ms, &sample.value, sample.quality)
            .unwrap();
    }
    store
        .write_sample("other", start, &TagValue::Bool(true), Quality::Bad)
        .unwrap();
    for (first, last, limit) in [
        (0, 480, 0),
        (0, 480, 1),
        (0, 480, 16),
        (0, 480, 37),
        (0, 480, 4097),
        (0, 18, 14),
        (30, 32, 1),
        (3, 479, 600),
        (99, 180, 7),
        (100, 179, 3),
        (200, 200, 5),
    ] {
        let from = start + first;
        let to = start + last;
        let range: Vec<_> = samples
            .iter()
            .filter(|point| (from..=to).contains(&point.ts_ms))
            .cloned()
            .collect();
        for mode in [
            Aggregation::Raw,
            Aggregation::Avg,
            Aggregation::Count,
            Aggregation::Sum,
            Aggregation::Min,
            Aggregation::Max,
            Aggregation::First,
            Aggregation::Last,
        ] {
            let expected = aggregate(&range, from, to, mode, limit).unwrap();
            let actual = store.read("flow", from, to, mode, limit).unwrap();
            assert_eq!(actual, expected, "{mode:?} {first}..={last} limit {limit}");
            for (actual, expected) in actual.iter().zip(&expected) {
                if let (TagValue::Real(left), TagValue::Real(right)) =
                    (&actual.value, &expected.value)
                {
                    assert_eq!(left.to_bits(), right.to_bits());
                }
            }
        }
    }
}

#[test]
fn bucket_boundaries_include_end_skip_empty_and_preserve_selected_qualities() {
    let store = HistorianStore::memory().unwrap();
    for (ts, quality) in [
        (100, Quality::Uncertain),
        (101, Quality::Good),
        (106, Quality::Uncertain),
        (108, Quality::Stale),
        (109, Quality::Good),
        (117, Quality::Bad),
        (118, Quality::Good),
    ] {
        store
            .write_sample("flow", ts, &TagValue::Int(ts as i64), quality)
            .unwrap();
    }
    let buckets = |mode, limit| {
        store
            .read("flow", 100, 118, mode, limit)
            .unwrap()
            .into_iter()
            .map(|point| (point.ts_ms, point.value, point.quality))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        buckets(Aggregation::Count, 3),
        [
            (100, TagValue::Int(2), Quality::Uncertain),
            (106, TagValue::Int(3), Quality::Stale),
            (112, TagValue::Int(2), Quality::Bad),
        ]
    );
    // At offset 9 the historical floating formula selects bucket 6, while
    // integer division (9 * 14 / 18) selects bucket 7 and splits 108 from 109.
    assert_eq!(
        buckets(Aggregation::First, 14),
        [
            (100, TagValue::Int(100), Quality::Uncertain),
            (105, TagValue::Int(106), Quality::Uncertain),
            (107, TagValue::Int(108), Quality::Stale),
            (116, TagValue::Int(117), Quality::Bad),
        ]
    );
    assert_eq!(
        buckets(Aggregation::Last, 14),
        [
            (100, TagValue::Int(101), Quality::Good),
            (105, TagValue::Int(106), Quality::Uncertain),
            (107, TagValue::Int(109), Quality::Good),
            (116, TagValue::Int(118), Quality::Good),
        ]
    );
}

#[test]
fn nonnumeric_values_preserve_types_and_reject_numeric_summaries() {
    for value in [TagValue::String("12.5".into()), TagValue::Bool(false)] {
        let store = HistorianStore::memory().unwrap();
        store
            .write_sample("state", 10, &TagValue::Int(1), Quality::Stale)
            .unwrap();
        store
            .write_sample("state", 20, &value, Quality::Good)
            .unwrap();
        let samples = store.read("state", 10, 20, Aggregation::Raw, 2).unwrap();
        assert_eq!(samples[1].value, value);
        for mode in [Aggregation::First, Aggregation::Last, Aggregation::Count] {
            assert_eq!(
                store.read("state", 10, 20, mode, 1).unwrap(),
                aggregate(&samples, 10, 20, mode, 1).unwrap()
            );
        }
        for mode in [
            Aggregation::Avg,
            Aggregation::Min,
            Aggregation::Max,
            Aggregation::Sum,
        ] {
            let error = store.read("state", 10, 20, mode, 1).unwrap_err();
            assert_eq!(
                error.downcast_ref::<AggregationError>(),
                Some(&AggregationError::NonNumeric)
            );
            assert!(store.read("state", 10, 20, mode, 0).unwrap().is_empty());
        }
    }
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

fn values(points: Vec<HistoryPoint>) -> Vec<f64> {
    points
        .into_iter()
        .map(|point| match point.value {
            TagValue::Real(value) => value,
            other => panic!("expected real value, got {other:?}"),
        })
        .collect()
}

#[tokio::test(flavor = "current_thread")]
async fn graceful_shutdown_drains_published_samples_before_returning() {
    let tags = TagStore::new();
    let store = HistorianStore::memory().unwrap();
    let recorder = spawn_recorder(
        tags.clone(),
        store.clone(),
        vec![HistoryTagConfig {
            path: "flow".into(),
            rate_ms: 0,
            deadband: 0.0,
        }],
    );
    for index in 0..128 {
        tags.publish_driver("flow", TagValue::Int(index), Quality::Good, index as u64);
    }
    recorder.shutdown().await.unwrap();
    let rows = store
        .read("flow", 0, i64::MAX as u64, Aggregation::Raw, 129)
        .unwrap();
    assert_eq!(rows.len(), 128);
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row.value, TagValue::Int(index as i64));
    }
}
