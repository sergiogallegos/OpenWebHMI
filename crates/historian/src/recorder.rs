//! Live tag recorder.

use std::collections::HashMap;

use openwebhmi_protocol::{Quality, TagPath, TagValue};
use openwebhmi_tag_engine::{TagSnapshot, TagStore};
use tokio::task::AbortHandle;
use tracing::warn;

use crate::store::HistorianStore;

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
    historian: HistorianStore,
    handles: HashMap<TagPath, AbortHandle>,
    configs: HashMap<TagPath, HistoryTagConfig>,
}

impl RecorderHandle {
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
                    spawn_one(&self.tag_store, self.historian.clone(), config.clone()),
                );
            }
            self.configs.insert(path, config);
        }
        self.configs
            .retain(|path, _| self.handles.contains_key(path));
    }

    /// Stop all recorder tasks.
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
    let configs = configs_by_path(configs);
    let handles = configs
        .values()
        .cloned()
        .map(|config| {
            let path = config.path.clone();
            (path, spawn_one(&tag_store, historian.clone(), config))
        })
        .collect();
    RecorderHandle {
        tag_store,
        historian,
        handles,
        configs,
    }
}

fn spawn_one(
    tag_store: &TagStore,
    historian: HistorianStore,
    config: HistoryTagConfig,
) -> AbortHandle {
    let (initial, receiver) = tag_store.subscribe_with_snapshot(&config.path);
    tokio::spawn(run_one(initial, receiver, historian, config)).abort_handle()
}

async fn run_one(
    initial: Option<TagSnapshot>,
    mut rx: tokio::sync::broadcast::Receiver<TagSnapshot>,
    historian: HistorianStore,
    config: HistoryTagConfig,
) {
    let mut state = FilterState::default();
    if let Some(snapshot) = initial {
        maybe_write(&historian, &config, &mut state, snapshot).await;
    }
    loop {
        match rx.recv().await {
            Ok(snapshot) => maybe_write(&historian, &config, &mut state, snapshot).await,
            Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                warn!(path = %config.path, skipped, "historian recorder lagged");
            }
            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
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
    historian: &HistorianStore,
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
    let path = snapshot.path;
    let ts = snapshot.ts;
    let value = snapshot.value;
    let quality = snapshot.quality;
    let historian = historian.clone();
    let result =
        tokio::task::spawn_blocking(move || historian.write_sample(&path, ts, &value, quality))
            .await;
    let write = match result {
        Ok(write) => write,
        Err(err) => {
            warn!(path = %config.path, error = %err, "historian recorder write task failed");
            return;
        }
    };
    if let Err(err) = write {
        warn!(path = %config.path, error = %err, "failed to write history sample");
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

    #[tokio::test]
    async fn recovery_at_unchanged_value_survives_deadband_and_rate_limits() {
        let historian = HistorianStore::memory().unwrap();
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
                &historian,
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
