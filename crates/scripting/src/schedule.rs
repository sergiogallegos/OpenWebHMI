//! Durable transitions and calculation slot admission for scheduled workers.
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

use openwebhmi_project_store::types::ScheduledJob;
use openwebhmi_protocol::CalculationLimits;
use tokio::sync::{Mutex, Semaphore, SemaphorePermit};

/// Persistent state changes serialized across activation and cancellation.
pub enum Change {
    /// Recover unfinished attempts and initialize enabled definitions.
    Activate(Vec<(String, ScheduledJob)>),
    /// Interrupt remaining attempts after supervisors stop.
    Stop,
    /// Read the remaining delay before the next eligible attempt.
    Delay(String),
    /// Commit an attempt before calling Python.
    Begin(String),
    /// Complete the active attempt and set the next deadline.
    Finish(String, Outcome),
}

/// Outcomes stored without arbitrary script-supplied exception text.
#[derive(Clone, Copy)]
pub enum Outcome {
    /// The script returned successfully.
    Complete,
    /// The script or worker failed.
    Failed,
    /// The wall time budget expired.
    Timeout,
    /// An owner interrupted the invocation.
    Cancelled,
}

/// Synchronous storage adapter. The host runs each operation off the async executor.
pub trait Journal: Send + std::fmt::Debug {
    /// Apply one transaction. Delay queries return milliseconds.
    fn apply(&mut self, revision: &str, change: Change) -> anyhow::Result<u64>;
}

/// Storage shared by successive live releases.
pub type SharedJournal = Arc<Mutex<Box<dyn Journal>>>;

/// Release-specific scheduling context.
#[derive(Debug, Clone)]
pub struct Schedule {
    /// Source revision controlling the active workers.
    pub revision: String,
    /// Per-worker limits from the verified manifest.
    pub limits: CalculationLimits,
    /// Slots shared with manual jobs and reports.
    pub slots: Arc<Semaphore>,
    /// Project-wide count of waiting requests.
    pub queued: Arc<AtomicUsize>,
    /// Private project journal.
    pub journal: SharedJournal,
}

struct Waiting<'a>(&'a AtomicUsize);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Schedule {
    pub(crate) async fn apply(&self, change: Change) -> anyhow::Result<u64> {
        // Take ownership before spawning so an aborted supervisor cannot write
        // an old transition after a newer release has already activated.
        let mut journal = self.journal.clone().lock_owned().await;
        let revision = self.revision.clone();
        tokio::task::spawn_blocking(move || journal.apply(&revision, change)).await?
    }

    pub(crate) async fn admit(&self, id: &str) -> anyhow::Result<SemaphorePermit<'_>> {
        let delay = self.apply(Change::Delay(id.into())).await?;
        tokio::time::sleep(Duration::from_millis(delay)).await;
        self.queued.fetch_add(1, Ordering::Relaxed);
        let _waiting = Waiting(&self.queued);
        Ok(self.slots.acquire().await?)
    }
}
