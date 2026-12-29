//! Single-tag and eight-pen 30-day trend fixtures, including live recording under maintenance.
#![deny(missing_docs)]

#[path = "month_trend/live.rs"]
mod live;
#[path = "month_trend/storage.rs"]
mod storage;

use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::path::Path;
use std::sync::Barrier;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use openwebhmi_historian::{Aggregation, HistorianStore, HistoryPoint, recorder::HistoryWriter};
use openwebhmi_protocol::{Quality, TagValue};
use openwebhmi_tag_engine::TagSnapshot;
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};
use tokio::runtime::Builder;
use tokio::time::interval;

const PENS: usize = 8;
const PEN_BUCKETS: u32 = 2_000;
const FIXTURE_ID: i64 = 0x50454e31;
const TAG: &str = "station1/temperature";
const START: u64 = 1_700_000_000_000;
const ROWS: u64 = 30 * 24 * 60 * 60;
const BUCKETS: u32 = 500;
const WIDTH: u64 = ROWS / BUCKETS as u64;
const END: u64 = START + ROWS * 1_000;
const BAD_AT: u64 = 120 * WIDTH + WIDTH / 2;
const STALE_AT: u64 = 370 * WIDTH + WIDTH / 2;

fn seed(path: &Path, indices: Range<u64>) -> Result<()> {
    fs::File::create_new(path).context("seed requires a fresh directory")?;
    drop(HistorianStore::open(path)?);
    let mut database = Connection::open(path)?;
    let transaction = database.transaction()?;
    transaction.execute("INSERT INTO tag_dictionary(tag_path) VALUES (?)", [TAG])?;
    let tag_id = transaction.last_insert_rowid();
    let values = (0..100)
        .map(|value| serde_json::to_string(&TagValue::Int(value)))
        .collect::<serde_json::Result<Vec<_>>>()?;
    {
        let mut insert = transaction.prepare(
            "INSERT INTO tag_history(tag_id, ts_ms, value, quality) VALUES (?, ?, ?, ?)",
        )?;
        for index in indices {
            let quality = match index {
                BAD_AT => "bad",
                STALE_AT => "stale",
                _ => "good",
            };
            insert.execute(params![
                tag_id,
                i64::try_from(START + index * 1_000)?,
                values[(index % 100) as usize],
                quality,
            ])?;
        }
    }
    transaction.commit()?;
    Ok(())
}

fn row_count(path: &Path) -> Result<i64> {
    let reader = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    Ok(reader.query_row(
        "SELECT count(*) FROM tag_history
         WHERE tag_id = (SELECT tag_id FROM tag_dictionary WHERE tag_path = ?)
         AND ts_ms BETWEEN ? AND ?",
        params![TAG, START as i64, END as i64],
        |row| row.get(0),
    )?)
}

// An independent sum over the repeating sequence 0..99. The boundary is exclusive.
fn prefix_sum(count: u64) -> u64 {
    let tail = count % 100;
    count / 100 * 4_950 + tail * tail.saturating_sub(1) / 2
}

fn verify(points: &[HistoryPoint]) -> Result<Vec<Value>> {
    verify_series(points, BUCKETS, 0)
}

fn verify_series(points: &[HistoryPoint], buckets: u32, pen: usize) -> Result<Vec<Value>> {
    let mut output = Vec::with_capacity(points.len());
    let width = ROWS / u64::from(buckets);
    ensure!(
        points.len() == buckets as usize,
        "expected {buckets} buckets, got {}",
        points.len()
    );

    for (bucket, point) in points.iter().enumerate() {
        let start = bucket as u64 * width;
        let marker = if bucket == 0 { pen as u64 } else { 0 };
        let average =
            (prefix_sum(start + width) - prefix_sum(start) + marker) as f64 / width as f64;
        let quality = if start / width == BAD_AT / width {
            Quality::Bad
        } else if start / width == STALE_AT / width {
            Quality::Stale
        } else {
            Quality::Good
        };
        ensure!(
            point.ts_ms == START + start * 1_000,
            "wrong timestamp in bucket {bucket}"
        );
        let TagValue::Real(value) = point.value else {
            bail!("expected a real average in bucket {bucket}");
        };
        ensure!(value == average, "wrong average in bucket {bucket}");
        ensure!(point.quality == quality, "wrong quality in bucket {bucket}");
        output.push(json!({"ts_ms":point.ts_ms, "value":value, "quality":point.quality}));
    }
    Ok(output)
}

fn pen_name(index: usize) -> String {
    format!("station{}/temperature", index + 1)
}

fn seed_pens(path: &Path) -> Result<()> {
    seed(path, 0..ROWS)?;
    let mut connection = Connection::open(path)?;
    for index in 1..PENS {
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO tag_dictionary(tag_path) VALUES (?)",
            [pen_name(index)],
        )?;
        let rows = transaction.execute(
            "INSERT INTO tag_history(tag_id, ts_ms, value, quality)
             SELECT ?1, ts_ms, value, quality FROM tag_history
             WHERE tag_id = (SELECT tag_id FROM tag_dictionary WHERE tag_path = ?2)",
            params![transaction.last_insert_rowid(), TAG],
        )?;
        ensure!(rows == ROWS as usize, "incomplete pen {index}");
        // Distinguish the eight series so cross-tag reads cannot pass verification.
        transaction.execute(
            "UPDATE tag_history SET value = ? WHERE tag_id = ? AND ts_ms = ?",
            params![
                serde_json::to_string(&TagValue::Int(index as i64))?,
                transaction.last_insert_rowid(),
                START as i64
            ],
        )?;
        transaction.commit()?;
    }
    connection.pragma_update(None, "application_id", FIXTURE_ID)?;
    Ok(())
}

fn measure_pens(path: &Path) -> Result<()> {
    ensure!(path.is_file(), "run seed-pens first");
    let database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let fixture_id: i64 = database.query_row("PRAGMA application_id", [], |row| row.get(0))?;
    ensure!(
        fixture_id == FIXTURE_ID,
        "refusing writes outside the eight-pen fixture"
    );
    drop(database);
    let store = HistorianStore::open(path)?;
    let database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut sequence: i64 = database.query_row(
        "SELECT coalesce(max(ts_ms), 0) FROM tag_history
         WHERE tag_id = (SELECT tag_id FROM tag_dictionary WHERE tag_path = 'live')",
        [],
        |row| row.get(0),
    )?;
    for trial in 1..=3 {
        let barrier = Barrier::new(PENS + 1);
        let mut commits = Vec::new();
        let before = sequence;
        let results = thread::scope(|scope| -> Result<Vec<_>> {
            let readers: Vec<_> = (0..PENS)
                .map(|index| {
                    let store = &store;
                    let barrier = &barrier;
                    scope.spawn(move || -> Result<_> {
                        let name = pen_name(index);
                        barrier.wait();
                        let start = Instant::now();
                        let points = store.read(name, START, END, Aggregation::Avg, PEN_BUCKETS)?;
                        Ok((start, Instant::now(), points))
                    })
                })
                .collect();
            barrier.wait();
            while readers.iter().any(|reader| !reader.is_finished()) {
                sequence += 1;
                let start = Instant::now();
                store.write_sample(
                    "live",
                    sequence as u64,
                    &TagValue::Int(sequence),
                    Quality::Good,
                )?;
                commits.push((start, Instant::now()));
            }
            readers
                .into_iter()
                .map(|reader| {
                    reader
                        .join()
                        .map_err(|_| anyhow::anyhow!("reader panicked"))?
                })
                .collect()
        })?;
        let first = results
            .iter()
            .map(|result| result.0)
            .min()
            .context("no readers")?;
        let last = results
            .iter()
            .map(|result| result.1)
            .max()
            .context("no readers")?;
        let all_started = results
            .iter()
            .map(|result| result.0)
            .max()
            .context("no readers")?;
        let first_finished = results
            .iter()
            .map(|result| result.1)
            .min()
            .context("no readers")?;
        let concurrent = commits
            .iter()
            .filter(|(start, end)| *start >= all_started && *end <= first_finished)
            .count();
        ensure!(concurrent > 0, "no commit during eight overlapping reads");
        for (index, (_, _, points)) in results.into_iter().enumerate() {
            verify_series(&points, PEN_BUCKETS, index)?;
        }
        let recorded: i64 = database.query_row(
            "SELECT count(*) FROM tag_history WHERE tag_id = (SELECT tag_id FROM tag_dictionary WHERE tag_path = 'live') AND ts_ms > ?",
            [before], |row| row.get(0))?;
        ensure!(recorded == sequence - before, "missing live samples");
        let elapsed = last.duration_since(first).as_secs_f64();
        println!(
            "{}",
            json!({"trial":trial, "seconds":elapsed, "within_five_seconds": elapsed <= 5.0,
            "points": PENS * PEN_BUCKETS as usize, "writes":recorded, "writes_during_all_reads":concurrent,
            "max_write_ms": commits.iter().map(|(start,end)| end.duration_since(*start).as_secs_f64()*1000.0).fold(0.0, f64::max),
            "wal_bytes":fs::metadata(path.with_extension("sqlite-wal"))?.len()})
        );
    }
    Ok(())
}

async fn paced_writes(
    store: &HistorianStore,
    rate: u64,
    first: u64,
    committed: &AtomicU64,
) -> Result<()> {
    let (writer, worker) = HistoryWriter::spawn(store.clone());
    let mut clock = interval(Duration::from_millis(20));
    let start = Instant::now();
    let mut worst_delay = Duration::ZERO;
    let mut receipts = Vec::new();
    for tick in 0..3000 {
        let scheduled = clock.tick().await;
        for offset in 0..rate / 50 {
            let index = first + tick * (rate / 50) + offset;
            receipts.push(writer.try_submit(TagSnapshot {
                path: "paced".into(),
                ts: index / 10,
                driver_ts_ms: Some(index),
                value: TagValue::Int(index as i64),
                quality: Quality::Good,
            })?);
        }
        for receipt in receipts.drain(..) {
            receipt.committed().await?;
            committed.fetch_add(1, Ordering::Relaxed);
        }
        worst_delay = worst_delay.max(scheduled.elapsed());
    }
    drop(writer);
    worker.await?;
    println!(
        "{}",
        json!({"rate":rate, "acknowledged": committed.load(Ordering::Relaxed),
        "elapsed_s":start.elapsed().as_secs_f64(), "worst_tick_to_commit_ms":worst_delay.as_secs_f64()*1000.0})
    );
    Ok(())
}

async fn concurrent_trends(store: &HistorianStore, committed: &AtomicU64) -> Result<()> {
    for trial in 1..=3 {
        let before = committed.load(Ordering::Relaxed);
        let start = Instant::now();
        let mut readers = Vec::new();
        for index in 0..PENS {
            let store = store.clone();
            readers.push(tokio::task::spawn_blocking(move || {
                store.read(pen_name(index), START, END, Aggregation::Avg, PEN_BUCKETS)
            }));
        }
        let mut results = Vec::new();
        for reader in readers {
            results.push(reader.await??);
        }
        let elapsed = start.elapsed().as_secs_f64();
        let writes = committed.load(Ordering::Relaxed) - before;
        ensure!(writes > 0, "no acknowledged writes during reads");
        for (index, points) in results.iter().enumerate() {
            verify_series(points, PEN_BUCKETS, index)?;
        }
        println!(
            "{}",
            json!({"trial": trial, "read_s":elapsed, "writes_during_read":writes,
            "within_five_seconds":elapsed <= 5.0})
        );
    }
    Ok(())
}

fn measure_batches(path: &Path) -> Result<()> {
    let database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let fixture_id: i64 = database.query_row("PRAGMA application_id", [], |row| row.get(0))?;
    ensure!(fixture_id == FIXTURE_ID, "expected eight-pen fixture");
    drop(database);
    let runtime = Builder::new_current_thread().enable_time().build()?;
    for rate in [2500_u64, 5000] {
        let store = HistorianStore::open(path)?;
        let database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let first: i64 = database.query_row(
            "SELECT coalesce(max(driver_ts_ms)+1,0) FROM tag_history WHERE tag_id =
            (SELECT tag_id FROM tag_dictionary WHERE tag_path='paced')",
            [],
            |row| row.get(0),
        )?;
        drop(database);
        let committed = AtomicU64::new(0);
        runtime.block_on(async {
            tokio::try_join!(
                paced_writes(&store, rate, first as u64, &committed),
                concurrent_trends(&store, &committed)
            )
        })?;
        drop(store);
        let database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut statement = database.prepare(
            "SELECT ts_ms,driver_ts_ms,value,quality FROM tag_history
           WHERE tag_id=(SELECT tag_id FROM tag_dictionary WHERE tag_path='paced')
           AND driver_ts_ms >= ? ORDER BY ts_ms,sequence",
        )?;
        let mut rows = statement.query([first])?;
        for index in first..first + (rate * 60) as i64 {
            let row = rows.next()?.context("missing acknowledged sample")?;
            ensure!(
                row.get::<_, i64>(0)? == index / 10
                    && row.get::<_, i64>(1)? == index
                    && serde_json::from_str::<TagValue>(&row.get::<_, String>(2)?)?
                        == TagValue::Int(index)
                    && row.get::<_, String>(3)? == "good",
                "sample mismatch at {index}"
            );
        }
        ensure!(rows.next()?.is_none(), "unexpected extra sample");
        println!(
            "{}",
            json!({"verified_after_reopen": rate * 60, "file_bytes": fs::metadata(path)?.len()})
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let path = Path::new("history.sqlite");
    let pens_path = Path::new("pens.sqlite");
    let mut args = std::env::args().skip(1);
    let (kind, elapsed, points) = match (args.next().as_deref(), args.next()) {
        (Some("live"), None) => return live::measure(pens_path, false),
        (Some("mixed"), None) => return live::measure(pens_path, true),
        (Some("batches"), None) => return measure_batches(pens_path),
        (Some("pens"), None) => return measure_pens(pens_path),
        (Some("seed-pens"), None) => return seed_pens(pens_path),
        (Some("seed"), None) => {
            let start = Instant::now();
            seed(path, 0..ROWS)?;
            ("seed", start.elapsed(), None)
        }
        (Some("query"), None) => {
            ensure!(path.is_file(), "run month_trend seed first");
            let historian = HistorianStore::open(path)?;
            let start = Instant::now();
            let points = historian.read(TAG, START, END, Aggregation::Avg, BUCKETS)?;
            let elapsed = start.elapsed();
            ("query", elapsed, Some(verify(&points)?))
        }
        _ => bail!("usage: month_trend seed | query | seed-pens | pens | batches | live | mixed"),
    };
    // Query the count after the timed read to avoid priming SQLite's data pages.
    let rows = row_count(path)?;
    ensure!(
        rows == ROWS as i64,
        "expected {ROWS} input rows, got {rows}"
    );
    let mut report = json!({
        "kind":kind, "elapsed_ms":elapsed.as_secs_f64() * 1_000.0,
        "rows":rows, "bytes":fs::metadata(path)?.len()
    });
    if let Some(points) = points {
        report["points"] = Value::Array(points);
    }
    println!("{report}");
    io::stdout().flush()?;
    if kind == "query" {
        // The launcher samples process peak memory after consuming the report.
        let mut command = String::new();
        let bytes = io::stdin().read_line(&mut command)?;
        ensure!(
            bytes == 0 || command.trim() == "stop",
            "expected stop or EOF"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_store_reads_bulk_rows_and_both_quality_markers() {
        for (bucket, quality) in [(120, Quality::Bad), (370, Quality::Stale)] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("history.sqlite");
            let start = bucket * 5_184;
            seed(&path, start..start + 5_184).unwrap();
            assert!(seed(&path, 0..1).is_err());
            assert_eq!(row_count(&path).unwrap(), 5_184);
            let historian = HistorianStore::open(path).unwrap();
            let points = historian
                .read(TAG, START, END, Aggregation::Avg, BUCKETS)
                .unwrap();
            assert_eq!(points.len(), 1);
            assert_eq!(points[0].ts_ms, START + start * 1_000);
            assert_eq!(points[0].quality, quality);
            let center = START + (start + 2_592) * 1_000;
            let raw = historian
                .read(TAG, center - 1_000, center + 1_000, Aggregation::Raw, 3)
                .unwrap();
            assert_eq!(
                raw.iter().map(|point| point.quality).collect::<Vec<_>>(),
                [Quality::Good, quality, Quality::Good]
            );
        }
    }

    #[test]
    fn analytic_check_matches_direct_sums_and_rejects_changed_output() {
        let mut samples: Vec<_> = (0..500_u64)
            .map(|bucket| {
                let first = bucket * 5_184;
                let total: u64 = (first..first + 5_184).map(|index| index % 100).sum();
                HistoryPoint {
                    ts_ms: START + first * 1_000,
                    value: TagValue::Real(total as f64 / 5_184.0),
                    quality: match bucket {
                        120 => Quality::Bad,
                        370 => Quality::Stale,
                        _ => Quality::Good,
                    },
                }
            })
            .collect();
        assert!(verify_series(&samples, BUCKETS, 1).is_err());
        let output = verify(&samples).unwrap();
        assert!(output[0]["value"].is_number());
        assert_eq!(output[120]["quality"], "bad");
        assert_eq!(output[370]["quality"], "stale");
        assert!(verify(&samples[..499]).is_err());
        samples[370].quality = Quality::Good;
        assert!(verify(&samples).is_err());
        samples[370].quality = Quality::Stale;
        samples[120].ts_ms += 1;
        assert!(verify(&samples).is_err());
        samples[120].ts_ms -= 1;
        samples[499].value = TagValue::Real(0.0);
        assert!(verify(&samples).is_err());
    }
}
