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
    report["palette"] = json!(project.machine.palette);
    report["pages"] = project.snapshot["view"]["root"]["props"]["pages"].clone();
    report["signals"] = signals;
    report["unmapped_devices"] = json!(unmapped);
    report["acceptance"] = json!(checks);
    Ok((project, report))
}
