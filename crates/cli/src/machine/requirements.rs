//! Compile a reviewed requirements document into an offline machine and a traceable plan.
use super::{Machine, Station};
use crate::{Palettes, Project, Result, digest, error, read};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Brief {
    schema_version: u32,
    name: String,
    goal: String,
    palette: String,
    controller: Controller,
    stations: Vec<Station>,
    #[serde(default)]
    faceplates: bool,
    #[serde(default)]
    sources: Vec<Source>,
    acceptance: Vec<Check>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Controller {
    model: String,
    driver: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Source {
    device_id: String,
    address: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Check {
    device_id: String,
    action: String,
    expected: String,
}

const DRIVERS: [&str; 5] = ["ethernet_ip", "opc_ua", "modbus", "mqtt", "ads"];

pub(crate) fn schema(machine: &Value) -> Value {
    let text = json!({"type":"string","minLength":1,"maxLength":512,"pattern":r"^\S(?:[^\u0000-\u001f\u007f]*\S)?$"});
    let id = json!({"$ref":"#/$defs/id"});
    let mut stations = machine["properties"]["stations"].clone();
    // Source addresses stay in the plan. They must never become simulation bindings.
    stations["items"]["properties"]["equipment"]["items"]["properties"]["feedback_tag"] =
        json!(false);
    json!({
        "$schema":machine["$schema"], "$defs":machine["$defs"],
        "type":"object", "additionalProperties":false,
        "required":["schema_version","name","goal","palette","controller","stations","acceptance"],
        "properties":{
            "schema_version":{"const":1}, "name":machine["properties"]["name"],
            "goal":text, "palette":machine["properties"]["palette"],
            "faceplates":machine["properties"]["faceplates"], "stations":stations,
            "controller":{
                "type":"object","additionalProperties":false,"required":["model","driver"],
                "properties":{"model":text,"driver":{"enum":DRIVERS}}
            },
            "sources":{"type":"array","maxItems":72,"items":{
                "type":"object","additionalProperties":false,"required":["device_id","address"],
                "properties":{"device_id":id,"address":text}
            }},
            "acceptance":{"type":"array","minItems":1,"maxItems":128,"items":{
                "type":"object","additionalProperties":false,"required":["device_id","action","expected"],
                "properties":{"device_id":id,"action":text,"expected":text}
            }}
        }
    })
}

fn valid_text(value: &str) -> bool {
    !value.is_empty()
        && value.trim() == value
        && value.chars().count() <= 512
        && !value.chars().any(char::is_control)
}

pub(crate) fn compile(input: &str, palettes: &Palettes) -> Result<(Project, Value)> {
    let invalid = |message: &str| error("requirements", input, message);
    let brief: Brief = serde_json::from_str(&read(Path::new(input), input)?)
        .map_err(|reason| invalid(&reason.to_string()))?;
    if brief.schema_version != 1 {
        return Err(invalid("Expected schema_version 1"));
    }
    if !valid_text(&brief.goal) || !valid_text(&brief.controller.model) {
        return Err(invalid(
            "Provide a goal and controller model, each 1 to 512 trimmed characters",
        ));
    }
    if !DRIVERS.contains(&brief.controller.driver.as_str()) {
        return Err(invalid("Unknown controller driver. See project catalog"));
    }
    if !(1..=128).contains(&brief.acceptance.len()) || brief.sources.len() > 72 {
        return Err(invalid(
            "Provide 1 to 128 acceptance checks and at most 72 sources",
        ));
    }
    let mut paths = BTreeMap::new();
    for device in brief.stations.iter().flat_map(|station| &station.equipment) {
        if device.feedback_tag.is_some() {
            return Err(invalid(
                "Use sources for proposed controller addresses, omit feedback_tag",
            ));
        }
        paths.insert(device.id.as_str(), format!("cell/device/{}", device.id));
    }
    let mut addresses = BTreeMap::new();
    for source in &brief.sources {
        let path = paths
            .get(source.device_id.as_str())
            .ok_or_else(|| invalid(&format!("Unknown source device {}", source.device_id)))?;
        if !valid_text(&source.address) || addresses.insert(path.clone(), &source.address).is_some()
        {
            return Err(invalid(&format!(
                "Expected one nonempty address for {}",
                source.device_id
            )));
        }
    }
    let mut checks = Vec::new();
    for check in &brief.acceptance {
        let path = paths
            .get(check.device_id.as_str())
            .ok_or_else(|| invalid(&format!("Unknown acceptance device {}", check.device_id)))?;
        if !valid_text(&check.action) || !valid_text(&check.expected) {
            return Err(invalid(&format!(
                "Provide an action and expected result for {}",
                check.device_id
            )));
        }
        checks.push(
            json!({"path":path,"action":check.action,"expected":check.expected,"status":"not_run"}),
        );
    }
    let requirements_revision =
        digest(&serde_json::to_vec(&brief).map_err(|e| error("serialize", input, e))?);
    let palette = brief.palette.clone();
    let machine = Machine {
        schema_version: 1,
        name: brief.name,
        palette: brief.palette,
        mode: "light".into(),
        operator_pages: true,
        faceplates: brief.faceplates,
        logo: None,
        stations: brief.stations,
    };
    let project = Project::generate(machine, palettes).map_err(|mut reason| {
        reason["file"] = json!(input);
        reason
    })?;
    let mut signals = project.snapshot["signals"].clone();
    let mut unmapped = Vec::new();
    for signal in signals
        .as_array_mut()
        .ok_or_else(|| invalid("Missing generated signals"))?
    {
        let path = signal["path"]
            .as_str()
            .ok_or_else(|| invalid("Missing signal path"))?;
        let address = addresses.get(path);
        if address.is_none() {
            unmapped.push(path.to_owned());
        }
        signal["proposed_address"] = json!(address);
    }
    let mut report = project.summary();
    report["requirements_revision"] = json!(requirements_revision);
    report["controller"] = json!(brief.controller);
    report["goal"] = json!(brief.goal);
    report["palette"] = json!(palette);
    report["pages"] = project.snapshot["view"]["root"]["props"]["pages"].clone();
    report["signals"] = signals;
    report["unmapped_devices"] = json!(unmapped);
    report["evidence_template"] = json!({
        "revision":project.revision,
        "requirements_revision":requirements_revision,
        "results":checks.iter().map(|check|json!({
            "check":check,"status":"not_run","observed":""
        })).collect::<Vec<_>>()
    });
    report["acceptance"] = json!(checks);
    Ok((project, report))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    revision: String,
    requirements_revision: String,
    results: Vec<Observation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    check: Value,
    status: String,
    observed: String,
}

#[derive(Default)]
pub(crate) struct ReviewPolicy {
    require_passed: bool,
    require_mapped: bool,
}

impl ReviewPolicy {
    pub(crate) fn parse(flags: &[&str]) -> Result<Self> {
        let mut policy = Self::default();
        for flag in flags {
            match *flag {
                "--require-passed" if !policy.require_passed => policy.require_passed = true,
                "--require-mapped" if !policy.require_mapped => policy.require_mapped = true,
                _ => {
                    return Err(error(
                        "usage",
                        "",
                        "Use --require-passed and --require-mapped at most once each",
                    ));
                }
            }
        }
        Ok(policy)
    }
}

pub(crate) fn review(
    mut report: Value,
    revision: &str,
    input: &str,
    policy: ReviewPolicy,
) -> Result<Value> {
    let invalid = |reason: &str| error("evidence", input, reason);
    let evidence: Evidence = serde_json::from_str(&read(Path::new(input), input)?)
        .map_err(|reason| invalid(&reason.to_string()))?;
    if evidence.revision != revision
        || report["revision"] != revision
        || report["requirements_revision"] != evidence.requirements_revision
    {
        return Err(invalid(
            "Project or brief changed. Regenerate the plan and repeat the checks",
        ));
    }
    let checks = report["acceptance"]
        .as_array_mut()
        .ok_or_else(|| invalid("Missing acceptance checks"))?;
    if checks.len() != evidence.results.len() {
        return Err(invalid("Keep every planned check, including those not run"));
    }
    let mut outcome = "passed";
    for (index, (check, result)) in checks.iter_mut().zip(evidence.results).enumerate() {
        if *check != result.check {
            return Err(invalid(&format!(
                "Check {} differs from the plan",
                index + 1
            )));
        }
        match result.status.as_str() {
            "failed" if valid_text(&result.observed) => outcome = "failed",
            "passed" if valid_text(&result.observed) => (),
            "not_run" if result.observed.is_empty() => {
                if outcome != "failed" {
                    outcome = "incomplete";
                }
            }
            _ => {
                return Err(invalid(&format!(
                    "Check {} needs passed or failed with an observation, or not_run with empty text",
                    index + 1
                )));
            }
        }
        check["status"] = json!(result.status);
        check["observed"] = json!(result.observed);
    }
    report["outcome"] = json!(outcome);
    report["evidence_source"] = json!("reported_simulation");
    if let Some(fields) = report.as_object_mut() {
        fields.remove("evidence_template");
    }
    let mut blockers = Vec::new();
    if policy.require_passed && outcome != "passed" {
        blockers.push(outcome);
    }
    if policy.require_mapped
        && !report["unmapped_devices"]
            .as_array()
            .is_some_and(Vec::is_empty)
    {
        blockers.push("unmapped_devices");
    }
    if !blockers.is_empty() {
        let mut failure = error(
            "review_blocked",
            input,
            "Review conditions were not met. Inspect blockers, acceptance and unmapped_devices.",
        );
        failure["blockers"] = json!(blockers);
        if let (Some(fields), Value::Object(report)) = (failure.as_object_mut(), report) {
            fields.extend(report);
        }
        return Err(failure);
    }
    Ok(report)
}
