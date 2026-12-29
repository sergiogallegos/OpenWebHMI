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
use serde_json::json;
use tokio::runtime::Builder;
use tokio::time::interval;

use super::{END, FIXTURE_ID, PEN_BUCKETS, PENS, START, pen_name, verify_series};

const TAGS: u64 = 100;
const EXPIRED: i64 = 4096;
const TICKS: u64 = 3000;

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

fn workload(store: &HistorianStore, path: &Path, backup: &Path) -> Result<()> {
    let barrier = Barrier::new(PENS + 2);
    let before = recorded(path)?;
    ensure!(before > 0, "recorder stalled before maintenance");
    thread::scope(|scope| -> Result<()> {
        let copy = scope.spawn(|| -> Result<_> {
            barrier.wait();
            let start = Instant::now();
            store.backup_to_path(backup)?;
            Ok((start, Instant::now(), recorded(path)?))
        });
        let prune = scope.spawn(|| -> Result<_> {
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
        let (copy_start, copy_end, after) = copy
            .join()
            .map_err(|_| anyhow::anyhow!("backup panicked"))??;
        let (prune_start, prune_end, deleted) = prune
            .join()
            .map_err(|_| anyhow::anyhow!("retention panicked"))??;
        let mut first = None::<Instant>;
        let mut last = None::<Instant>;
        let mut overlap_start = copy_start.max(prune_start);
        let mut overlap_end = copy_end.min(prune_end);
        for (index, handle) in readers.into_iter().enumerate() {
            let (start, end, points) = handle
                .join()
                .map_err(|_| anyhow::anyhow!("read panicked"))??;
            first = Some(first.unwrap_or(start).min(start));
            last = Some(last.unwrap_or(end).max(end));
            overlap_start = overlap_start.max(start);
            overlap_end = overlap_end.min(end);
            verify_series(&points, PEN_BUCKETS, index)?;
        }
        let elapsed = last
            .context("no results")?
            .duration_since(first.context("no results")?)
            .as_secs_f64();
        let copied = recorded(backup)?;
        println!(
            "{}",
            json!({"read_s":elapsed,"within_five_seconds":elapsed<=5.0,
            "backup_s":copy_end.duration_since(copy_start).as_secs_f64(),
            "prune_s":prune_end.duration_since(prune_start).as_secs_f64(),
            "overlap_ms":overlap_end.saturating_duration_since(overlap_start).as_secs_f64()*1000.0,
            "deleted":deleted,"before":before,"snapshot_rows":copied,"after_copy":after,
            "wal_bytes":fs::metadata(path.with_extension("sqlite-wal"))?.len()})
        );
        ensure!(overlap_end > overlap_start, "workloads did not overlap");
        ensure!(
            before <= copied && copied < after,
            "no new live rows by backup completion"
        );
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

fn verify_file(path: &Path, limit: u64, complete: bool) -> Result<u64> {
    let database = reader(path)?;
    let mut total = 0;
    for tag in 0..TAGS {
        total += check_stream(&database, tag, limit, complete)?;
    }
    if complete {
        let expired: i64 = database.query_row(
            "SELECT count(*) FROM tag_history WHERE ts_ms < ?",
            [START as i64],
            |row| row.get(0),
        )?;
        ensure!(expired == 0, "expired rows survived retention");
    }
    Ok(total)
}

pub(super) fn measure(source: &Path) -> Result<()> {
    let runtime = Builder::new_multi_thread()
        .worker_threads(4)
        .enable_time()
        .build()?;
    for rate in [2500, 5000] {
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
        let per_tick = rate / 50;
        let limit = TICKS * per_tick / TAGS;
        println!("{}", json!({"scheduled_rate":rate,"tags":TAGS}));
        runtime.block_on(async {
            let recorder = spawn_recorder(tags.clone(), store.clone(), configs);
            let mut clock = interval(Duration::from_millis(20));
            let start = Instant::now();
            let mut worst = Duration::ZERO;
            let mut work = None;
            let mut max_pending = 0;
            let mut delayed_ticks = 0;

            for tick in 0..TICKS {
                let scheduled = clock.tick().await;
                worst = worst.max(scheduled.elapsed());
                let pending = tick * per_tick - recorder.committed_samples();
                max_pending = max_pending.max(pending);
                if pending > 0 {
                    delayed_ticks += 1;
                }
                if tick == 250 {
                    let (store, path, backup) = (store.clone(), path.clone(), backup.clone());
                    work = Some(tokio::task::spawn_blocking(move || {
                        workload(&store, &path, &backup)
                    }));
                }
                for offset in 0..per_tick {
                    let index = tick * per_tick + offset;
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
            }
            let published = start.elapsed();
            let pending_at_stop = limit * TAGS - recorder.committed_samples();
            let drain = Instant::now();
            recorder.shutdown().await?;
            println!(
                "{}",
                json!({
                    "published": limit * TAGS,
                    "max_pending_before_tick": max_pending,
                    "ticks_with_pending": delayed_ticks,
                    "pending_at_stop": pending_at_stop,
                    "publish_s": published.as_secs_f64(),
                    "max_tick_late_ms": worst.as_secs_f64() * 1000.0,
                    "drain_ms": drain.elapsed().as_secs_f64() * 1000.0
                })
            );
            work.context("missing workload")?.await?
        })?;
        drop(store);
        let live = verify_file(&path, limit, true)?;
        let restored = HistorianStore::open(&path)?;
        let start = Instant::now();
        restored.restore_from_path(&backup)?;
        let restore_s = start.elapsed().as_secs_f64();
        drop(restored);
        let snapshot = verify_file(&path, limit, false)?;
        ensure!(
            snapshot == recorded(&backup)? as u64,
            "wrong restored count"
        );
        println!(
            "{}",
            json!({"verified":live,"restored":snapshot,"restore_s":restore_s,
            "backup_bytes":fs::metadata(&backup)?.len()})
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
