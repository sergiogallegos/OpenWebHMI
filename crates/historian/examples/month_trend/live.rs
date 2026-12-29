//! Measure the live path on disposable copies of the eight-pen database.

use std::fs;
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::Barrier;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use openwebhmi_historian::{
    Aggregation, HistorianStore, HistoryTagConfig, spawn_recorder, store::HistoryPolicy,
};
use openwebhmi_protocol::{Quality, TagValue};
use openwebhmi_tag_engine::TagStore;
use rusqlite::{Connection, MAIN_DB, OpenFlags, params};
use serde_json::{Value, json};
use tokio::runtime::Builder;
use tokio::time::interval;

use super::{END, FIXTURE_ID, PEN_BUCKETS, PENS, START, pen_name, storage, verify_series};

const TAGS: u64 = 100;
const EXPIRED: i64 = 4096;
const TICKS_PER_SECOND: u64 = 50;
#[derive(Clone, Copy)]
struct Phase {
    name: &'static str,
    seconds: u64,
    rate: u64,
    maintenance: bool,
}

const BURST: Phase = Phase {
    name: "burst",
    seconds: 60,
    rate: 5000,
    maintenance: true,
};
const SHORT: Phase = Phase {
    name: "baseline",
    rate: 2500,
    ..BURST
};
const BASELINE: Phase = Phase {
    seconds: 120,
    maintenance: false,
    ..SHORT
};
const RECOVERY: Phase = Phase {
    name: "recovery",
    ..BASELINE
};
const MIXED: &[Phase] = &[BASELINE, BURST, RECOVERY];

fn percentiles(mut observations: Vec<u64>, divisor: f64) -> Value {
    observations.sort_unstable();
    let percentile =
        |p: usize| observations[(p * observations.len()).div_ceil(100) - 1] as f64 / divisor;
    json!({"p50":percentile(50),"p95":percentile(95),"p99":percentile(99)})
}

fn reader(path: &Path) -> Result<Connection> {
    Ok(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)
}

fn prepare(source: &Path, path: &Path) -> Result<()> {
    let fixture = reader(source)?;
    let id: i64 = fixture.query_row("PRAGMA application_id", [], |row| row.get(0))?;
    ensure!(id == FIXTURE_ID, "run seed-pens first");
    let tags: i64 =
        fixture.query_row("SELECT count(*) FROM tag_dictionary", [], |row| row.get(0))?;
    ensure!(
        tags == PENS as i64,
        "live requires a fresh seed-pens fixture without previous writer trials"
    );
    fixture.backup(MAIN_DB, path, None)?;
    let mut database = Connection::open(path)?;
    let transaction = database.transaction()?;
    for index in 0..PENS {
        let inserted = transaction.execute(
            "INSERT INTO tag_history(tag_id,ts_ms,value,quality)
             SELECT tag_id,ts_ms-?1,value,quality FROM tag_history
             WHERE tag_id=(SELECT tag_id FROM tag_dictionary WHERE tag_path=?2)
             AND ts_ms>=?3 ORDER BY ts_ms LIMIT ?4",
            params![(END - START) as i64, pen_name(index), START as i64, EXPIRED],
        )?;
        ensure!(inserted == EXPIRED as usize, "incomplete fixture");
    }
    transaction.commit()?;
    Ok(())
}

fn recorded(path: &Path) -> Result<i64> {
    Ok(reader(path)?.query_row(
        "SELECT count(*) FROM tag_history WHERE tag_id IN
         (SELECT tag_id FROM tag_dictionary WHERE tag_path GLOB 'stream/*')",
        [],
        |row| row.get(0),
    )?)
}

fn workload(store: &HistorianStore, path: &Path, backup: &Path, phase: Phase) -> Result<()> {
    let barrier = Barrier::new(PENS + if phase.maintenance { 2 } else { 0 });
    let before = recorded(path)?;
    ensure!(before > 0, "recorder stalled before maintenance");
    thread::scope(|scope| -> Result<()> {
        let copy = phase.maintenance.then(|| {
            scope.spawn(|| -> Result<_> {
                barrier.wait();
                storage::track("backup", path, backup, || {
                    let start = Instant::now();
                    store.backup_to_path(backup)?;
                    Ok((start, Instant::now(), recorded(path)?))
                })
            })
        });
        let prune = phase.maintenance.then(|| {
            scope.spawn(|| -> Result<_> {
                barrier.wait();
                let start = Instant::now();
                let mut cursor = 0;
                let mut deleted = 0;
                // The fixed fixture clock keeps the 30-day pens independent of wall time.
                while let Some(step) = store.maintain_next(END, cursor)? {
                    cursor = step.tag_id;
                    deleted += step.deleted;
                }
                ensure!(
                    deleted == PENS * EXPIRED as usize,
                    "unexpected retention count {deleted}"
                );
                Ok((start, Instant::now(), deleted))
            })
        });
        let readers: Vec<_> = (0..PENS)
            .map(|index| {
                let barrier = &barrier;
                scope.spawn(move || -> Result<_> {
                    barrier.wait();
                    let start = Instant::now();
                    let points =
                        store.read(pen_name(index), START, END, Aggregation::Avg, PEN_BUCKETS)?;
                    Ok((start, Instant::now(), points))
                })
            })
            .collect();
        let mut first = None::<Instant>;
        let mut last = None::<Instant>;
        let mut overlap_start = None::<Instant>;
        let mut overlap_end = None::<Instant>;
        for (index, handle) in readers.into_iter().enumerate() {
            let (start, end, points) = handle
                .join()
                .map_err(|_| anyhow::anyhow!("read panicked"))??;
            first = Some(first.unwrap_or(start).min(start));
            last = Some(last.unwrap_or(end).max(end));
            overlap_start = Some(overlap_start.unwrap_or(start).max(start));
            overlap_end = Some(overlap_end.unwrap_or(end).min(end));
            verify_series(&points, PEN_BUCKETS, index)?;
        }
        let elapsed = last
            .context("no results")?
            .duration_since(first.context("no results")?)
            .as_secs_f64();
        let mut overlap_start = overlap_start.context("no read start")?;
        let mut overlap_end = overlap_end.context("no read end")?;
        let mut report = json!({"phase":phase.name, "points":PENS*PEN_BUCKETS as usize, "read_s":elapsed,"within_five_seconds":elapsed<=5.0});
        if let (Some(copy), Some(prune)) = (copy, prune) {
            let (copy_start, copy_end, after) = copy
                .join()
                .map_err(|_| anyhow::anyhow!("backup panicked"))??;
            let (prune_start, prune_end, deleted) = prune
                .join()
                .map_err(|_| anyhow::anyhow!("retention panicked"))??;
            overlap_start = overlap_start.max(copy_start).max(prune_start);
            overlap_end = overlap_end.min(copy_end).min(prune_end);
            let copied = recorded(backup)?;
            let maintenance = json!({
            "backup_s":copy_end.duration_since(copy_start).as_secs_f64(),
            "prune_s":prune_end.duration_since(prune_start).as_secs_f64(),
            "deleted":deleted,"before":before,"snapshot_rows":copied,"after_copy":after,
            "wal_bytes":fs::metadata(path.with_extension("sqlite-wal"))?.len()});
            if let (Value::Object(report), Value::Object(maintenance)) = (&mut report, maintenance)
            {
                report.extend(maintenance);
            }
            ensure!(
                before <= copied && copied < after,
                "no new live rows by backup completion"
            );
        } else {
            ensure!(recorded(path)? > before, "no progress across read trial");
        }
        report["overlap_ms"] = json!(
            overlap_end
                .saturating_duration_since(overlap_start)
                .as_secs_f64()
                * 1000.0
        );
        println!("{report}");
        ensure!(overlap_end > overlap_start, "workloads did not overlap");
        Ok(())
    })
}

fn check_stream(database: &Connection, tag: u64, limit: u64, complete: bool) -> Result<u64> {
    let mut statement = database.prepare(
        "SELECT driver_ts_ms,value,quality FROM tag_history WHERE tag_id =
          (SELECT tag_id FROM tag_dictionary WHERE tag_path = ?) ORDER BY ts_ms,sequence",
    )?;
    let mut rows = statement.query([format!("stream/{tag}")])?;
    let mut count = 0;
    while let Some(row) = rows.next()? {
        let bad = count % 100 == 50;
        // TagStore retains the prior good value and observation time on quality loss.
        let expected = (count - u64::from(bad)) * TAGS + tag;
        ensure!(
            row.get::<_, i64>(0)? == expected as i64
                && serde_json::from_str::<TagValue>(&row.get::<_, String>(1)?)?
                    == TagValue::Int(expected as i64)
                && row.get::<_, String>(2)? == if bad { "bad" } else { "good" },
            "gap or mismatch at tag {tag} sample {count}"
        );
        count += 1;
    }
    ensure!(
        count <= limit && (!complete || count == limit),
        "tag {tag} returned {count} of {limit}"
    );
    Ok(count)
}

fn verify_file(path: &Path, limit: u64, complete: bool) -> Result<Vec<u64>> {
    let database = reader(path)?;
    let mut counts = Vec::new();
    for tag in 0..TAGS {
        counts.push(check_stream(&database, tag, limit, complete)?);
    }
    ensure!(
        counts.iter().sum::<u64>() == recorded(path)? as u64,
        "unexpected streams"
    );
    if complete {
        let expired: i64 = database.query_row(
            "SELECT count(*) FROM tag_history WHERE ts_ms < ?",
            [START as i64],
            |row| row.get(0),
        )?;
        ensure!(expired == 0, "expired rows survived retention");
    }
    Ok(counts)
}

fn observe_recovery(recovered: &mut Option<Duration>, pending: u64, elapsed: Duration) {
    // A commit count crossing the burst's final sequence is insufficient: recorder
    // tasks may deliver samples out of order across tags. Require an empty backlog.
    if pending == 0 && recovered.is_none() {
        *recovered = Some(elapsed);
    }
}

async fn publish(
    phases: &[Phase],
    store: &HistorianStore,
    path: &Path,
    backup: &Path,
) -> Result<u64> {
    let names: Vec<_> = (0..TAGS).map(|index| format!("stream/{index}")).collect();
    let tags = TagStore::new();
    let configs = names
        .iter()
        .map(|name| HistoryTagConfig {
            path: name.as_str().into(),
            rate_ms: 0,
            deadband: 0.0,
        })
        .collect();
    let recorder = spawn_recorder(tags.clone(), store.clone(), configs);
    let mut clock = interval(Duration::from_millis(1000 / TICKS_PER_SECOND));
    let start = Instant::now();
    let mut work = Vec::new();
    let mut published = 0;
    let mut recovered = None;
    for &phase in phases {
        let per_tick = phase.rate / TICKS_PER_SECOND;
        let ticks = phase.seconds * TICKS_PER_SECOND;
        let mut pending_counts = Vec::with_capacity(ticks as usize);
        let mut lateness = Vec::with_capacity(ticks as usize);
        let mut phase_start = None;
        let first = published;
        for tick in 0..ticks {
            let scheduled = clock.tick().await;
            let phase_start = phase_start.get_or_insert(scheduled);
            lateness.push(scheduled.elapsed().as_nanos() as u64);
            let pending = published - recorder.committed_samples();
            pending_counts.push(pending);
            if phase.name == RECOVERY.name {
                observe_recovery(&mut recovered, pending, phase_start.elapsed());
            }
            if tick == 5 * TICKS_PER_SECOND {
                let (store, path, backup) = (store.clone(), path.to_owned(), backup.to_owned());
                work.push(tokio::task::spawn_blocking(move || {
                    workload(&store, &path, &backup, phase)
                }));
            }
            for index in published..published + per_tick {
                let quality = if (index / TAGS) % 100 == 50 {
                    Quality::Bad
                } else {
                    Quality::Good
                };
                tags.publish_driver(
                    names[(index % TAGS) as usize].as_str(),
                    TagValue::Int(index as i64),
                    quality,
                    index,
                );
            }
            published += per_tick;
        }
        let committed = recorder.committed_samples();
        ensure!(
            published - first == phase.rate * phase.seconds,
            "rate must be divisible by ticks per second"
        );
        println!(
            "{}",
            json!({
                "phase":phase.name,"seconds":phase.seconds,"scheduled_rate":phase.rate,"published":published-first,
                "pending_at_start":pending_counts[0],"max_pending_before_tick":pending_counts.iter().max(),
                "ticks_with_pending":pending_counts.iter().filter(|&&n|n>0).count(),"pending_at_stop":published-committed,
                "committed_at_stop":committed,"max_tick_late_ms": *lateness.iter().max().context("missing ticks")? as f64/1e6,
                "tick_late_ms":percentiles(lateness,1e6),"pending_samples":percentiles(pending_counts,1.0)
            })
        );
    }
    let publish_time = start.elapsed();
    let pending_at_stop = published - recorder.committed_samples();
    let drain = Instant::now();
    recorder.shutdown().await?;
    println!(
        "{}",
        json!({
            "published":published, "pending_at_stop":pending_at_stop,"publish_s":publish_time.as_secs_f64(),
            "drain_ms":drain.elapsed().as_secs_f64()*1000.0,
            "recovery_ms":recovered.map(|elapsed| elapsed.as_secs_f64()*1000.0),
            "within_120_seconds":phases.iter().any(|phase|phase.name==RECOVERY.name).then(||recovered.is_some_and(|elapsed|elapsed<=Duration::from_secs(120)))
        })
    );
    for task in work {
        task.await??;
    }
    ensure!(published.is_multiple_of(TAGS), "incomplete round of tags");
    Ok(published / TAGS)
}

pub(super) fn measure(source: &Path, mixed: bool) -> Result<()> {
    let runtime = Builder::new_multi_thread()
        .worker_threads(4)
        .enable_time()
        .build()?;
    let profiles: &[&[Phase]] = if mixed {
        &[MIXED]
    } else {
        &[&[SHORT], &[BURST]]
    };
    for phases in profiles {
        let directory = tempfile::tempdir_in(".")?;
        let path = directory.path().join("live.sqlite");
        let backup = directory.path().join("snapshot.sqlite");
        prepare(source, &path)?;
        let store = HistorianStore::open_with_policy(
            &path,
            HistoryPolicy {
                retention_days: NonZeroU64::new(30),
                min_free_bytes: NonZeroU64::new(10 * 1024 * 1024 * 1024),
                ..HistoryPolicy::default()
            },
        )?;
        println!(
            "{}",
            json!({"profile":if mixed {"mixed"}else{"live"},"tags":TAGS,"os":std::env::consts::OS,"arch":std::env::consts::ARCH,"debug_assertions":cfg!(debug_assertions)})
        );
        let limit = runtime.block_on(publish(phases, &store, &path, &backup))?;
        drop(store);
        let live = verify_file(&path, limit, true)?;
        let snapshot_rows = verify_file(&backup, limit, false)?;
        let restored = HistorianStore::open(&path)?;
        let restore_s = storage::track("restore", &path, &backup, || {
            let start = Instant::now();
            restored.restore_from_path(&backup)?;
            Ok(start.elapsed().as_secs_f64())
        })?;
        drop(restored);
        let (snapshot, reopen_s) = storage::track("reopen", &path, &backup, || {
            let start = Instant::now();
            let reopened = HistorianStore::open(&path)?;
            let elapsed = start.elapsed().as_secs_f64();
            let snapshot = verify_file(&path, limit, false)?;
            if mixed {
                for index in 0..PENS {
                    let points = reopened.read(
                        pen_name(index),
                        START,
                        END,
                        Aggregation::Avg,
                        PEN_BUCKETS,
                    )?;
                    verify_series(&points, PEN_BUCKETS, index)?;
                }
            }
            Ok((snapshot, elapsed))
        })?;
        ensure!(
            snapshot == snapshot_rows,
            "restored streams differ from snapshot"
        );
        println!(
            "{}",
            json!({"verified":live.iter().sum::<u64>(),"restored":snapshot.iter().sum::<u64>(),
            "snapshot_rows":snapshot_rows.iter().sum::<u64>(),"restore_s":restore_s,"reopen_s":reopen_s,
            "backup_bytes":fs::metadata(&backup)?.len()})
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_profile_preserves_baseline_and_keeps_burst_in_one_stream() {
        let counts: Vec<_> = MIXED
            .iter()
            .map(|phase| phase.rate * phase.seconds)
            .collect();
        assert_eq!(counts, [300000, 300000, 300000]);
        assert_eq!(MIXED.iter().filter(|phase| phase.maintenance).count(), 1);
        assert_eq!(MIXED[1].seconds, 60);
        assert_eq!(MIXED[2].seconds, 120);
        assert_eq!(SHORT.rate * SHORT.seconds, 150000);
    }

    #[test]
    fn first_empty_backlog_is_distinct_from_eventual_drain() {
        let mut observed = None;
        observe_recovery(&mut observed, 1, Duration::ZERO);
        assert!(observed.is_none());
        observe_recovery(&mut observed, 0, Duration::from_millis(20));
        observe_recovery(&mut observed, 0, Duration::from_millis(40));
        assert_eq!(observed, Some(Duration::from_millis(20)));
    }

    #[test]
    fn nearest_rank_includes_tail_and_converts_to_milliseconds() {
        let timings = (1..=100).rev().map(|n| n * 1_000_000).collect();
        assert_eq!(
            percentiles(timings, 1e6),
            json!({"p50":50.0,"p95":95.0,"p99":99.0})
        );
    }

    #[tokio::test]
    async fn stream_verifier_accepts_snapshot_prefix_and_detects_missing_quality_change() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("test.sqlite");
        let tags = TagStore::new();
        let store = HistorianStore::open(&path).unwrap();
        let recorder = spawn_recorder(
            tags.clone(),
            store,
            vec![HistoryTagConfig {
                path: "stream/0".into(),
                rate_ms: 0,
                deadband: 0.0,
            }],
        );
        for sequence in 0..52 {
            let quality = if sequence == 50 {
                Quality::Bad
            } else {
                Quality::Good
            };
            let value = sequence * TAGS;
            tags.publish_driver("stream/0", TagValue::Int(value as i64), quality, value);
        }
        recorder.shutdown().await.unwrap();
        let database = Connection::open(path).unwrap();
        assert_eq!(check_stream(&database, 0, 52, true).unwrap(), 52);
        assert_eq!(check_stream(&database, 0, 53, false).unwrap(), 52);
        assert!(check_stream(&database, 0, 53, true).is_err());
        assert_eq!(
            database
                .execute("DELETE FROM tag_history WHERE quality='bad'", [])
                .unwrap(),
            1
        );
        assert!(check_stream(&database, 0, 52, false).is_err());
    }
}
