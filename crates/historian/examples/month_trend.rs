//! Single-tag, 30-day trend fixture. Bulk loading is separate from measured reads
//! and does not exercise live recorder throughput or retention.
#![deny(missing_docs)]

use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use openwebhmi_historian::{Aggregation, HistorianStore, HistoryPoint};
use openwebhmi_protocol::{Quality, TagValue};
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};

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
    ensure!(
        points.len() == BUCKETS as usize,
        "expected {BUCKETS} buckets, got {}",
        points.len()
    );
    let mut output = Vec::with_capacity(points.len());
    for (bucket, point) in points.iter().enumerate() {
        let start = bucket as u64 * WIDTH;
        let average = (prefix_sum(start + WIDTH) - prefix_sum(start)) as f64 / WIDTH as f64;
        let quality = match bucket {
            120 => Quality::Bad,
            370 => Quality::Stale,
            _ => Quality::Good,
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

fn main() -> Result<()> {
    let path = Path::new("history.sqlite");
    let mut args = std::env::args().skip(1);
    let (kind, elapsed, points) = match (args.next().as_deref(), args.next()) {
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
        _ => bail!("usage: month_trend seed | query"),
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
