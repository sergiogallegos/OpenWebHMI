//! Alarm state machine and tag subscription runtime.

use std::collections::{HashMap, HashSet};
use std::mem::discriminant;
use std::sync::{Arc, Mutex};

use openwebhmi_protocol::{Quality, TagPath, TagValue};
use openwebhmi_tag_engine::{TagSnapshot, TagStore};
use tokio::sync::broadcast;
use tokio::task::AbortHandle;
use tracing::warn;

use crate::conditions::evaluate;
use crate::journal::AlarmJournal;
use crate::types::{
    ActiveAlarm, AlarmCondition, AlarmDefinition, AlarmEvent, AlarmState, AlarmTransition,
};

/// Alarm engine handle.
pub struct AlarmEngineHandle {
    tag_store: TagStore,
    journal: AlarmJournal,
    events: broadcast::Sender<AlarmEvent>,
    handles: HashMap<TagPath, PathTask>,
    definitions: HashMap<String, AlarmDefinition>,
}

impl AlarmEngineHandle {
    /// Subscribe to alarm events.
    pub fn subscribe_events(&self) -> broadcast::Receiver<AlarmEvent> {
        self.events.subscribe()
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
            }
            if let Some(definitions) = next_by_path.get(&path) {
                self.handles.insert(
                    path.clone(),
                    spawn_path(
                        path,
                        self.tag_store.clone(),
                        self.journal.clone(),
                        self.events.clone(),
                        definitions.clone(),
                    ),
                );
            }
        }
    }

    /// Acknowledge an active alarm, clearing a normalized latch immediately.
    /// Inactive and already acknowledged alarms are no-ops. Call from a
    /// blocking context because acknowledgment writes the journal synchronously.
    pub fn ack(&self, alarm_id: &str, who: &str, note: Option<String>) {
        let Some(definition) = self.definitions.get(alarm_id) else {
            return;
        };
        let Some(path) = self.handles.get(&definition.tag_path) else {
            return;
        };
        let mut runtime = match path.shared.runtime.lock() {
            Ok(runtime) => runtime,
            Err(error) => {
                warn!(%alarm_id, %error, "alarm runtime poisoned");
                return;
            }
        };
        if !runtime.is_active(alarm_id) {
            return;
        }
        let uninterrupted = runtime.drain(&path.shared.definitions, Some(alarm_id));
        if uninterrupted && runtime.is_active(alarm_id) {
            runtime.ack(definition, who, note);
        }
        drop(runtime);
        path.shared.flush();
    }

    /// Stop all subscription tasks.
    pub fn abort(&mut self) {
        for (_, handle) in self.handles.drain() {
            handle.task.abort();
        }
    }
}

/// Spawn an alarm engine.
pub fn spawn_alarm_engine(
    tag_store: TagStore,
    journal: AlarmJournal,
    definitions: Vec<AlarmDefinition>,
) -> AlarmEngineHandle {
    let definitions = definitions_by_id(definitions);
    let (events, _) = broadcast::channel(1024);
    let handles = definitions_for_path(&definitions)
        .into_iter()
        .map(|(path, alarms)| {
            let handle = spawn_path(
                path.clone(),
                tag_store.clone(),
                journal.clone(),
                events.clone(),
                alarms,
            );
            (path, handle)
        })
        .collect();
    AlarmEngineHandle {
        tag_store,
        journal,
        events,
        handles,
        definitions,
    }
}

struct PathTask {
    task: AbortHandle,
    shared: Arc<AlarmPath>,
}

struct AlarmPath {
    definitions: Vec<AlarmDefinition>,
    runtime: Mutex<AlarmRuntime>,
    output: Mutex<()>,
    journal: AlarmJournal,
    events: broadcast::Sender<AlarmEvent>,
}

impl AlarmPath {
    // Serialize journal and broadcast in state-change order without holding the
    // runtime lock during SQLite I/O. Only blocking callers acquire output.
    fn flush(&self) {
        let Ok(_writer) = self.output.lock() else {
            warn!("alarm output lock poisoned");
            return;
        };
        loop {
            let Ok(mut runtime) = self.runtime.lock() else {
                warn!("alarm runtime poisoned");
                return;
            };
            let pending = std::mem::take(&mut runtime.pending);
            drop(runtime);
            if pending.is_empty() {
                return;
            }
            for (event, from_state) in pending {
                if let Some(from_state) = from_state {
                    let transition = AlarmTransition {
                        alarm_id: event.alarm_id.clone(),
                        ts_ms: event.transitioned_at_ms,
                        from_state,
                        to_state: event.state,
                        who: event.who.clone(),
                        note: event.note.clone(),
                    };
                    if let Err(error) = self.journal.write_transition(&transition) {
                        warn!(alarm_id = %event.alarm_id, %error, "failed to write alarm transition");
                    }
                }
                let _ = self.events.send(event);
            }
        }
    }
}

fn spawn_path(
    path: TagPath,
    tag_store: TagStore,
    journal: AlarmJournal,
    events: broadcast::Sender<AlarmEvent>,
    definitions: Vec<AlarmDefinition>,
) -> PathTask {
    let (initial, samples) = tag_store.subscribe_with_snapshot(&path);
    let shared = Arc::new(AlarmPath {
        definitions,
        runtime: Mutex::new(AlarmRuntime {
            initial,
            samples,
            active: HashMap::new(),
            pending: Vec::new(),
        }),
        output: Mutex::new(()),
        journal,
        events,
    });
    let worker = shared.clone();
    let task = tokio::spawn(async move {
        loop {
            let (mut wake, pending) = {
                let Ok(mut runtime) = worker.runtime.lock() else {
                    warn!(%path, "alarm runtime poisoned");
                    return;
                };
                // Subscribe before draining so a publication cannot fall between
                // the empty check and the wait. Only the shared receiver consumes data.
                let wake = runtime.samples.resubscribe();
                runtime.drain(&worker.definitions, None);
                (wake, !runtime.pending.is_empty())
            };
            if pending {
                let output = worker.clone();
                if let Err(error) = tokio::task::spawn_blocking(move || output.flush()).await {
                    warn!(%path, %error, "alarm journal write task failed");
                }
            }
            if matches!(wake.recv().await, Err(broadcast::error::RecvError::Closed)) {
                break;
            }
        }
    });
    PathTask {
        task: task.abort_handle(),
        shared,
    }
}

struct AlarmRuntime {
    initial: Option<TagSnapshot>,
    samples: broadcast::Receiver<TagSnapshot>,
    active: HashMap<String, ActiveAlarm>,
    pending: Vec<(AlarmEvent, Option<AlarmState>)>,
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
    fn is_active(&self, id: &str) -> bool {
        self.active
            .get(id)
            .is_some_and(|alarm| alarm.state == AlarmState::Active)
    }

    // Limit the batch to publications already queued when the operation began.
    // A lost edge or a clear invalidates an acknowledgment of the old episode.
    fn drain(&mut self, definitions: &[AlarmDefinition], target: Option<&str>) -> bool {
        let mut uninterrupted = true;
        let mut remaining = self.samples.len();
        if let Some(initial) = self.initial.take() {
            self.evaluate_snapshot(&initial, definitions);
        }
        while remaining > 0 {
            match self.samples.try_recv() {
                Ok(snapshot) => {
                    remaining -= 1;
                    self.evaluate_snapshot(&snapshot, definitions);
                    if let Some(id) = target
                        && !self.is_active(id)
                    {
                        uninterrupted = false;
                    }
                }
                Err(broadcast::error::TryRecvError::Lagged(skipped)) => {
                    warn!(skipped, "alarm engine lagged");
                    remaining = remaining.saturating_sub(skipped as usize);
                    uninterrupted = false;
                }
                Err(_) => return false,
            }
        }
        uninterrupted
    }

    fn ack(&mut self, definition: &AlarmDefinition, who: &str, note: Option<String>) {
        let Some(active) = self.active.get_mut(&definition.id) else {
            return;
        };
        let from_state = active.state;
        let normalized = active.quality == Quality::Good
            && matches!(evaluate(&definition.condition, &active.value), Ok(false));
        active.state = if normalized {
            AlarmState::Cleared
        } else {
            AlarmState::Acked
        };
        active.transitioned_at_ms = now_ms();
        let mut event = alarm_event(definition, active);
        event.who = Some(who.to_string());
        event.note = note;
        self.pending.push((event, Some(from_state)));
        if normalized {
            self.active.remove(&definition.id);
        }
    }

    fn evaluate_snapshot(&mut self, snapshot: &TagSnapshot, definitions: &[AlarmDefinition]) {
        for definition in definitions.iter().filter(|definition| definition.enabled) {
            let condition = observation(definition, snapshot);
            let Some(active) = self.active.get_mut(&definition.id) else {
                if condition == Ok(true) {
                    let active = ActiveAlarm {
                        alarm_id: definition.id.clone(),
                        state: AlarmState::Active,
                        activated_at_ms: Some(snapshot.ts),
                        transitioned_at_ms: snapshot.ts,
                        value: snapshot.value.clone(),
                        quality: snapshot.quality,
                    };
                    self.pending
                        .push((alarm_event(definition, &active), Some(AlarmState::Clear)));
                    self.active.insert(definition.id.clone(), active);
                }
                continue;
            };
            let previous = active.quality;
            match condition {
                Ok(triggered) => {
                    active.value = snapshot.value.clone();
                    active.quality = snapshot.quality;
                    if !triggered && (!definition.require_ack || active.state == AlarmState::Acked)
                    {
                        let from_state = active.state;
                        active.state = AlarmState::Cleared;
                        active.transitioned_at_ms = snapshot.ts;
                        self.pending
                            .push((alarm_event(definition, active), Some(from_state)));
                        self.active.remove(&definition.id);
                        continue;
                    }
                }
                Err(quality) => active.quality = quality,
            }
            if active.quality != previous {
                // Quality refreshes preserve the episode and create no journal transition.
                self.pending.push((alarm_event(definition, active), None));
            }
        }
    }
}

fn alarm_event(definition: &AlarmDefinition, active: &ActiveAlarm) -> AlarmEvent {
    AlarmEvent {
        alarm_id: definition.id.clone(),
        label: definition.label.clone(),
        priority: definition.priority,
        state: active.state,
        tag_path: definition.tag_path.clone(),
        value: active.value.clone(),
        quality: active.quality,
        activated_at_ms: active.activated_at_ms,
        transitioned_at_ms: active.transitioned_at_ms,
        who: None,
        note: None,
        message: render_message(&definition.message, &active.value),
    }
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
    by_path
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}
