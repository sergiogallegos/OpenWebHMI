//! Live tag recorder.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use openwebhmi_protocol::{Quality, TagPath, TagValue};
use openwebhmi_tag_engine::{TagSnapshot, TagStore};
use thiserror::Error;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::{AbortHandle, JoinHandle};
use tracing::warn;

use crate::store::HistorianStore;

/// Pending samples accepted before the next producer receives an overload error.
pub const QUEUE_CAPACITY: usize = 4096;
/// Maximum number of samples committed in one transaction by the recorder.
pub const BATCH_SIZE: usize = 256;

/// Synchronous storage boundary used on a blocking worker.
pub trait HistorySink: Send + Sync + 'static {
    /// Commit all samples in order or return an error for the entire batch.
    fn commit(&self, samples: &[TagSnapshot]) -> anyhow::Result<()>;
}

impl HistorySink for HistorianStore {
    fn commit(&self, samples: &[TagSnapshot]) -> anyhow::Result<()> {
        self.write_batch(samples)
    }
}

/// A rejected sample never entered the queue.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum AdmissionError {
    /// The queue is saturated. Existing entries are preserved.
    #[error("historian queue full")]
    Full,
    /// The writer is no longer accepting samples.
    #[error("historian writer closed")]
    Closed,
}

type Outcome = Result<(), Arc<str>>;
type Pending = (TagSnapshot, oneshot::Sender<Outcome>);

/// An admitted sample. Dropping the receipt does not cancel the write.
#[derive(Debug)]
pub struct CommitReceipt(oneshot::Receiver<Outcome>);

impl CommitReceipt {
    /// Wait for the transaction result. A lost worker leaves the outcome unknown.
    pub async fn committed(self) -> anyhow::Result<()> {
        self.0
            .await
            .map_err(|_| anyhow::anyhow!("historian commit outcome unknown"))?
            .map_err(|message| anyhow::anyhow!("{message}"))
    }
}

/// Shared bounded recorder input.
#[derive(Clone)]
pub struct HistoryWriter {
    input: mpsc::Sender<Pending>,
    committed: Arc<AtomicU64>,
}

impl HistoryWriter {
    /// Start a worker. Drop all inputs and await the returned task to drain pending writes.
    pub fn spawn(sink: impl HistorySink) -> (Self, JoinHandle<()>) {
        let (sender, mut receiver) = mpsc::channel::<Pending>(QUEUE_CAPACITY);
        let sink = Arc::new(sink);
        let writer = Self {
            input: sender,
            committed: Arc::new(AtomicU64::new(0)),
        };
        let committed = writer.committed.clone();
        let worker = tokio::spawn(async move {
            let mut pending = Vec::with_capacity(BATCH_SIZE);
            while receiver.recv_many(&mut pending, BATCH_SIZE).await != 0 {
                let (samples, receipts): (Vec<_>, Vec<_>) = pending.drain(..).unzip();
                let storage = sink.clone();
                let result = tokio::task::spawn_blocking(move || storage.commit(&samples)).await;
                let outcome: Outcome = match result {
                    Ok(Ok(())) => {
                        committed.fetch_add(receipts.len() as u64, Ordering::Relaxed);
                        Ok(())
                    }
                    Ok(Err(error)) => Err(format!("historian batch failed: {error:#}").into()),
                    Err(error) => Err(format!("historian commit outcome unknown: {error}").into()),
                };
                if let Err(error) = &outcome {
                    warn!(%error, samples = receipts.len(), "historian batch was not acknowledged");
                }
                for receipt in receipts {
                    let _ = receipt.send(outcome.clone());
                }
            }
        });
        (writer, worker)
    }

    /// Admit immediately or reject the newest sample without evicting earlier entries.
    pub fn try_submit(&self, sample: TagSnapshot) -> Result<CommitReceipt, AdmissionError> {
        let (sender, receiver) = oneshot::channel();
        self.input
            .try_send((sample, sender))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => AdmissionError::Full,
                mpsc::error::TrySendError::Closed(_) => AdmissionError::Closed,
            })?;
        Ok(CommitReceipt(receiver))
    }
}

/// Per-tag history recording configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryTagConfig {
    /// Tag path to record.
    pub path: TagPath,
    /// Minimum interval while quality remains unchanged.
    pub rate_ms: u64,
    /// Numeric deadband. Non-numeric values ignore it.
    pub deadband: f64,
}

/// Join handle for a group of tag recorder tasks.
pub struct RecorderHandle {
    tag_store: TagStore,
    writer: HistoryWriter,
    worker: JoinHandle<()>,
    drain: watch::Sender<()>,
    handles: HashMap<TagPath, AbortHandle>,
    configs: HashMap<TagPath, HistoryTagConfig>,
}

impl RecorderHandle {
    /// Number of samples successfully committed since this recorder started.
    /// Filtered, rejected and failed samples do not advance this counter.
    pub fn committed_samples(&self) -> u64 {
        self.writer.committed.load(Ordering::Relaxed)
    }

    /// Replace the logged-tag set, aborting removed tags and spawning added tags.
    pub fn update_configs(&mut self, configs: Vec<HistoryTagConfig>) {
        let next = configs_by_path(configs);
        let removed = self
            .handles
            .keys()
            .filter(|path| !next.contains_key(*path))
            .cloned()
            .collect::<Vec<_>>();
        for path in removed {
            if let Some(handle) = self.handles.remove(&path) {
                handle.abort();
            }
        }
        for (path, config) in next {
            if let Some(existing) = self.handles.get(&path) {
                if self.configs.get(&path) == Some(&config) {
                    continue;
                }
                existing.abort();
                self.handles.remove(&path);
            }
            if !self.handles.contains_key(&path) {
                self.handles.insert(
                    path.clone(),
                    spawn_one(
                        &self.tag_store,
                        self.writer.clone(),
                        self.drain.subscribe(),
                        config.clone(),
                    ),
                );
            }
            self.configs.insert(path, config);
        }
        self.configs
            .retain(|path, _| self.handles.contains_key(path));
    }

    /// Drain each subscription's pending publications, then finish admitted batches.
    /// Stop publishers first to establish a common cutoff across all tags.
    pub async fn shutdown(self) -> Result<(), tokio::task::JoinError> {
        self.drain.send_replace(());
        drop(self.writer);
        self.worker.await
    }

    /// Stop subscriptions without waiting for admitted batches.
    pub fn abort(self) {
        for (_, handle) in self.handles {
            handle.abort();
        }
    }
}

/// Spawn recorders for configured tags.
pub fn spawn_recorder(
    tag_store: TagStore,
    historian: HistorianStore,
    configs: Vec<HistoryTagConfig>,
) -> RecorderHandle {
    let (writer, worker) = HistoryWriter::spawn(historian);
    let (drain, _) = watch::channel(());
    let configs = configs_by_path(configs);
    let handles = configs
        .values()
        .cloned()
        .map(|config| {
            let path = config.path.clone();
            (
                path,
                spawn_one(&tag_store, writer.clone(), drain.subscribe(), config),
            )
        })
        .collect();
    RecorderHandle {
        tag_store,
        writer,
        worker,
        drain,
        handles,
        configs,
    }
}

fn spawn_one(
    tag_store: &TagStore,
    writer: HistoryWriter,
    drain: watch::Receiver<()>,
    config: HistoryTagConfig,
) -> AbortHandle {
    let (initial, receiver) = tag_store.subscribe_with_snapshot(&config.path);
    tokio::spawn(run_one(initial, receiver, writer, drain, config)).abort_handle()
}

async fn run_one(
    initial: Option<TagSnapshot>,
    mut receiver: broadcast::Receiver<TagSnapshot>,
    writer: HistoryWriter,
    mut drain: watch::Receiver<()>,
    config: HistoryTagConfig,
) {
    let mut state = FilterState::default();
    if let Some(snapshot) = initial {
        maybe_write(&writer, &config, &mut state, snapshot).await;
    }
    let mut remaining = None;
    loop {
        let event = match remaining {
            Some(0) => break,
            Some(_) => receiver.recv().await,
            None => tokio::select! {
                biased;
                signal = drain.changed() => {
                    if signal.is_err() { break; }
                    // Continuing publishers must not extend shutdown indefinitely.
                    remaining = Some(receiver.len());
                    continue;
                }
                event = receiver.recv() => event,
            },
        };
        let consumed = match event {
            Ok(snapshot) => {
                maybe_write(&writer, &config, &mut state, snapshot).await;
                1
            }
            Err(broadcast::error::RecvError::Lagged(skipped)) => {
                warn!(path = %config.path, skipped, "historian recorder lagged");
                skipped as usize
            }
            Err(broadcast::error::RecvError::Closed) => break,
        };
        if let Some(count) = &mut remaining {
            *count = count.saturating_sub(consumed);
        }
    }
}

#[derive(Default)]
struct FilterState {
    last_logged_ts: Option<u64>,
    last_numeric: Option<f64>,
    last_quality: Option<Quality>,
}

async fn maybe_write(
    writer: &HistoryWriter,
    config: &HistoryTagConfig,
    state: &mut FilterState,
    snapshot: TagSnapshot,
) {
    // A quality transition remains significant even when the reading recovers at the same value.
    let numeric = numeric_value(&snapshot.value);
    if state.last_quality == Some(snapshot.quality) {
        if let Some(last_ts) = state.last_logged_ts
            && snapshot.ts.saturating_sub(last_ts) < config.rate_ms
        {
            return;
        }
        if let (Some(value), Some(last)) = (numeric, state.last_numeric)
            && (value - last).abs() < config.deadband
        {
            return;
        }
    }
    let ts = snapshot.ts;
    let quality = snapshot.quality;
    let receipt = match writer.try_submit(snapshot) {
        Ok(receipt) => receipt,
        Err(error) => {
            warn!(path = %config.path, ts, %error, "historian sample rejected");
            return;
        }
    };
    if let Err(error) = receipt.committed().await {
        warn!(path = %config.path, ts, %error, "historian sample not acknowledged");
        return;
    }
    state.last_logged_ts = Some(ts);
    state.last_quality = Some(quality);
    state.last_numeric = numeric;
}

fn numeric_value(value: &TagValue) -> Option<f64> {
    match value {
        TagValue::Int(value) => Some(*value as f64),
        TagValue::Real(value) => Some(*value),
        TagValue::Bool(_) | TagValue::String(_) => None,
    }
}

/// Diff helper used by gateway hot-reload integration.
pub fn configs_by_path(configs: Vec<HistoryTagConfig>) -> HashMap<TagPath, HistoryTagConfig> {
    configs
        .into_iter()
        .map(|config| (config.path.clone(), config))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Aggregation;

    fn sample(index: u64) -> TagSnapshot {
        TagSnapshot {
            path: "flow".into(),
            value: TagValue::Int(index as i64),
            quality: Quality::Good,
            ts: 7,
            driver_ts_ms: Some(index),
        }
    }

    #[tokio::test]
    async fn acknowledged_batch_survives_process_exit() {
        const CHILD: &str = "OPENWEBHMI_HISTORIAN_EXIT_TEST";
        if let Some(path) = std::env::var_os(CHILD) {
            std::fs::File::create_new(&path).unwrap();
            let store = HistorianStore::open(path).unwrap();
            let (writer, _worker) = HistoryWriter::spawn(store);
            let receipts: Vec<_> = (0..64)
                .map(|index| writer.try_submit(sample(index)).unwrap())
                .collect();
            for receipt in receipts {
                receipt.committed().await.unwrap();
            }
            // Skip destructors and SQLite's clean-close checkpoint.
            std::process::exit(42);
        }

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("history.sqlite");
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "recorder::tests::acknowledged_batch_survives_process_exit",
            ])
            .env(CHILD, &path)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(42));
        let store = HistorianStore::open(&path).unwrap();
        let raw = store.read("flow", 7, 7, Aggregation::Raw, 65).unwrap();
        assert_eq!(raw.len(), 64);
        for (index, point) in raw.iter().enumerate() {
            assert_eq!(point.value, TagValue::Int(index as i64));
        }
        let database = rusqlite::Connection::open(path).unwrap();
        let matching: i64 = database.query_row(
            "SELECT count(*) FROM tag_history WHERE sequence = driver_ts_ms AND quality = 'good'",
            [], |row| row.get(0)).unwrap();
        assert_eq!(matching, 64);
    }

    struct PausedSink {
        entered: std::sync::Mutex<Option<oneshot::Sender<()>>>,
        resume: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
        batches: Arc<std::sync::Mutex<Vec<usize>>>,
    }

    impl HistorySink for PausedSink {
        fn commit(&self, samples: &[TagSnapshot]) -> anyhow::Result<()> {
            self.batches.lock().unwrap().push(samples.len());
            if let Some(sender) = self.entered.lock().unwrap().take() {
                sender.send(()).unwrap();
                self.resume.lock().unwrap().recv()?;
            }
            Ok(())
        }
    }

    #[tokio::test]
    async fn slow_sink_bounds_admission_and_drains_after_close() {
        let (entered, waiting) = oneshot::channel();
        let (resume, gate) = std::sync::mpsc::sync_channel(1);
        let batches = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (writer, worker) = HistoryWriter::spawn(PausedSink {
            entered: std::sync::Mutex::new(Some(entered)),
            resume: std::sync::Mutex::new(gate),
            batches: batches.clone(),
        });
        let mut first = writer.try_submit(sample(0)).unwrap();
        waiting.await.unwrap();
        let receipts: Vec<_> = (1..=QUEUE_CAPACITY)
            .map(|index| writer.try_submit(sample(index as u64)).unwrap())
            .collect();
        assert_eq!(
            writer.try_submit(sample(5000)).unwrap_err(),
            AdmissionError::Full
        );
        assert_eq!(first.0.try_recv(), Err(oneshot::error::TryRecvError::Empty));
        drop(writer);
        resume.send(()).unwrap();
        worker.await.unwrap();
        first.committed().await.unwrap();
        for receipt in receipts {
            receipt.committed().await.unwrap();
        }
        let sizes = batches.lock().unwrap();
        assert_eq!(sizes.iter().sum::<usize>(), QUEUE_CAPACITY + 1);
        assert_eq!(sizes.iter().max(), Some(&BATCH_SIZE));
    }

    #[tokio::test]
    async fn failed_batch_rolls_back_every_receipt_and_writer_recovers() {
        let store = HistorianStore::memory().unwrap();
        let (writer, worker) = HistoryWriter::spawn(store.clone());
        let first = writer.try_submit(sample(1)).unwrap();
        let invalid = writer.try_submit(sample(u64::MAX)).unwrap();
        assert!(first.committed().await.is_err());
        assert!(invalid.committed().await.is_err());
        assert_eq!(writer.committed.load(Ordering::Relaxed), 0);
        assert!(
            store
                .read("flow", 0, 10, Aggregation::Raw, 2)
                .unwrap()
                .is_empty()
        );
        writer
            .try_submit(sample(2))
            .unwrap()
            .committed()
            .await
            .unwrap();
        assert_eq!(writer.committed.load(Ordering::Relaxed), 1);
        drop(writer);
        worker.await.unwrap();
        assert_eq!(
            store
                .read("flow", 0, 10, Aggregation::Raw, 2)
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn recovery_at_unchanged_value_survives_deadband_and_rate_limits() {
        let historian = HistorianStore::memory().unwrap();
        let (writer, worker) = HistoryWriter::spawn(historian.clone());
        let config = HistoryTagConfig {
            path: "flow".into(),
            rate_ms: 100,
            deadband: 0.1,
        };
        let mut state = FilterState::default();
        for (ts, quality, value) in [
            (1, Quality::Good, TagValue::Real(20.0)),
            (2, Quality::Stale, TagValue::Real(20.0)),
            (3, Quality::Bad, TagValue::Real(20.0)),
            (4, Quality::Good, TagValue::Real(20.0)),
            (101, Quality::Bad, TagValue::String("reconfiguring".into())),
            (102, Quality::Good, TagValue::Real(20.0)),
            (300, Quality::Good, TagValue::Real(20.0)),
        ] {
            maybe_write(
                &writer,
                &config,
                &mut state,
                TagSnapshot {
                    ts,
                    driver_ts_ms: Some(999),
                    quality,
                    value,
                    path: config.path.clone(),
                },
            )
            .await;
        }
        drop(writer);
        worker.await.unwrap();
        let samples = historian
            .read("flow", 0, 300, Aggregation::Raw, 10)
            .unwrap();
        assert_eq!(
            samples
                .iter()
                .map(|point| (point.ts_ms, point.quality))
                .collect::<Vec<_>>(),
            [
                (1, Quality::Good),
                (2, Quality::Stale),
                (3, Quality::Bad),
                (4, Quality::Good),
                (101, Quality::Bad),
                (102, Quality::Good)
            ]
        );
    }
}
