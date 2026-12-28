//! Short, synthetic gateway measurement. Run inside a fresh directory containing
//! projects/capacity. The launcher owns the temporary files and consumes stdout.
#![deny(missing_docs)]

use std::fs;
use std::io::{self, Write};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use openwebhmi_auth::{Role, SessionManager, UserStore};
use openwebhmi_gateway::project::DriverHandles;
use openwebhmi_gateway::server::{
    self, AuthContext, WebSocketLimits, WebSocketMetrics, WebSocketServerConfig,
};
use openwebhmi_historian::{
    Aggregation, HistorianStore, HistoryPoint, HistoryTagConfig, spawn_recorder,
};
use openwebhmi_project_store::ProjectStore;
use openwebhmi_protocol::{Quality, TagValue};
use openwebhmi_tag_engine::TagStore;
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpListener;
use tokio::task::{JoinSet, spawn_blocking};
use tokio::time::{self, Instant};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const TAGS: usize = 2_000;
const BATCH: usize = 90;
const TICKS: usize = 200;
const PERIOD: Duration = Duration::from_millis(50);
const PASSES: usize = BATCH * TICKS / TAGS;
const HISTORY: &str = "history.sqlite";
const LOGGED: usize = TAGS / 10;
// The synthetic source stamp identifies a pass even for repeating BOOL values.
// Only the gateway's observation time is a real clock for delivery measurements.
const SOURCE_EPOCH: u64 = 1_700_000_000_000;

fn path(index: usize) -> String {
    format!("station{}/tag{index}", index % 9 + 1)
}

fn value(index: usize, sequence: usize) -> TagValue {
    match index % 20 {
        0..=15 => TagValue::Int(sequence as i64),
        16..=18 => TagValue::Bool(sequence % 2 == 1),
        _ => TagValue::String(format!("value-{sequence}")),
    }
}

fn scheduled_update(number: usize) -> (usize, usize) {
    (number % TAGS, number / TAGS + 1)
}

fn publish(store: &TagStore, paths: &[String], index: usize, sequence: usize) {
    store.publish_driver(
        &paths[index],
        value(index, sequence),
        Quality::Good,
        SOURCE_EPOCH + sequence as u64,
    );
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn distribution(mut samples: [Duration; TICKS]) -> Value {
    samples.sort_unstable();
    let percentile = |percent: usize| milliseconds(samples[(percent * TICKS).div_ceil(100) - 1]);
    json!({"p50":percentile(50), "p95":percentile(95), "p99":percentile(99), "max":percentile(100)})
}

async fn generate(store: &TagStore, paths: &[String]) -> Value {
    let before = store.updates_total();
    let mut lag = [Duration::ZERO; TICKS];
    let mut duration = [Duration::ZERO; TICKS];
    let start = Instant::now();
    for tick in 0..TICKS {
        let scheduled = start + PERIOD * (tick + 1) as u32;
        time::sleep_until(scheduled).await;
        let actual = Instant::now();
        lag[tick] = actual.saturating_duration_since(scheduled);
        for update in tick * BATCH..(tick + 1) * BATCH {
            let (index, sequence) = scheduled_update(update);
            publish(store, paths, index, sequence);
        }
        duration[tick] = actual.elapsed();
    }
    let elapsed = milliseconds(start.elapsed());
    let published = store.updates_total() - before;
    json!({"kind":"done", "published":published, "elapsed_ms":elapsed,
        "tick_lag_ms":distribution(lag), "batch_publish_ms":distribution(duration)})
}

// Count commits, not queued publications. Bound the wait so missing rows become
// a failed measurement rather than an indefinitely stalled run.
async fn drain(expected: usize) -> Result<bool> {
    let mut check = time::interval(Duration::from_millis(25));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        check.tick().await;
        let rows = spawn_blocking(|| -> Result<i64> {
            let database = Connection::open_with_flags(HISTORY, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            Ok(database.query_row("SELECT count(*) FROM tag_history", [], |row| row.get(0))?)
        })
        .await??;
        if rows >= expected as i64 {
            return Ok(true);
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
    }
}

#[derive(Default)]
struct Verification {
    rows: usize,
    gaps: usize,
    mismatches: usize,
}

impl Verification {
    fn examine(&mut self, samples: &[HistoryPoint]) {
        self.rows += samples.len();
        let mut seen = [false; PASSES + 1];
        for (position, point) in samples.iter().enumerate() {
            if let TagValue::Int(sequence) = point.value
                && let Ok(index) = usize::try_from(sequence)
                && let Some(found) = seen.get_mut(index)
            {
                *found = true;
            }
            if point.quality != Quality::Good
                || point.value != TagValue::Int(position as i64)
                || (position > 0 && samples[position - 1].ts_ms >= point.ts_ms)
            {
                self.mismatches += 1;
            }
        }
        self.gaps += seen.iter().filter(|found| !**found).count();
    }
}

fn verify(historian: &HistorianStore, paths: &[String]) -> Result<Verification> {
    let mut check = Verification::default();
    for path in paths.iter().step_by(10) {
        let samples = historian.read(path, 0, u64::MAX, Aggregation::Raw, u32::MAX)?;
        check.examine(&samples);
    }
    Ok(check)
}

fn emit(message: Value) -> Result<()> {
    let mut output = io::stdout().lock();
    writeln!(output, "{message}")?;
    Ok(output.flush()?)
}

#[tokio::main]
async fn main() -> Result<()> {
    let projects = ProjectStore::open("projects")?;
    projects
        .load("capacity")
        .context("expected projects/capacity/project.toml")?;
    let store = TagStore::new();
    let paths: Vec<_> = (0..TAGS).map(path).collect();
    fs::File::create_new(HISTORY).context("use a new working directory for every trial")?;
    let historian = HistorianStore::open(HISTORY)?;
    server::set_default_historian(historian.clone());
    let configs = paths
        .iter()
        .step_by(10)
        .map(|path| HistoryTagConfig {
            path: path.into(),
            rate_ms: 1,
            deadband: 0.0,
        })
        .collect();
    let recorder = spawn_recorder(store.clone(), historian.clone(), configs);
    for index in 0..TAGS {
        publish(&store, &paths, index, 0);
    }
    ensure!(drain(LOGGED).await?, "historian seed incomplete");
    let seed_bytes = fs::metadata(HISTORY)?.len();
    let users = UserStore::memory()?;
    let viewer = users.create_user("viewer", &Uuid::new_v4().to_string(), vec![Role::Viewer])?;
    let sessions = SessionManager::new(rand::random::<[u8; 32]>(), Duration::from_secs(300));
    let token = sessions.issue_user(&viewer)?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("ws://{}", listener.local_addr()?);
    let config = WebSocketServerConfig {
        store: store.clone(),
        project_store: Some(projects),
        driver_handles: DriverHandles::new(),
        auth: Some(AuthContext::new(users, sessions)),
        tls: None,
        limits: WebSocketLimits::default(),
    };
    let shutdown = CancellationToken::new();
    let metrics = WebSocketMetrics::default();
    let gateway = tokio::spawn({
        let shutdown = shutdown.clone();
        let metrics = metrics.clone();
        async move {
            let mut tasks = JoinSet::new();
            server::serve_websocket_observed(listener, config, shutdown, &mut tasks, metrics)
                .await?;
            while let Some(result) = tasks.join_next().await {
                result?;
            }
            Ok::<_, anyhow::Error>(())
        }
    });
    let mut commands = BufReader::new(tokio::io::stdin()).lines();
    emit(json!({"kind":"ready","url":url,"token":token}))?;
    ensure!(
        commands.next_line().await?.as_deref() == Some("start"),
        "expected start"
    );
    // Full queues during initial subscription trigger a fresh snapshot. Report
    // these incidents separately from pressure during the scheduled updates.
    let seed_dropped = metrics.dropped();
    let mut report = generate(&store, &paths).await;
    let submitted = Instant::now();
    let complete = drain(LOGGED * (PASSES + 1)).await?;
    let drain_ms = milliseconds(submitted.elapsed());
    let final_mismatches = paths
        .iter()
        .enumerate()
        .filter(|(index, path)| {
            !store.get(*path).is_some_and(|item| {
                item.quality == Quality::Good
                    && item.value == value(*index, PASSES)
                    && item.driver_ts_ms == Some(SOURCE_EPOCH + PASSES as u64)
            })
        })
        .count();
    let query = Instant::now();
    let history = spawn_blocking(move || verify(&historian, &paths)).await??;
    let query_ms = milliseconds(query.elapsed());
    let bytes = fs::metadata(HISTORY)?.len();
    let fields = report.as_object_mut().context("missing report fields")?;
    fields.extend(serde_json::Map::from_iter([
        ("connections".into(), json!(metrics.connections())),
        ("subscriptions".into(), json!(metrics.subscriptions())),
        ("seed_dropped".into(), json!(seed_dropped)),
        ("dropped".into(), json!(metrics.dropped() - seed_dropped)),
        ("final_mismatches".into(), json!(final_mismatches)),
        ("history_complete".into(), json!(complete)),
        ("history_rows".into(), json!(history.rows)),
        (
            "history_admitted".into(),
            json!(history.rows.saturating_sub(LOGGED)),
        ),
        ("history_gaps".into(), json!(history.gaps)),
        ("history_mismatches".into(), json!(history.mismatches)),
        ("history_bytes".into(), json!(bytes)),
        (
            "history_growth_bytes".into(),
            json!(bytes.saturating_sub(seed_bytes)),
        ),
        ("history_drain_ms".into(), json!(drain_ms)),
        ("history_query_ms".into(), json!(query_ms)),
    ]));
    emit(report)?;
    ensure!(
        commands.next_line().await?.as_deref() == Some("stop"),
        "expected stop"
    );
    shutdown.cancel();
    gateway.await??;
    recorder.abort();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_path_gets_nine_ordered_updates_with_the_required_mix() {
        let mut positions = [0; TAGS];
        let mut mix = [0; 3];
        let mut admitted = 0;
        for number in 0..BATCH * TICKS {
            let (index, sequence) = scheduled_update(number);
            positions[index] += 1;
            assert_eq!(sequence, positions[index]);
            let sample = value(index, sequence);
            match &sample {
                TagValue::Int(_) => mix[0] += 1,
                TagValue::Bool(_) => mix[1] += 1,
                TagValue::String(_) => mix[2] += 1,
                other => panic!("unexpected sample {other:?}"),
            }
            if index % 10 == 0 {
                assert_eq!(sample, TagValue::Int(sequence as i64));
                admitted += 1;
            }
        }
        assert_eq!(positions, [9; 2_000]);
        assert_eq!(mix, [14_400, 2_700, 900]);
        assert_eq!(admitted, 1_800);
        assert_eq!(path(0), "station1/tag0");
        assert_eq!(path(1_999), "station2/tag1999");
        assert_eq!(value(16, 8), TagValue::Bool(false));
        assert_eq!(value(19, 9), TagValue::String("value-9".into()));
    }

    #[test]
    fn history_check_detects_loss_reordering_duplicates_and_bad_quality() {
        let mut samples = (0..=9)
            .map(|sequence| HistoryPoint {
                ts_ms: sequence,
                value: TagValue::Int(sequence as i64),
                quality: Quality::Good,
            })
            .collect::<Vec<_>>();
        let inspect = |points: &[HistoryPoint]| {
            let mut result = Verification::default();
            result.examine(points);
            (result.rows, result.gaps, result.mismatches)
        };
        assert_eq!(inspect(&samples), (10, 0, 0));
        assert_eq!(inspect(&samples[..9]), (9, 1, 0));
        samples.swap(3, 4);
        assert!(inspect(&samples).2 >= 2);
        samples.swap(3, 4);
        samples[1].quality = Quality::Bad;
        assert_eq!(inspect(&samples), (10, 0, 1));
        samples[6].value = TagValue::Int(5);
        assert_eq!(inspect(&samples), (10, 1, 2));
    }

    #[test]
    fn source_timing_uses_nearest_rank_in_milliseconds() {
        let samples = std::array::from_fn(|index| Duration::from_millis((TICKS - index) as u64));
        assert_eq!(
            distribution(samples),
            json!({"p50":100.0,"p95":190.0,"p99":198.0,"max":200.0})
        );
    }
}
