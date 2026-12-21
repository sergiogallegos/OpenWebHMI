use crate::{Result, SOURCE, error};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Machine {
    schema_version: u32,
    pub(super) name: String,
    pub(super) palette: String,
    mode: String,
    stations: Vec<Station>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Station {
    id: String,
    label: String,
    equipment: Vec<Device>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Device {
    id: String,
    label: String,
    kind: Kind,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Motor,
    Cylinder,
    Camera,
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

fn label_valid(label: &str) -> bool {
    !label.is_empty()
        && label.trim() == label
        && label.chars().count() <= 48
        && !label.chars().any(char::is_control)
}

fn pretty(value: impl Serialize) -> Result<String> {
    serde_json::to_string_pretty(&value)
        .map(|text| text + "\n")
        .map_err(|e| error("serialize", SOURCE, e))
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
        for station in &self.stations {
            check(&station.id, &station.label)?;
            if !(1..=12).contains(&station.equipment.len())
                || !pages.insert(station.label.to_lowercase())
            {
                return Err(invalid(
                    "Use unique station names other than Overview and 1 to 12 devices per station",
                ));
            }
            for device in &station.equipment {
                check(&device.id, &device.label)?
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
                    Kind::Motor => ("Running", "Running", "Stopped"),
                    Kind::Cylinder => ("Extended", "Extended", "Retracted"),
                    Kind::Camera => ("Online", "Online", "Offline"),
                };
                let path = format!("device/{}", device.id);
                signals.push(json!({
                    "station": station.id,
                    "kind": device.kind,
                    "path": format!("cell/{path}"),
                    "suggested_tag": format!("HMI_{}_{suffix}",device.id),
                    "data_type": "BOOL",
                    "access": "read",
                }));
                devices.push(json!({
                    "id": format!("device-{}",device.id),
                    "kind": "DeviceCard",
                    "props": {
                        "label": device.label,
                        "healthyText": on,
                        "faultText": off,
                        "neutralWhenFalse": !matches!(device.kind,Kind::Camera)
                    },
                    "bindings": [binding("healthy",&path)],
                    "children": [],
                }));
            }
            details.push(page(&format!("page-{}", station.id), devices));
        }
        let commands = ["start", "stop"].map(|action| json!({
            "id": action,
            "kind": "MachineCommand",
            "props": {
                "label": if action == "start" { "Start" } else { "Stop" },
                "action": format!("simulation.{action}"),
                "appearance": action,
                "blockedReason": "Check simulation state"
            },
            "bindings": [binding("permitted",&format!("{action}/allowed")),binding("actual",&format!("{action}/active"))],
            "children": [],
        }));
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
        let view = json!({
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
            ("AGENTS.md", include_str!("instructions.md").into()),
        ]))
    }
}
