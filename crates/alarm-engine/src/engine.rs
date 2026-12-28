//! Alarm state machine and tag subscription runtime.

use std::collections::{HashMap, HashSet};
use std::mem::discriminant;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use openwebhmi_protocol::{Quality, TagPath, TagValue};
use openwebhmi_tag_engine::{TagSnapshot, TagStore};
use tokio::sync::broadcast;
use tokio::task::AbortHandle;
use tracing::warn;
use uuid::Uuid;

use crate::conditions::evaluate;
use crate::journal::AlarmJournal;
use crate::types::{AlarmCondition, AlarmDefinition, AlarmEvent, AlarmState};

/// Failure to acknowledge an exact occurrence.
#[derive(Debug, thiserror::Error)]
pub enum AckError {
    /// Unknown, already acknowledged or incompatible occurrence.
    #[error("alarm occurrence is no longer available for acknowledgment")]
    Stale,
    /// Durable state could not be read or committed.
    #[error("alarm journal unavailable")]
    Journal,
}

/// Alarm engine handle.
pub struct AlarmEngineHandle {
    tag_store: TagStore,
    journal: AlarmJournal,
    project_id: String,
    feed: Arc<Feed>,
    handles: HashMap<TagPath, PathTask>,
    definitions: HashMap<String, AlarmDefinition>,
}

struct Feed {
    open: Mutex<HashMap<String, AlarmEvent>>,
    events: broadcast::Sender<AlarmEvent>,
}

impl Feed {
    fn publish(&self, event: AlarmEvent, notify: bool) {
        let Ok(mut open) = self.open.lock() else {
            warn!("alarm feed lock poisoned");
            return;
        };
        if event.state == AlarmState::Cleared {
            open.remove(&event.occurrence_id);
        } else {
            open.insert(event.occurrence_id.clone(), event.clone());
        }
        if notify {
            let _ = self.events.send(event);
        }
    }
}

impl AlarmEngineHandle {
    /// Gateway project owning the subscription and journal namespace.
    pub fn project_id(&self) -> &str {
        &self.project_id
    }

    /// Subscribe to future alarm events.
    pub fn subscribe_events(&self) -> broadcast::Receiver<AlarmEvent> {
        self.feed.events.subscribe()
    }

    /// Replay all outstanding occurrences and subscribe at the same boundary.
    pub fn subscribe_with_snapshot(
        &self,
    ) -> anyhow::Result<(Vec<AlarmEvent>, broadcast::Receiver<AlarmEvent>)> {
        let open = self
            .feed
            .open
            .lock()
            .map_err(|_| anyhow::anyhow!("alarm feed unavailable"))?;
        let mut initial = open.values().cloned().collect::<Vec<_>>();
        initial.sort_by_key(|event| event.activated_at_ms);
        Ok((initial, self.feed.events.subscribe()))
    }

    /// Replace configured alarms.
    pub fn update_definitions(&mut self, definitions: Vec<AlarmDefinition>) {
        let next = definitions_by_id(definitions);
        let existing_by_path = definitions_for_path(&self.definitions);
        let next_by_path = definitions_for_path(&next);
        let paths = existing_by_path
            .keys()
            .chain(next_by_path.keys())
            .cloned()
            .collect::<HashSet<_>>();
        self.definitions = next;
        for path in paths {
            if existing_by_path.get(&path) == next_by_path.get(&path) {
                continue;
            }
            if let Some(handle) = self.handles.remove(&path) {
                handle.task.abort();
                if let Ok(mut open) = self.feed.open.lock() {
                    open.retain(|_, event| event.tag_path != path);
                }
            }
            if let Some(definitions) = next_by_path.get(&path) {
                let task = self.spawn_path(&path, definitions.clone());
                self.handles.insert(path, task);
            }
        }
    }

    /// In-process compatibility helper for one unambiguous active alarm.
    /// Remote callers must supply an occurrence to [Self::ack_occurrence].
    pub fn ack(&self, alarm_id: &str, who: &str, note: Option<String>) {
        let Ok(open) = self.feed.open.lock() else {
            return;
        };
        let mut matching = open.values().filter(|event| event.alarm_id == alarm_id);
        let Some(first) = matching.next() else { return };
        if matching.next().is_some() {
            return;
        }
        let id = first.occurrence_id.clone();
        drop(open);
        let _ = self.ack_occurrence(alarm_id, &id, who, note);
    }

    /// Commit an acknowledgment synchronously on a blocking thread.
    pub fn ack_occurrence(
        &self,
        alarm_id: &str,
        occurrence_id: &str,
        who: &str,
        note: Option<String>,
    ) -> Result<(), AckError> {
        let definition = self.definitions.get(alarm_id).ok_or(AckError::Stale)?;
        let path = self
            .handles
            .get(&definition.tag_path)
            .ok_or(AckError::Stale)?;
        let mut runtime = path.runtime.lock().map_err(|_| AckError::Journal)?;
        if !runtime.drain().map_err(journal_error)? {
            return Err(AckError::Stale);
        }
        runtime.ack(definition, occurrence_id, who, note)
    }

    /// Stop all subscription tasks.
    pub fn abort(&mut self) {
        for (_, handle) in self.handles.drain() {
            handle.task.abort();
        }
    }

    fn spawn_path(&self, path: &TagPath, definitions: Vec<AlarmDefinition>) -> PathTask {
        let (initial, samples) = self.tag_store.subscribe_with_snapshot(path);
        let mut wake = samples.resubscribe();
        let runtime = Arc::new(Mutex::new(AlarmRuntime {
            initial,
            samples,
            definitions,
            loaded: false,
            active: HashMap::new(),
            pending: HashMap::new(),
            project_id: self.project_id.clone(),
            journal: self.journal.clone(),
            feed: self.feed.clone(),
        }));
        let worker = runtime.clone();
        let task = tokio::spawn(async move {
            loop {
                let current = worker.clone();
                // Only blocking workers and synchronous ack callers take this path lock.
                let result = tokio::task::spawn_blocking(move || {
                    let mut runtime = current
                        .lock()
                        .map_err(|_| anyhow::anyhow!("alarm runtime poisoned"))?;
                    runtime.drain()
                })
                .await;
                let retry = match result {
                    Ok(Ok(_)) => false,
                    Ok(Err(error)) => {
                        warn!(%error, "alarm journal failed, retaining sample for retry");
                        true
                    }
                    Err(error) => {
                        warn!(%error, "alarm worker failed");
                        false
                    }
                };
                if retry {
                    // A change-only signal may never wake us again. Retry only
                    // the retained sample, never an operator acknowledgment.
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    if wake.is_closed() {
                        break;
                    }
                } else if matches!(wake.recv().await, Err(broadcast::error::RecvError::Closed)) {
                    break;
                }
                // One wake covers the backlog. The shared receiver owns all samples.
                wake = wake.resubscribe();
            }
        });
        PathTask {
            task: task.abort_handle(),
            runtime,
        }
    }
}

fn journal_error(error: anyhow::Error) -> AckError {
    warn!(%error, "alarm journal failed");
    AckError::Journal
}

/// Spawn an alarm engine in the default local namespace.
pub fn spawn_alarm_engine(
    tag_store: TagStore,
    journal: AlarmJournal,
    definitions: Vec<AlarmDefinition>,
) -> AlarmEngineHandle {
    spawn_project_alarm_engine(String::new(), tag_store, journal, definitions)
}

/// Restore and follow the given project's configured alarm occurrences.
pub fn spawn_project_alarm_engine(
    project_id: String,
    tag_store: TagStore,
    journal: AlarmJournal,
    definitions: Vec<AlarmDefinition>,
) -> AlarmEngineHandle {
    let mut engine = AlarmEngineHandle {
        project_id,
        tag_store,
        journal,
        feed: Arc::new(Feed {
            open: Mutex::new(HashMap::new()),
            events: broadcast::channel(1024).0,
        }),
        handles: HashMap::new(),
        definitions: HashMap::new(),
    };
    engine.update_definitions(definitions);
    engine
}

struct PathTask {
    task: AbortHandle,
    runtime: Arc<Mutex<AlarmRuntime>>,
}

struct AlarmRuntime {
    initial: Option<TagSnapshot>,
    samples: broadcast::Receiver<TagSnapshot>,
    loaded: bool,
    definitions: Vec<AlarmDefinition>,
    active: HashMap<String, AlarmEvent>,
    pending: HashMap<String, AlarmEvent>,
    journal: AlarmJournal,
    project_id: String,
    feed: Arc<Feed>,
}

// Invalid feedback cannot establish either edge of a process alarm.
fn observation(definition: &AlarmDefinition, snapshot: &TagSnapshot) -> Result<bool, Quality> {
    if snapshot.quality != Quality::Good {
        return Err(snapshot.quality);
    }
    if matches!(snapshot.value, TagValue::Real(value) if !value.is_finite()) {
        return Err(Quality::Bad);
    }
    if let AlarmCondition::Equals { value } = &definition.condition
        && discriminant(value) != discriminant(&snapshot.value)
    {
        return Err(Quality::Bad);
    }
    evaluate(&definition.condition, &snapshot.value).map_err(|_| Quality::Bad)
}

impl AlarmRuntime {
    fn restore(&mut self) -> anyhow::Result<()> {
        let mut restored = Vec::new();
        for definition in self
            .definitions
            .iter()
            .filter(|definition| definition.enabled)
        {
            restored.extend(self.journal.open_events(definition, &self.project_id)?);
        }
        for mut event in restored {
            if event.cleared_at_ms.is_some() {
                self.pending
                    .insert(event.occurrence_id.clone(), event.clone());
            } else {
                // The last run's value has no current acquisition evidence.
                if event.quality == Quality::Good {
                    event.quality = Quality::Stale;
                }
                self.active.insert(event.alarm_id.clone(), event.clone());
            }
            self.feed.publish(event, true);
        }
        self.loaded = true;
        Ok(())
    }

    fn drain(&mut self) -> anyhow::Result<bool> {
        if !self.loaded {
            self.restore()?;
        }
        let mut uninterrupted = true;
        let mut remaining = self.samples.len();
        while self.initial.is_some() || remaining > 0 {
            if self.initial.is_none() {
                match self.samples.try_recv() {
                    Ok(snapshot) => {
                        remaining -= 1;
                        self.initial = Some(snapshot);
                    }
                    Err(broadcast::error::TryRecvError::Lagged(skipped)) => {
                        warn!(skipped, "alarm engine lagged");
                        remaining = remaining.saturating_sub(skipped as usize);
                        uninterrupted = false;
                        continue;
                    }
                    Err(_) => return Ok(false),
                }
            }
            if let Some(sample) = &self.initial {
                for definition in self
                    .definitions
                    .iter()
                    .filter(|definition| definition.enabled)
                {
                    let prior = self.active.get(&definition.id);
                    let Some(event) = evaluate_snapshot(definition, sample, prior) else {
                        continue;
                    };
                    let from_state = prior.map_or(AlarmState::Clear, |previous| previous.state);
                    let transition = (event.state != from_state).then_some(from_state);
                    let notify = transition.is_some()
                        || prior.is_some_and(|previous| {
                            previous.quality != event.quality
                                || previous.cleared_at_ms != event.cleared_at_ms
                        });
                    if notify {
                        self.journal.commit_event(
                            &event,
                            transition,
                            definition,
                            &self.project_id,
                        )?;
                    }
                    if event.cleared_at_ms.is_some() {
                        self.active.remove(&definition.id);
                        if event.state == AlarmState::Active {
                            self.pending
                                .insert(event.occurrence_id.clone(), event.clone());
                        }
                    } else {
                        self.active.insert(definition.id.clone(), event.clone());
                    }
                    self.feed.publish(event, notify);
                }
                self.initial = None;
            }
        }
        Ok(uninterrupted)
    }

    fn ack(
        &mut self,
        definition: &AlarmDefinition,
        id: &str,
        who: &str,
        note: Option<String>,
    ) -> Result<(), AckError> {
        let mut event = self
            .pending
            .get(id)
            .or_else(|| self.active.get(&definition.id))
            .filter(|event| {
                event.occurrence_id == id
                    && event.alarm_id == definition.id
                    && event.state == AlarmState::Active
            })
            .cloned()
            .ok_or(AckError::Stale)?;
        event.state = if event.cleared_at_ms.is_some() {
            AlarmState::Cleared
        } else {
            AlarmState::Acked
        };
        event.transitioned_at_ms = now_ms();
        event.acknowledged_at_ms = Some(event.transitioned_at_ms);
        event.who = Some(who.to_string());
        event.note = note;
        self.journal
            .commit_event(
                &event,
                Some(AlarmState::Active),
                definition,
                &self.project_id,
            )
            .map_err(journal_error)?;
        if event.state == AlarmState::Cleared {
            self.pending.remove(id);
        } else {
            self.active.insert(definition.id.clone(), event.clone());
        }
        self.feed.publish(event, true);
        Ok(())
    }
}

fn evaluate_snapshot(
    definition: &AlarmDefinition,
    sample: &TagSnapshot,
    prior: Option<&AlarmEvent>,
) -> Option<AlarmEvent> {
    let condition = observation(definition, sample);
    let Some(previous) = prior else {
        return (condition == Ok(true)).then(|| AlarmEvent {
            occurrence_id: Uuid::new_v4().to_string(),
            alarm_id: definition.id.clone(),
            label: definition.label.clone(),
            priority: definition.priority,
            state: AlarmState::Active,
            tag_path: definition.tag_path.clone(),
            value: sample.value.clone(),
            quality: sample.quality,
            activated_at_ms: Some(sample.ts),
            transitioned_at_ms: sample.ts,
            cleared_at_ms: None,
            acknowledged_at_ms: None,
            who: None,
            note: None,
            message: render_message(&definition.message, &sample.value),
        });
    };
    let mut event = previous.clone();
    match condition {
        Ok(triggered) => {
            if triggered && previous.quality == sample.quality && previous.value == sample.value {
                return None;
            }
            event.value = sample.value.clone();
            event.quality = sample.quality;
            event.message = render_message(&definition.message, &sample.value);
            if !triggered {
                event.cleared_at_ms = Some(sample.ts);
                if !definition.require_ack || previous.state == AlarmState::Acked {
                    event.state = AlarmState::Cleared;
                    event.transitioned_at_ms = sample.ts;
                }
            }
        }
        Err(quality) => {
            if quality == previous.quality {
                return None;
            }
            event.quality = quality;
        }
    }
    Some(event)
}

fn render_message(template: &str, value: &TagValue) -> String {
    template.replace("{value}", &format_tag_value(value))
}

fn format_tag_value(value: &TagValue) -> String {
    match value {
        TagValue::Bool(value) => value.to_string(),
        TagValue::Int(value) => value.to_string(),
        TagValue::Real(value) => value.to_string(),
        TagValue::String(value) => value.clone(),
    }
}

fn definitions_by_id(definitions: Vec<AlarmDefinition>) -> HashMap<String, AlarmDefinition> {
    definitions
        .into_iter()
        .map(|definition| (definition.id.clone(), definition))
        .collect()
}

fn definitions_for_path(
    definitions: &HashMap<String, AlarmDefinition>,
) -> HashMap<TagPath, Vec<AlarmDefinition>> {
    let mut by_path = HashMap::<TagPath, Vec<AlarmDefinition>>::new();
    for definition in definitions.values() {
        by_path
            .entry(definition.tag_path.clone())
            .or_default()
            .push(definition.clone());
    }
    for alarms in by_path.values_mut() {
        alarms.sort_by(|left, right| left.id.cmp(&right.id));
    }
    by_path
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}
