mod edits;
pub(crate) mod requirements;
pub(crate) use edits::patch_schema;

use crate::{Result, SOURCE, error};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Machine {
    schema_version: u32,
    pub(super) name: String,
    pub(super) palette: String,
    mode: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    operator_pages: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    faceplates: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    logo: Option<String>,
    stations: Vec<Station>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Station {
    id: String,
    label: String,
    equipment: Vec<Device>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Device {
    id: String,
    label: String,
    kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    feedback_tag: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Motor,
    Vfd,
    Cylinder,
    Camera,
    Sensor,
    Valve,
}

const OPERATOR_PAGES: [&str; 4] = ["Production", "Alarms", "I/O", "Maintenance"];

fn valid_logo(value: &str) -> bool {
    let Some(encoded) = value.strip_prefix("data:image/png;base64,") else {
        return false;
    };
    if encoded.len() > 65536 {
        return false;
    }
    let Ok(bytes) = STANDARD.decode(encoded) else {
        return false;
    };
    bytes.len() >= 45
        && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        && &bytes[12..16] == b"IHDR"
        && &bytes[bytes.len() - 8..bytes.len() - 4] == b"IEND"
        && bytes[16..24]
            .as_chunks::<4>()
            .0
            .iter()
            .all(|side| matches!(u32::from_be_bytes(*side), 1..=2048))
}

fn binding(prop: &str, path: &str) -> Value {
    json!({"prop": prop, "source": {"kind": "tag", "path": format!("cell/{path}")}})
}

fn page(id: &str, children: Vec<Value>) -> Value {
    json!({
        "id": id,
        "kind": "Container",
        "props": {"gap": 12, "padding": 12, "background": "transparent"},
        "bindings": [],
        "children": children,
    })
}

pub(super) fn label_valid(label: &str) -> bool {
    !label.is_empty()
        && label.trim() == label
        && label.chars().count() <= 48
        && !label.chars().any(char::is_control)
}

pub(super) fn pretty(value: impl Serialize) -> Result<String> {
    serde_json::to_string_pretty(&value)
        .map(|text| text + "\n")
        .map_err(|e| error("serialize", SOURCE, e))
}

fn command(action: &str, label: &str, appearance: &str, reason: &str) -> Value {
    json!({
        "id": action, "kind": "MachineCommand",
        "props": {
            "label": label, "action": format!("simulation.{action}"),
            "appearance": appearance, "blockedReason": reason
        },
        "bindings": [
            binding("permitted", &format!("{action}/allowed")),
            binding("actual", &format!("{action}/active"))
        ],
        "children": []
    })
}

fn faceplate_commands(device: &Device) -> Vec<Value> {
    let actions: &[(&str, &str)] = match device.kind {
        Kind::Motor => &[("on", "Run motor"), ("off", "Stop motor")],
        Kind::Vfd => &[
            ("on", "Run drive"),
            ("off", "Stop drive"),
            ("low", "Low speed"),
            ("high", "High speed"),
        ],
        Kind::Cylinder => &[("on", "Extend"), ("off", "Retract")],
        Kind::Valve => &[("on", "Open valve"), ("off", "Close valve")],
        Kind::Sensor | Kind::Camera => &[],
    };
    actions
        .iter()
        .map(|(direction, label)| {
            let action = format!("device.{}.{direction}", device.id);
            command(&action, label, "normal", "Check manual state")
        })
        .collect()
}

fn metric(id: &str, label: &str) -> Value {
    json!({
        "id": id, "kind":"KpiCard", "props":{"label":label},
        "bindings":[binding("value",id)], "children":[]
    })
}

fn operator_pages(signals: &[Value], labels: Vec<String>) -> [Value; 4] {
    let paths = signals
        .iter()
        .map(|signal| &signal["path"])
        .collect::<Vec<_>>();
    let mut production = page(
        "production",
        vec![
            page(
                "counts",
                vec![
                    metric("accepted", "Accepted parts"),
                    metric("rejected", "Rejected parts"),
                    metric("yield", "First pass yield (%)"),
                ],
            ),
            page(
                "recent",
                vec![
                    json!({
                        "id":"trend-title","kind":"Label","props":{"text":"Yield by cycle (%) · last 8 cycles"},
                        "bindings":[], "children":[]
                    }),
                    json!({
                        "kind":"BarChart","id":"recent-yield","props":{"max":100},
                        "bindings":[binding("data","trend")],"children":[]
                    }),
                ],
            ),
        ],
    );
    production["props"]["direction"] = json!("row");
    [
        production,
        page(
            "alarms",
            vec![
                metric("active", "Active alarms"),
                json!({
                    "id":"journal","kind":"DataGrid",
                    "props":{"columns":[
                        {"key":"event","type":"number","label":"Event"},
                        {"key":"cycle","type":"number","label":"Cycle"},
                        {"key":"state","type":"string","label":"Station fault history"}
                    ]},
                    "bindings":[binding("rows","journal")],"children":[]
                }),
            ],
        ),
        page(
            "io",
            vec![json!({
                "kind":"IoMonitor","id":"signals",
                "props":{"title":"Simulated feedback · proposed BOOL tags","tagPaths":paths,"labels":labels},
                "bindings":[],"children":[]
            })],
        ),
        page(
            "maintenance",
            vec![
                metric("faults", "Fault events"),
                metric("since", "Cycles since last fault or startup"),
                metric("manual-cycles", "Manual cycles"),
            ],
        ),
    ]
}

impl Machine {
    fn validate(&self) -> Result<()> {
        let invalid = |message: &str| error("spec", SOURCE, message);
        if self.schema_version != 1 {
            return Err(invalid("Expected schema_version 1"));
        }
        if !matches!(self.mode.as_str(), "light" | "dark") {
            return Err(invalid("Expected light or dark mode"));
        }
        if !label_valid(&self.name) || !(1..=6).contains(&self.stations.len()) {
            return Err(invalid("Provide a name and 1 to 6 stations"));
        }
        let mut pages = HashSet::from(["overview".to_owned()]);
        if self.faceplates && !self.operator_pages {
            return Err(invalid(
                "Faceplates require operator_pages for Manual and Stop controls",
            ));
        }
        if self.operator_pages {
            pages.extend(OPERATOR_PAGES.map(|name| name.to_lowercase()));
        }
        if self.logo.as_deref().is_some_and(|value| !valid_logo(value)) {
            return Err(invalid(
                "Expected an embedded PNG logo up to 48 KiB and 2048 px per side",
            ));
        }
        let mut ids = HashSet::new();
        let mut check = |id: &str, label: &str| {
            if !label_valid(label)
                || id.len() > 19
                || !id.starts_with(|c: char| c.is_ascii_lowercase())
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
                || !ids.insert(id.to_string())
            {
                return Err(invalid(&format!(
                    "Invalid label or invalid/duplicate id {id}. Use unique [a-z][a-z0-9_]{{0,18}} and labels of 1 to 48 characters"
                )));
            }
            Ok(())
        };
        // A drive named "station" or "device" can otherwise alias a BOOL named "hz".
        let mut feedback = HashSet::new();
        let mut reserve = |path: String| {
            if feedback.insert(path.clone()) {
                Ok(())
            } else {
                Err(invalid(&format!("Duplicate feedback path cell/{path}")))
            }
        };
        for station in &self.stations {
            check(&station.id, &station.label)?;
            reserve(format!("station/{}", station.id))?;
            if !(1..=12).contains(&station.equipment.len())
                || !pages.insert(station.label.to_lowercase())
            {
                return Err(invalid(
                    "Avoid duplicate or reserved page names and 1 to 12 devices per station",
                ));
            }
            for device in &station.equipment {
                check(&device.id, &device.label)?;
                reserve(format!("device/{}", device.id))?;
                if matches!(device.kind, Kind::Vfd) {
                    reserve(format!("{}/hz", device.id))?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn generate(&self, theme: &mut Value) -> Result<Value> {
        self.validate()?;
        theme["mode"] = json!(self.mode);
        let mut pages = vec!["Overview"];
        let mut overview = vec![json!({
            "id": "cycles",
            "kind": "KpiCard",
            "props": {"label": "Completed cycles"},
            "bindings": [binding("value", "cycles")],
            "children": [],
        })];
        let mut signals = vec![];
        let mut labels = Vec::new();
        let mut tags = HashSet::new();
        let mut details = vec![];
        for station in &self.stations {
            pages.push(&station.label);
            overview.push(json!({
                "id": format!("station-{}",station.id),
                "kind": "DeviceCard",
                "props": {
                    "label": station.label,
                    "detailPage": station.label,
                    "healthyText": "Ready",
                    "faultText": "Check station"
                },
                "bindings": [binding("healthy",&format!("station/{}",station.id))],
                "children": [],
            }));
            let mut devices = vec![];
            for device in &station.equipment {
                let (suffix, on, off) = match device.kind {
                    Kind::Motor | Kind::Vfd => ("Running", "Running", "Stopped"),
                    Kind::Cylinder => ("Extended", "Extended", "Retracted"),
                    Kind::Sensor => ("Detected", "Detected", "Clear"),
                    Kind::Valve => ("Open", "Open", "Closed"),
                    Kind::Camera => ("Online", "Online", "Offline"),
                };
                let path = format!("device/{}", device.id);
                let tag = device
                    .feedback_tag
                    .clone()
                    .unwrap_or_else(|| format!("HMI_{}_{suffix}", device.id));
                if device.feedback_tag.is_some()
                    && (tag.len() > 32
                        || !tag.starts_with(|c: char| c.is_ascii_alphabetic())
                        || !tag.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                        || tag.contains("__")
                        || tag.ends_with('_'))
                    || !tags.insert(tag.to_ascii_lowercase())
                {
                    return Err(error(
                        "spec",
                        SOURCE,
                        format!("Invalid or duplicate scalar feedback tag for {}", device.id),
                    ));
                }
                labels.push(format!("{} · {} · {tag}", station.label, device.label));
                signals.push(json!({
                    "station": station.id,
                    "kind": device.kind,
                    "path": format!("cell/{path}"),
                    "suggested_tag": tag,
                    "data_type": "BOOL",
                    "access": "read",
                }));
                let mut bindings = vec![binding("healthy", &path)];
                if matches!(device.kind, Kind::Vfd) {
                    bindings.push(binding("hz", &format!("{}/hz", device.id)));
                }
                let mut card = json!({
                    "id": format!("device-{}",device.id),
                    "kind": "DeviceCard",
                    "props": {
                        "label": device.label,
                        "healthyText": on,
                        "faultText": off,
                        "neutralWhenFalse": !matches!(device.kind,Kind::Camera)
                    },
                    "bindings": bindings,
                    "children": [],
                });
                if self.faceplates {
                    card["props"]["simulationTag"] = json!(tag);
                    card["children"] = json!(faceplate_commands(device));
                }
                devices.push(card);
            }
            details.push(page(&format!("page-{}", station.id), devices));
        }
        let mut commands = vec![
            command("start", "Start", "start", "Check simulation state"),
            command("stop", "Stop", "stop", "Check simulation state"),
        ];
        if self.operator_pages {
            pages.extend(OPERATOR_PAGES);
            details.extend(operator_pages(&signals, labels));
            commands.insert(
                0,
                json!({
                    "kind": "ModeSelector", "id": "modes", "props": {"label": "Operating mode"},
                    "bindings": [], "children": [
                        command("auto", "Auto", "mode", "Stop and clear fault first"),
                        command("manual", "Manual", "mode", "Stop and clear fault first")
                    ]
                }),
            );
            commands.push(command(
                "single",
                "Single cycle",
                "normal",
                "Select Manual and clear fault",
            ));
        }
        let mut children = vec![
            json!({
                "id": "controls",
                "kind": "CommandBar",
                "props": {"label": "Simulation controls"},
                "bindings": [],
                "children": commands,
            }),
            page("overview", overview),
        ];
        children.extend(details);
        let mut view = json!({
            "schema_version": 1,
            "id": "machine",
            "title": self.name,
            "root": {
                "kind": "MachineLayout",
                "id": "machine",
                "props": {"title": self.name, "pages": pages},
                "bindings": (["status", "message", "alarms", "operator", "clock"]
                    .map(|name| binding(name, name))),
                "children": children
            },
        });
        if let Some(logo) = &self.logo {
            view["root"]["props"]["logo"] = json!(logo);
        }
        Ok(json!({
            "view": view,
            "signals": signals,
            "palette": self.palette,
            "mode": self.mode,
            "simulation": true,
        }))
    }

    pub(super) fn files(
        &self,
        snapshot: &Value,
        theme: Value,
    ) -> Result<BTreeMap<&'static str, String>> {
        let meta = toml::to_string(&json!({"schema_version": 1, "name": self.name}))
            .map_err(|e| error("serialize", "project.toml", e))?;
        let alarm = json!([{
            "id": "cell-fault", "label": "Station fault", "priority": 2,
            "tag_path": "cell/fault", "condition": {"kind": "digital", "active_when": true},
            "message": "Check station", "enabled": false, "require_ack": false
        }]);
        let scripts = json!([{
            "id": "summary", "path": "scripts/summary.py", "enabled": false, "triggers": []
        }]);
        Ok(BTreeMap::from([
            (SOURCE, pretty(self)?),
            ("project.toml", meta),
            ("views/machine.json", pretty(&snapshot["view"])?),
            ("theme/theme.json", pretty(theme)?),
            ("mapping.json", pretty(&snapshot["signals"])?),
            ("alarm-proposal.json", pretty(alarm)?),
            ("scripts/scripts.json", pretty(scripts)?),
            (
                "scripts/summary.py",
                "def summary(cycles):\n    return f'Completed cycles: {cycles}'\n".into(),
            ),
            (
                ".gitignore",
                "*.sqlite*\n.env*\n.venv/\n__pycache__/\n".into(),
            ),
            (
                "AGENTS.md",
                include_str!("instructions.md").replace("\r\n", "\n"),
            ),
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_frequency_cannot_share_a_station_or_device_feedback_path() {
        for (station, drive, sensor) in [("hz", "station", "ready"), ("line", "device", "hz")] {
            let machine: Machine = serde_json::from_value(json!({
                "schema_version": 1, "name": "Transfer", "palette": "default", "mode": "light",
                "stations": [{"id":station,"label":"Transfer","equipment":[
                    {"id":drive,"label":"Feed","kind":"vfd"},
                    {"id":sensor,"label":"Ready","kind":"sensor"}
                ]}]
            }))
            .unwrap();
            let problem = machine.generate(&mut json!({})).unwrap_err();
            assert_eq!(problem["code"], "spec");
        }
    }

    #[test]
    fn passive_drives_keep_frequency_feedback_without_proposing_speed_writes() {
        let machine: Machine = serde_json::from_value(json!({
            "schema_version": 1, "name": "Transfer", "palette": "default", "mode": "light",
            "stations": [{"id":"transfer","label":"Transfer","equipment":[
                {"id":"infeed","label":"Feed","kind":"vfd"},
                {"id":"outfeed","label":"Feed","kind":"vfd","feedback_tag":"ExitRunning"},
                {"id":"lift","label":"Lift","kind":"motor"}
            ]}]
        }))
        .unwrap();
        let snapshot = machine.generate(&mut json!({})).unwrap();
        let cards = &snapshot["view"]["root"]["children"][2]["children"];
        for (index, id) in ["infeed", "outfeed"].iter().enumerate() {
            assert_eq!(
                cards[index]["bindings"],
                json!([
                    binding("healthy", &format!("device/{id}")),
                    binding("hz", &format!("{id}/hz"))
                ])
            );
            assert_eq!(cards[index]["children"], json!([]));
            assert!(cards[index]["props"].get("simulationTag").is_none());
        }
        assert_eq!(
            cards[2]["bindings"],
            json!([binding("healthy", "device/lift")])
        );
        let signals = snapshot["signals"].as_array().unwrap();
        assert_eq!(signals.len(), 3);
        assert!(
            signals
                .iter()
                .all(|signal| signal["data_type"] == "BOOL" && signal["access"] == "read")
        );
        assert_eq!(signals[0]["suggested_tag"], "HMI_infeed_Running");
        assert_eq!(signals[1]["suggested_tag"], "ExitRunning");
    }
}
