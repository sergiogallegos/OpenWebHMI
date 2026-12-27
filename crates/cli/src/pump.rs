//! Source contract for the isolated two-tank transfer simulation.
use crate::{Blueprint, Project, Result, error, machine::pretty, read};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

pub(super) const SOURCE: &str = "pump.spec.json";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pump {
    schema_version: u32,
    pub name: String,
    tanks: [String; 2],
    pumps: [String; 3],
    speed_pct: u32,
    pressure_limit_kpa: u32,
    pressure_binding: String,
}

pub(super) fn schema() -> Value {
    let label = json!({"type":"string","minLength":1,"maxLength":32,"pattern":"^\\S(?:[^\\x00-\\x1f\\x7f]*\\S)?$"});
    json!({
        "$schema":"https://json-schema.org/draft/2020-12/schema",
        "type":"object","additionalProperties":false,
        "required":["schema_version","name","tanks","pumps","speed_pct","pressure_limit_kpa","pressure_binding"],
        "properties":{
            "schema_version":{"const":1},"name":label,
            "tanks":{"type":"array","items":label,"minItems":2,"maxItems":2,"uniqueItems":true},
            "pumps":{"type":"array","items":label,"minItems":3,"maxItems":3,"uniqueItems":true},
            "speed_pct":{"type":"integer","minimum":40,"maximum":100},
            "pressure_limit_kpa":{"type":"integer","minimum":350,"maximum":500},
            "pressure_binding":{"const":"header/pressure"}
        }
    })
}

pub(super) fn compile(input: &str) -> Result<Project> {
    generate(&read(Path::new(input), input)?, input)
}

pub(super) fn generate(text: &str, file: &str) -> Result<Project> {
    let spec: Pump = serde_json::from_str(text).map_err(|reason| error("spec", file, reason))?;
    let invalid = |message: String| error("spec", file, message);
    if spec.schema_version != 1 {
        return Err(invalid("Expected schema_version 1".into()));
    }
    for (field, names) in [
        ("name", std::slice::from_ref(&spec.name)),
        ("tanks", spec.tanks.as_slice()),
        ("pumps", spec.pumps.as_slice()),
    ] {
        for (index, label) in names.iter().enumerate() {
            if !crate::machine::label_valid(label)
                || label.chars().count() > 32
                || names[..index].contains(label)
            {
                return Err(invalid(format!(
                    "{field}[{index}] must be a distinct trimmed label of 1–32 characters"
                )));
            }
        }
    }
    if !(40..=100).contains(&spec.speed_pct) {
        return Err(invalid("speed_pct must be 40–100".into()));
    }
    if !(350..=500).contains(&spec.pressure_limit_kpa) {
        return Err(invalid("pressure_limit_kpa must be 350–500".into()));
    }
    if spec.pressure_binding != "header/pressure" {
        return Err(error(
            "binding",
            file,
            "pressure_binding must reference header/pressure (kPa)",
        ));
    }
    let mut signals = Vec::new();
    let mut add = |path: String, label: String, kind: &str| {
        signals.push(json!({"path":path,"label":label,"type":kind,"access":"simulation"}))
    };
    for (index, name) in spec.tanks.iter().enumerate() {
        add(format!("tank/{index}/level"), format!("{name} · %"), "real");
    }
    add(spec.pressure_binding.clone(), "Header · kPa".into(), "real");
    add("header/flow".into(), "Transfer · L/min".into(), "real");
    for (index, name) in spec.pumps.iter().enumerate() {
        add(
            format!("pump/{index}/running"),
            format!("{name} · running"),
            "bool",
        );
        add(
            format!("pump/{index}/fault"),
            format!("{name} · fault"),
            "bool",
        );
    }
    let view = json!({"schema_version":1,"id":"diagnostics","title":"Maintenance",
        "root":{"id":"signals","kind":"IoMonitor","bindings":[],"children":[],"props":{
        "title":"Simulated inputs","tagPaths":signals.iter().map(|item|&item["path"]).collect::<Vec<_>>(),
        "labels":signals.iter().map(|item|&item["label"]).collect::<Vec<_>>()}}});
    let snapshot = json!({"pump":spec,"signals":signals,"view":view,"simulation":true});
    let files = BTreeMap::from([
        (SOURCE, pretty(&spec)?),
        ("views/diagnostics.json", pretty(&view)?),
        ("mapping.json", pretty(&signals)?),
        ("AGENTS.md", include_str!("pump.md").replace("\r\n", "\n")),
    ]);
    Project::assemble(Blueprint::Pump(spec), snapshot, files)
}
