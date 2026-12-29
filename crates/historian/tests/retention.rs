use std::num::NonZeroU64;

use openwebhmi_historian::{Aggregation, HistorianStore, store::HistoryPolicy};
use openwebhmi_protocol::{Quality, TagValue};
use openwebhmi_tag_engine::TagSnapshot;

#[test]
fn prune_to_max_rows_keeps_newest_samples() {
    let store = HistorianStore::memory().unwrap();
    for idx in 0..1000_u64 {
        store
            .write_sample(
                "driver/Pressure",
                idx,
                &TagValue::Real(idx as f64),
                Quality::Good,
            )
            .unwrap();
    }

    assert_eq!(
        store.prune_to_max_rows("driver/Pressure", 500).unwrap(),
        500
    );
    let points = store
        .read("driver/Pressure", 0, 1_000, Aggregation::Raw, 2_000)
        .unwrap();
    assert_eq!(points.len(), 500);
    assert_eq!(points.first().unwrap().ts_ms, 500);
    assert_eq!(points.last().unwrap().ts_ms, 999);
}

#[test]
fn prune_older_than_removes_samples_before_cutoff() {
    let store = HistorianStore::memory().unwrap();
    let day_ms = 24 * 60 * 60 * 1000;
    for day in 0..10_u64 {
        store
            .write_sample(
                "driver/Pressure",
                day * day_ms,
                &TagValue::Int(day as i64),
                Quality::Good,
            )
            .unwrap();
    }

    assert_eq!(
        store
            .prune_older_than("driver/Pressure", 5 * day_ms)
            .unwrap(),
        5
    );
    let points = store
        .read("driver/Pressure", 0, 10 * day_ms, Aggregation::Raw, 100)
        .unwrap();
    assert_eq!(points.len(), 5);
    assert_eq!(points.first().unwrap().ts_ms, 5 * day_ms);
}

#[test]
fn maintenance_combines_cutoff_and_per_tag_limit_without_splitting_order() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.sqlite");
    let day = 86_400_000;
    let store = HistorianStore::open_with_policy(
        &path,
        HistoryPolicy {
            retention_days: NonZeroU64::new(1),
            max_rows_per_tag: NonZeroU64::new(2),
            min_free_bytes: NonZeroU64::new(1),
        },
    )
    .unwrap();
    for (name, timestamps) in [("old", [day - 1, day, day + 1]), ("tied", [day, day, day])] {
        for (index, timestamp) in timestamps.into_iter().enumerate() {
            store
                .write_sample(name, timestamp, &TagValue::Int(index as i64), Quality::Good)
                .unwrap();
        }
    }
    let backup = directory.path().join("backup.sqlite");
    store.backup_to_path(&backup).unwrap();
    let mut cursor = 0;
    let mut deleted = 0;
    while let Some(step) = store.maintain_next(day * 2, cursor).unwrap() {
        assert!(step.tag_id > cursor);
        cursor = step.tag_id;
        deleted += step.deleted;
    }
    assert_eq!(deleted, 2);
    for name in ["old", "tied"] {
        let rows = store.read(name, 0, day * 2, Aggregation::Raw, 10).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].ts_ms, day);
        assert_eq!(rows[0].value, TagValue::Int(1));
    }
    store.restore_from_path(&backup).unwrap();
    assert_eq!(
        store
            .read("old", 0, day * 2, Aggregation::Raw, 10)
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn low_space_rejects_writes_and_pruning_but_allows_reads_and_recovery() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history.sqlite");
    let store = HistorianStore::open(&path).unwrap();
    store
        .write_sample("flow", 1, &TagValue::Int(1), Quality::Good)
        .unwrap();
    assert!(store.maintain_next(u64::MAX, 0).unwrap().is_none());
    drop(store);
    let blocked = HistorianStore::open_with_policy(
        &path,
        HistoryPolicy {
            min_free_bytes: NonZeroU64::new(u64::MAX),
            retention_days: NonZeroU64::new(1),
            ..HistoryPolicy::default()
        },
    )
    .unwrap();
    assert!(
        blocked
            .write_sample("flow", 2, &TagValue::Int(2), Quality::Good)
            .is_err()
    );
    assert!(blocked.maintain_next(172_800_000, 0).is_err());
    assert_eq!(
        blocked
            .read("flow", 0, 100, Aggregation::Raw, 10)
            .unwrap()
            .len(),
        1
    );
    drop(blocked);
    let recovered = HistorianStore::open_with_policy(
        &path,
        HistoryPolicy {
            min_free_bytes: NonZeroU64::new(1),
            ..HistoryPolicy::default()
        },
    )
    .unwrap();
    recovered
        .write_sample("flow", 3, &TagValue::Int(3), Quality::Good)
        .unwrap();
    assert_eq!(
        recovered
            .read("flow", 0, 100, Aggregation::Raw, 10)
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn age_only_pruning_preserves_the_exact_boundary_and_limits_each_transaction() {
    let directory = tempfile::tempdir().unwrap();
    let store = HistorianStore::open_with_policy(
        directory.path().join("history.sqlite"),
        HistoryPolicy {
            retention_days: NonZeroU64::new(1),
            ..HistoryPolicy::default()
        },
    )
    .unwrap();
    let samples: Vec<_> = (0..=4100)
        .map(|ts| TagSnapshot {
            path: "flow".into(),
            ts,
            driver_ts_ms: Some(1),
            value: TagValue::Int(1),
            quality: Quality::Good,
        })
        .collect();
    store.write_batch(&samples).unwrap();
    let now = 86_400_000 + 4100;
    let first = store.maintain_next(now, 0).unwrap().unwrap();
    assert_eq!(first.deleted, 4096);
    assert!(first.more);
    let next = store.maintain_next(now, 0).unwrap().unwrap();
    assert_eq!(next.deleted, 4);
    assert!(!next.more);
    let rows = store.read("flow", 0, now, Aggregation::Raw, 10).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].ts_ms, 4100);
}
