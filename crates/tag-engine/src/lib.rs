//! In-memory tag store with publish/subscribe.
//!
//! Single source of truth for live tag values inside the gateway. See
//! `docs/architecture.md` §4.2.
//!
//! ## Subscription semantics
//!
//! Updates are delivered to subscribers via [`tokio::sync::broadcast`].
//! [`TagStore::subscribe`] returns future updates only. Use
//! [`TagStore::subscribe_with_snapshot`] to prime a display or recover from
//! broadcast lag without racing a separate cache read. A fresh snapshot
//! restores the latest state, not the missed history.

#![deny(missing_docs)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use openwebhmi_protocol::{Quality, TagPath, TagValue};
use tokio::sync::broadcast;

/// A snapshot of a tag's last-known state.
#[derive(Debug, Clone, PartialEq)]
pub struct TagSnapshot {
    /// Full tag path.
    pub path: TagPath,
    /// Current value.
    pub value: TagValue,
    /// Current quality.
    pub quality: Quality,
    /// Gateway publication time in Unix epoch milliseconds.
    pub ts: u64,
    /// Driver-supplied observation time for the retained value, if available.
    /// Some drivers use the host clock, so this need not be a PLC timestamp.
    pub driver_ts_ms: Option<u64>,
}

/// Per-slot broadcast capacity. Lagging subscribers drop messages.
const BROADCAST_CAPACITY: usize = 1024;

struct TagSlot {
    quality_changes: u64,
    last: Option<TagSnapshot>,
    tx: broadcast::Sender<TagSnapshot>,
}

#[derive(Default)]
struct StoreState {
    slots: RwLock<HashMap<TagPath, TagSlot>>,
    updates: AtomicU64,
}

/// In-memory store of tag snapshots with publish/subscribe.
///
/// Cheap to clone — the inner state is shared via `Arc`.
#[derive(Clone)]
pub struct TagStore {
    inner: Arc<StoreState>,
}

impl TagStore {
    /// Create an empty store.
    pub fn new() -> Self {
        Self {
            inner: Arc::default(),
        }
    }

    /// Number of snapshots recorded since this store was created, including invalidations.
    pub fn updates_total(&self) -> u64 {
        self.inner.updates.load(Ordering::Relaxed)
    }

    /// Check for a poisoned publisher lock without acquiring it.
    pub fn is_healthy(&self) -> bool {
        !self.inner.slots.is_poisoned()
    }

    /// Publish a new value for `path`. Existing subscribers receive a snapshot.
    ///
    /// If no slot exists yet for `path`, one is created. Sends to a slot with
    /// no subscribers are silently dropped — that's the broadcast contract.
    pub fn publish(&self, path: impl Into<TagPath>, value: TagValue, quality: Quality) {
        self.record(path.into(), value, quality, None, false);
    }

    /// Publish an acquisition. Invalid samples may carry diagnostic strings,
    /// so retain the prior typed observation until a good sample arrives.
    pub fn publish_driver(
        &self,
        path: impl Into<TagPath>,
        value: TagValue,
        quality: Quality,
        driver_ts_ms: u64,
    ) {
        self.record(
            path.into(),
            value,
            quality,
            Some(driver_ts_ms),
            quality != Quality::Good,
        );
    }

    /// Invalidate an observation once per quality change. The diagnostic
    /// is used only when no prior sample exists.
    pub fn invalidate(&self, path: impl Into<TagPath>, quality: Quality, diagnostic: &str) {
        if quality != Quality::Good {
            self.record(
                path.into(),
                TagValue::String(diagnostic.into()),
                quality,
                None,
                true,
            );
        }
    }

    fn record(
        &self,
        path: TagPath,
        value: TagValue,
        quality: Quality,
        driver_ts_ms: Option<u64>,
        retain: bool,
    ) {
        let mut snap = TagSnapshot {
            path: path.clone(),
            value,
            quality,
            ts: now_ms(),
            driver_ts_ms,
        };
        // invariant: a poisoned lock means a publisher panicked while updating the store.
        let mut guard = self.inner.slots.write().expect("tag store rwlock poisoned");
        let slot = guard.entry(path).or_insert_with(make_empty_slot);
        if retain && let Some(previous) = &slot.last {
            if previous.quality == quality
                || (quality == Quality::Stale && previous.quality != Quality::Good)
            {
                return;
            }
            snap.value = previous.value.clone();
            snap.driver_ts_ms = previous.driver_ts_ms;
        }
        if slot
            .last
            .as_ref()
            .is_some_and(|previous| previous.quality != snap.quality)
        {
            slot.quality_changes = slot.quality_changes.saturating_add(1);
        }
        slot.last = Some(snap.clone());
        self.inner.updates.fetch_add(1, Ordering::Relaxed);
        let _ = slot.tx.send(snap);
    }

    /// Subscribe to *future* updates for `path`.
    ///
    /// Does not replay the last-known value. For an initial value and ordered
    /// updates, use [`Self::subscribe_with_snapshot`].
    pub fn subscribe(&self, path: impl Into<TagPath>) -> broadcast::Receiver<TagSnapshot> {
        let path = path.into();
        let mut guard = self.inner.slots.write().expect("tag store rwlock poisoned");
        let slot = guard.entry(path).or_insert_with(make_empty_slot);
        slot.tx.subscribe()
    }

    /// Capture the last value (if published) and subscribe to later publications.
    ///
    /// Both operations share the publisher's lock. The publication represented
    /// by the snapshot cannot also appear as the receiver's first update.
    pub fn subscribe_with_snapshot(
        &self,
        path: impl Into<TagPath>,
    ) -> (Option<TagSnapshot>, broadcast::Receiver<TagSnapshot>) {
        // invariant: a poisoned lock means a publisher panicked while updating the store.
        let mut guard = self.inner.slots.write().expect("tag store rwlock poisoned");
        let slot = guard.entry(path.into()).or_insert_with(make_empty_slot);
        (slot.last.clone(), slot.tx.subscribe())
    }

    /// Read only quality and its transition count, without creating a subscription.
    pub fn quality_history(&self, path: impl Into<TagPath>) -> Option<(Quality, u64)> {
        let path = path.into();
        let slots = self.inner.slots.read().ok()?;
        let slot = slots.get(&path)?;
        Some((slot.last.as_ref()?.quality, slot.quality_changes))
    }

    /// Read the current snapshot for `path`, if any has been published.
    pub fn get(&self, path: impl Into<TagPath>) -> Option<TagSnapshot> {
        let path = path.into();
        let guard = self.inner.slots.read().expect("tag store rwlock poisoned");
        guard.get(&path).and_then(|s| s.last.clone())
    }

    /// Number of paths with at least one published value or one subscriber.
    pub fn len(&self) -> usize {
        self.inner
            .slots
            .read()
            .expect("tag store rwlock poisoned")
            .len()
    }

    /// Whether the store has no slots.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Default for TagStore {
    fn default() -> Self {
        Self::new()
    }
}

fn make_empty_slot() -> TagSlot {
    let (tx, _) = broadcast::channel(BROADCAST_CAPACITY);
    TagSlot {
        last: None,
        tx,
        quality_changes: 0,
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::{Duration, timeout};

    #[test]
    fn updates_total_counts_recorded_snapshots_across_clones() {
        let store = TagStore::new();
        let publisher = store.clone();
        let _subscription = store.subscribe_with_snapshot("speed");
        assert_eq!(store.updates_total(), 0);
        publisher.publish("speed", TagValue::Int(10), Quality::Good);
        publisher.publish_driver("speed", TagValue::Int(10), Quality::Good, 42);
        assert_eq!(store.updates_total(), 2);
        store.invalidate("speed", Quality::Stale, "timeout");
        store.invalidate("speed", Quality::Stale, "timeout");
        publisher.invalidate("speed", Quality::Bad, "lost");
        publisher.invalidate("speed", Quality::Stale, "timeout");
        assert_eq!(store.updates_total(), 4);
        assert_eq!(store.quality_history("speed"), Some((Quality::Bad, 2)));
        assert_eq!(store.quality_history("missing"), None);
        assert_eq!(store.len(), 1);
        assert_eq!(TagStore::new().updates_total(), 0);
    }

    #[test]
    fn health_detects_poison_without_reading_tags() {
        let store = TagStore::new();
        assert!(store.is_healthy());
        assert!(
            std::panic::catch_unwind(|| {
                let _guard = store.inner.slots.write().unwrap();
                panic!("publisher failure");
            })
            .is_err()
        );
        assert!(!store.is_healthy());
        assert_eq!(store.updates_total(), 0);
    }

    #[test]
    fn new_store_is_empty() {
        let store = TagStore::new();
        assert!(store.is_empty());
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn publish_then_get_returns_snapshot() {
        let store = TagStore::new();
        store.publish("a/b", TagValue::Real(1.0), Quality::Good);

        let snap = store.get("a/b").expect("snapshot should exist");
        assert_eq!(snap.path.as_str(), "a/b");
        assert_eq!(snap.value, TagValue::Real(1.0));
        assert_eq!(snap.quality, Quality::Good);
        assert!(snap.ts > 0, "ts should be populated");
    }

    #[test]
    fn get_unknown_path_returns_none() {
        let store = TagStore::new();
        assert!(store.get("nope").is_none());
    }

    #[test]
    fn publish_overwrites_previous_value() {
        let store = TagStore::new();
        store.publish("a/b", TagValue::Int(1), Quality::Good);
        store.publish("a/b", TagValue::Int(2), Quality::Good);
        assert_eq!(store.get("a/b").unwrap().value, TagValue::Int(2));
    }

    #[tokio::test]
    async fn subscribe_then_publish_delivers_update() {
        let store = TagStore::new();
        let mut rx = store.subscribe("a/b");

        store.publish("a/b", TagValue::Int(7), Quality::Good);

        let snap = timeout(Duration::from_millis(100), rx.recv())
            .await
            .expect("recv should not time out")
            .expect("recv should not error");
        assert_eq!(snap.value, TagValue::Int(7));
    }

    #[tokio::test]
    async fn subscribe_after_publish_does_not_replay() {
        let store = TagStore::new();
        store.publish("a/b", TagValue::Bool(true), Quality::Good);

        let mut rx = store.subscribe("a/b");

        // Subscriptions are forward-only. The current value comes from get().
        assert!(
            rx.try_recv().is_err(),
            "no replay on subscribe — see module docs"
        );
        assert_eq!(store.get("a/b").unwrap().value, TagValue::Bool(true));
    }

    #[tokio::test]
    async fn multiple_subscribers_each_receive_updates() {
        let store = TagStore::new();
        let mut rx1 = store.subscribe("a/b");
        let mut rx2 = store.subscribe("a/b");

        store.publish("a/b", TagValue::Real(2.5), Quality::Good);

        let s1 = timeout(Duration::from_millis(100), rx1.recv())
            .await
            .unwrap()
            .unwrap();
        let s2 = timeout(Duration::from_millis(100), rx2.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(s1.value, TagValue::Real(2.5));
        assert_eq!(s2.value, TagValue::Real(2.5));
    }

    #[test]
    fn invalid_driver_update_preserves_observation_until_recovery() {
        let store = TagStore::new();
        store.publish_driver("speed", TagValue::Real(1.5), Quality::Good, 321);
        let mut reader = store.subscribe("speed");
        store.publish_driver("speed", TagValue::String("fault".into()), Quality::Bad, 322);
        store.invalidate("speed", Quality::Stale, "refresh overdue");
        store.invalidate("speed", Quality::Bad, "disconnected");
        let lost = reader.try_recv().unwrap();
        assert_eq!(lost.quality, Quality::Bad);
        assert_eq!(lost.value, TagValue::Real(1.5));
        assert_eq!(lost.driver_ts_ms, Some(321));
        assert!(reader.is_empty());
        store.publish_driver("speed", TagValue::Real(1.5), Quality::Good, 333);
        let recovered = reader.try_recv().unwrap();
        assert_eq!(recovered.quality, Quality::Good);
        assert_eq!(recovered.driver_ts_ms, Some(333));
        store.publish("speed", TagValue::Int(1), Quality::Good);
        assert_eq!(reader.try_recv().unwrap().driver_ts_ms, None);
    }

    #[test]
    fn snapshot_subscription_separates_current_and_future_updates() {
        let store = TagStore::new();
        let (initial, mut first) = store.subscribe_with_snapshot("level");
        assert!(initial.is_none());
        store.publish("level", TagValue::Int(1), Quality::Good);
        let (current, mut second) = store.subscribe_with_snapshot("level");
        assert_eq!(current, Some(first.try_recv().unwrap()));
        assert!(first.is_empty());
        assert!(second.is_empty());
        store.publish("level", TagValue::Int(2), Quality::Bad);
        let update = second.try_recv().unwrap();
        assert_eq!(update.value, TagValue::Int(2));
        assert_eq!(update.quality, Quality::Bad);
        assert_eq!(first.try_recv().unwrap(), update);
    }

    #[tokio::test]
    async fn paths_are_isolated() {
        let store = TagStore::new();
        let mut rx_a = store.subscribe("a");

        store.publish("b", TagValue::Int(1), Quality::Good);

        // Publishing to "b" must not wake up "a"'s subscriber.
        assert!(rx_a.try_recv().is_err());
    }

    #[tokio::test]
    async fn store_is_clone_and_shares_state() {
        let s1 = TagStore::new();
        let s2 = s1.clone();

        let mut rx = s2.subscribe("shared");
        s1.publish("shared", TagValue::String("hi".into()), Quality::Good);

        let snap = timeout(Duration::from_millis(100), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(snap.value, TagValue::String("hi".into()));
        assert_eq!(
            s2.get("shared").unwrap().value,
            TagValue::String("hi".into())
        );
    }
}
