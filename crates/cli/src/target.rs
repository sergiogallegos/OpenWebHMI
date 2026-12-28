//! Local simulation rehearsal only. Nothing here publishes to the gateway.
use crate::{GRAPHICS, Palettes, Project, Result, bounded, diff, digest, error, package};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    path::Path,
};
use uuid::Uuid;

const PROFILE: &str = "profile.json";
const STATE: &str = "state.json";
const MAX_STATE: usize = 5 * 1_048_576;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    schema_version: u32,
    id: String,
    name: String,
    kind: String,
    engine_version: String,
    component_version: String,
    components: BTreeSet<String>,
    #[serde(default)]
    extensions: serde_json::Map<String, Value>,
    capacity_bytes: usize,
    allow_changes: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    target_id: String,
    generation: u64,
    current: Option<String>,
    previous: Option<String>,
}

impl State {
    fn bytes(&self) -> Result<Vec<u8>> {
        let body = serde_json::to_string(self).map_err(|e| error("state", STATE, e))?;
        Ok(format!(
            "{{\"checksum\":\"{}\",\"state\":{body}}}",
            digest(body.as_bytes())
        )
        .into_bytes())
    }
}

fn init(dir: &Path, name: &str, capacity: &str) -> Result<Value> {
    let capacity_bytes = capacity
        .parse::<usize>()
        .map_err(|e| error("profile", PROFILE, e))?;
    if capacity_bytes == 0
        || name.trim().is_empty()
        || name.chars().count() > 48
        || name.chars().any(char::is_control)
    {
        return Err(error(
            "profile",
            PROFILE,
            "Expected a short target name and positive byte budget",
        ));
    }
    let catalog: serde_json::Map<String, Value> =
        serde_json::from_str(GRAPHICS).map_err(|e| error("catalog", "graphics.json", e))?;
    let profile = Profile {
        schema_version: 1,
        id: Uuid::new_v4().to_string(),
        name: name.into(),
        kind: "offline-simulation".into(),
        engine_version: env!("CARGO_PKG_VERSION").into(),
        component_version: package::component_version()?,
        components: catalog.into_iter().map(|(kind, _)| kind).collect(),
        extensions: [("PressureBadge".to_owned(), crate::extensions::identity()?)]
            .into_iter()
            .collect(),
        capacity_bytes,
        allow_changes: true,
    };
    let state = State {
        target_id: profile.id.clone(),
        generation: 0,
        current: None,
        previous: None,
    };
    let bytes = serde_json::to_vec_pretty(&profile).map_err(|e| error("profile", PROFILE, e))?;
    fs::create_dir(dir).map_err(|e| error("destination", &dir.display().to_string(), e))?;
    package::persist(&dir.join(PROFILE), &bytes, false)?;
    package::persist(&dir.join(STATE), &state.bytes()?, false)?;
    Ok(json!({"profile":profile,"generation":0,"simulation":true}))
}

fn regular(dir: &Path, name: &str) -> Result<File> {
    let path = dir.join(name);
    if !path.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
        return Err(error("read", name, "Expected a regular file"));
    }
    File::open(path).map_err(|e| error("read", name, e))
}

struct Rehearsal {
    state: State,
    current: Option<Project>,
    previous: Option<Project>,
}

impl Rehearsal {
    fn load(dir: &Path, profile: &Profile, palettes: &Palettes) -> Result<Self> {
        let text = bounded(&regular(dir, STATE)?, STATE, MAX_STATE)?;
        let mut document: Value =
            serde_json::from_str(&text).map_err(|e| error("state", STATE, e))?;
        let state: State = serde_json::from_value(document["state"].take())
            .map_err(|e| error("state", STATE, e))?;
        if state.target_id != profile.id
            || state.bytes()? != text.as_bytes()
            || state.current.is_some() != (state.generation > 0)
            || state.previous.is_some() != (state.generation > 1)
        {
            return Err(error(
                "state",
                STATE,
                "Unexpected target identity, generation or checksum",
            ));
        }
        let decode = |text: &str| package::decode(text, palettes);
        let current = state.current.as_deref().map(decode).transpose()?;
        let previous = state.previous.as_deref().map(decode).transpose()?;
        Ok(Self {
            state,
            current,
            previous,
        })
    }

    fn status(&self, profile: &Profile) -> Value {
        json!({
            "target":profile.name,"target_id":profile.id,"generation":self.state.generation,
            "revision":self.current.as_ref().map(|item|&item.revision),
            "previous_revision":self.previous.as_ref().map(|item|&item.revision),
            "simulation":true,"allow_changes":profile.allow_changes,"capacity_bytes":profile.capacity_bytes
        })
    }

    fn plan(&self, profile: &Profile, project: &Project, action: &str) -> Result<(Value, Vec<u8>)> {
        if !profile.allow_changes {
            return Err(error("denied", PROFILE, "Offline target changes disabled"));
        }
        if self
            .current
            .as_ref()
            .is_some_and(|item| item.revision == project.revision)
        {
            return Err(error("unchanged", STATE, "Revision already selected"));
        }
        let manifest = compatible(profile, project)?;
        let next = State {
            target_id: profile.id.clone(),
            generation: self
                .state
                .generation
                .checked_add(1)
                .ok_or_else(|| error("state", STATE, "Generation exhausted"))?,
            current: Some(package::encode(project)?),
            previous: self.state.current.clone(),
        };
        let bytes = next.bytes()?;
        if bytes.len() > MAX_STATE || bytes.len() > profile.capacity_bytes {
            return Err(error(
                "capacity",
                PROFILE,
                format!(
                    "Need {} bytes for both slots, budget is {}",
                    bytes.len(),
                    profile.capacity_bytes
                ),
            ));
        }
        let changes = self
            .current
            .as_ref()
            .map(|base| diff(base, project))
            .transpose()?;
        let mut report = json!({
            "action":action,"profile":profile,"simulation":true,
            "before":self.status(profile),"manifest":manifest,"diff":changes,
            "next_generation":next.generation,"required_bytes":bytes.len()
        });
        report["review_id"] = json!(digest(report.to_string().as_bytes()));
        Ok((report, bytes))
    }
}

fn compatible(profile: &Profile, project: &Project) -> Result<Value> {
    let manifest = package::manifest(project)?;
    if let Some(required) = manifest["requirements"]["extensions"].as_object() {
        for (kind, identity) in required {
            if profile.extensions.get(kind) != Some(identity) {
                return Err(error(
                    "incompatible",
                    PROFILE,
                    format!(
                        "Missing or incompatible {kind} package. Check the installed artifact identity"
                    ),
                ));
            }
        }
    }
    let missing = manifest["requirements"]["components"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|kind| !profile.components.contains(*kind))
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Err(error(
            "incompatible",
            PROFILE,
            format!("Missing components: {}", missing.join(", ")),
        ));
    }
    Ok(manifest)
}

fn execute(dir: &Path, operation: &str, rest: &[&str], palettes: &Palettes) -> Result<Value> {
    if !dir.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Err(error(
            "read",
            &dir.display().to_string(),
            "Expected local simulation target",
        ));
    }
    // Lock the stable profile, since replacing the state file changes its file identity.
    let lock = regular(dir, PROFILE)?;
    lock.try_lock().map_err(|e| error("busy", PROFILE, e))?;
    let profile: Profile = serde_json::from_str(&bounded(&lock, PROFILE, 65536)?)
        .map_err(|e| error("profile", PROFILE, e))?;
    if profile.kind != "offline-simulation"
        || profile.schema_version != 1
        || profile.engine_version != env!("CARGO_PKG_VERSION")
        || profile.component_version != package::component_version()?
    {
        return Err(error(
            "incompatible",
            PROFILE,
            "Target kind, schema, engine or component version mismatch",
        ));
    }
    let rehearsal = Rehearsal::load(dir, &profile, palettes)?;
    let (file, reviewed) = match (operation, rest) {
        ("status", []) => return Ok(rehearsal.status(&profile)),
        ("verify", ["--revision", expected]) => {
            let mut result = rehearsal.status(&profile);
            if result["revision"] != *expected {
                return Err(error(
                    "revision_mismatch",
                    STATE,
                    "Selected revision differs from expected revision",
                ));
            }
            if let Some(project) = &rehearsal.current {
                compatible(&profile, project)?;
            }
            result["verified"] = json!(true);
            return Ok(result);
        }
        ("preview", []) => {
            let project = rehearsal
                .current
                .as_ref()
                .ok_or_else(|| error("empty", STATE, "No selected package"))?;
            compatible(&profile, project)?;
            let mut snapshot = project.snapshot.clone();
            snapshot["target"] = rehearsal.status(&profile);
            return Ok(snapshot);
        }
        ("preflight", ["--rollback"]) => (None, None),
        ("preflight", [file]) => (Some(*file), None),
        ("install", [file, "--reviewed", id]) => (Some(*file), Some(*id)),
        ("rollback", ["--reviewed", id]) => (None, Some(*id)),
        _ => return Err(usage()),
    };
    let loaded;
    let (project, action) = if let Some(file) = file {
        loaded = package::load(file, palettes)?;
        (&loaded, "install")
    } else {
        (
            rehearsal
                .previous
                .as_ref()
                .ok_or_else(|| error("no_previous", STATE, "No retained package"))?,
            "rollback",
        )
    };
    let (report, bytes) = rehearsal.plan(&profile, project, action)?;
    let Some(id) = reviewed else {
        return Ok(report);
    };
    if report["review_id"] != id {
        return Err(error(
            "stale_review",
            STATE,
            "Repeat target preflight and review the current plan",
        ));
    }
    package::persist(&dir.join(STATE), &bytes, true)?;
    let verified = Rehearsal::load(dir, &profile, palettes)?;
    if verified.state.bytes()? != bytes {
        return Err(error(
            "verification",
            STATE,
            "State changed after replacement. Check target status",
        ));
    }
    Ok(verified.status(&profile))
}

fn usage() -> Value {
    error(
        "usage",
        "",
        "owhmi target init DIR --name NAME --capacity-bytes N | status DIR | verify DIR --revision EXPECTED | preflight DIR FILE.owhmi | install DIR FILE.owhmi --reviewed ID | preview DIR | preflight DIR --rollback | rollback DIR --reviewed ID",
    )
}

pub(super) fn run(args: &[&str], palettes: &Palettes) -> Result<Value> {
    match args {
        ["init", dir, "--name", name, "--capacity-bytes", capacity] => {
            init(Path::new(dir), name, capacity)
        }
        [operation, dir, rest @ ..] => execute(Path::new(dir), operation, rest, palettes),
        _ => Err(usage()),
    }
}
