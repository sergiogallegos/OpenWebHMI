//! Apply ID-based edits in memory before validating the complete candidate.
use super::{Device, Machine, Station};
use crate::{Result, error};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    schema_version: u32,
    operations: Vec<Operation>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    AddStation { station: Station },
    AddDevice { station_id: String, device: Device },
    Rename { id: String, label: String },
    Remove { id: String },
    SetFeedback { id: String, tag: String },
    SetTheme { palette: String, mode: String },
}

pub(crate) fn patch_schema(schema: &Value) -> Value {
    let properties = &schema["properties"];
    let station = &properties["stations"]["items"];
    let device = &station["properties"]["equipment"]["items"];
    let id = json!({"$ref":"#/$defs/id"});
    let label = json!({"$ref":"#/$defs/label"});
    let variants=[
        ("add_station",json!({"station":station})),
        ("add_device",json!({"station_id":id,"device":device})),
        ("remove",json!({"id":id})),
        ("rename",json!({"id":id,"label":label})),
        ("set_feedback",json!({"id":id,"tag":device["properties"]["feedback_tag"]})),
        ("set_theme",json!({"palette":properties["palette"],"mode":properties["mode"]})),
    ].map(|(op,mut fields)|{
        fields["op"]=json!({"const":op});
        let required=fields.as_object().into_iter().flat_map(|map|map.keys()).collect::<Vec<_>>();
        json!({"type":"object","additionalProperties":false,"required":required,"properties":fields})
    });
    json!({
        "$schema":schema["$schema"],"$defs":schema["$defs"],"type":"object",
        "required":["schema_version","operations"],"additionalProperties":false,
        "properties":{"schema_version":{"const":1},
            "operations":{"type":"array","minItems":1,"maxItems":128,"items":{"oneOf":variants}}}
    })
}

impl Machine {
    pub(crate) fn edited(&self, file: &str, text: &str) -> Result<Self> {
        let patch: Patch =
            serde_json::from_str(text).map_err(|reason| error("patch", file, reason))?;
        if patch.schema_version != 1 || !(1..=128).contains(&patch.operations.len()) {
            return Err(error(
                "patch",
                file,
                "Expected schema_version 1 and 1 to 128 operations",
            ));
        }
        let mut next = self.clone();
        for (index, operation) in patch.operations.into_iter().enumerate() {
            let missing = |id: &str| {
                error(
                    "patch",
                    file,
                    format!("operations[{index}]: unknown target {id}"),
                )
            };
            match operation {
                Operation::AddStation { station } => next.stations.push(station),
                Operation::AddDevice { station_id, device } => {
                    let station = next
                        .stations
                        .iter_mut()
                        .find(|item| item.id == station_id)
                        .ok_or_else(|| missing(&station_id))?;
                    station.equipment.push(device);
                }
                Operation::SetTheme { palette, mode } => {
                    next.palette = palette;
                    next.mode = mode;
                }
                Operation::SetFeedback { id, tag } => {
                    let device = next
                        .stations
                        .iter_mut()
                        .flat_map(|item| &mut item.equipment)
                        .find(|item| item.id == id)
                        .ok_or_else(|| missing(&id))?;
                    device.feedback_tag = Some(tag);
                }
                Operation::Rename { id, label } => {
                    if let Some(station) = next.stations.iter_mut().find(|item| item.id == id) {
                        station.label = label;
                    } else {
                        let device = next
                            .stations
                            .iter_mut()
                            .flat_map(|item| &mut item.equipment)
                            .find(|item| item.id == id)
                            .ok_or_else(|| missing(&id))?;
                        device.label = label;
                    }
                }
                Operation::Remove { id } => {
                    if let Some(position) = next.stations.iter().position(|item| item.id == id) {
                        next.stations.remove(position);
                    } else {
                        let station = next
                            .stations
                            .iter_mut()
                            .find(|item| item.equipment.iter().any(|device| device.id == id))
                            .ok_or_else(|| missing(&id))?;
                        station.equipment.retain(|device| device.id != id);
                    }
                }
            }
            next.validate().map_err(|mut reason| {
                reason["operation_index"] = json!(index);
                reason
            })?;
        }
        Ok(next)
    }

    pub(crate) fn review_sections(&self, snapshot: &Value) -> Value {
        let mut stations = vec![];
        let mut devices = vec![];
        for station in &self.stations {
            stations.push(json!({
                "id": station.id, "label": station.label,
                "equipment": station.equipment.iter().map(|item| &item.id).collect::<Vec<_>>()
            }));
            for device in &station.equipment {
                devices.push(json!({
                    "id": device.id, "station": station.id, "label": device.label,
                    "kind": device.kind, "feedback_tag": device.feedback_tag
                }));
            }
        }
        json!({
            "settings": {
                "name":self.name,"mode":self.mode,"palette":self.palette,
                "operator_pages":self.operator_pages,"faceplates":self.faceplates,
                "logo_sha256":self.logo.as_ref().map(|value|crate::digest(value.as_bytes())),
                "station_order":self.stations.iter().map(|item|&item.id).collect::<Vec<_>>()
            },
            "stations":stations,"devices":devices,"signals":snapshot["signals"]
        })
    }
}
