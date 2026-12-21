//! Headless project contract.
use base64::{Engine, engine::general_purpose::STANDARD};
use openwebhmi_project_store::ProjectStore;
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn run(root: &Path, args: &[&str], status: i32) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_owhmi"))
        .current_dir(root)
        .args(args)
        .env_clear()
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(status), "{result:?}");
    serde_json::from_slice(&result.stdout).unwrap()
}
const SPEC: &str = include_str!("../../../examples/authoring/assembly.json");
#[test]
fn portable_assembly() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("input.json"), SPEC).unwrap();
    let init = ["project", "init", "assembly", "--spec", "input.json"];
    run(root, &init, 0);
    assert_eq!(run(root, &init, 2)["code"], "destination");
    run(root, &["project", "validate", "assembly"], 0);
    let snapshot = run(root, &["project", "preview", "assembly"], 0);
    assert_eq!(snapshot["signals"].as_array().unwrap().len(), 8);
    assert_eq!(
        snapshot["view"]["root"]["props"]["pages"],
        serde_json::json!([
            "Overview",
            "Loading",
            "Inspection",
            "Production",
            "Alarms",
            "I/O",
            "Maintenance"
        ])
    );
    let devices = &snapshot["view"]["root"]["children"][2]["children"];
    assert_eq!(devices[0]["props"]["simulationTag"], "HMI_feed_Running");
    assert_eq!(
        devices[0]["children"][0]["props"]["action"],
        "simulation.device.feed.on"
    );
    assert_eq!(devices[2]["children"][1]["props"]["label"], "Retract");
    assert_eq!(
        snapshot["view"]["root"]["children"][3]["children"][3]["children"],
        serde_json::json!([])
    );
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../examples/authoring/assembly.preview.json"
    ))
    .unwrap();
    assert_eq!(snapshot, fixture);
    let catalog = run(root, &["project", "catalog"], 0);
    assert_eq!(
        catalog["machine_schema"]["properties"]["palette"]["enum"],
        catalog["palettes"]
    );
    assert!(catalog["palettes"].is_array());
    let project = ProjectStore::open(root).unwrap().load("assembly").unwrap();
    assert_eq!(project.views.len(), 1);
    assert!(project.drivers.is_empty() && !project.scripts[0].enabled && project.alarms.is_empty());
    fs::write(root.join("assembly/views/machine.json"), "{}").unwrap();
    assert_eq!(
        run(root, &["project", "preview", "assembly"], 2)["file"],
        "views/machine.json"
    );
}
#[test]
fn reject_invalid_before_creating() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for input in [
        SPEC.replace("feed", "../a"),
        SPEC.replace("feed", "exit"),
        SPEC.replace("Fern", "Unknown"),
        SPEC.replace("version\": 1", "version\": 2"),
        SPEC.replace("mode", "extra"),
    ] {
        fs::write(root.join("input.json"), input).unwrap();
        assert_eq!(
            run(
                root,
                &["project", "init", "assembly", "--spec", "input.json"],
                2
            )["code"],
            "spec"
        );
        assert!(!root.join("assembly").exists());
    }
}

#[cfg(unix)]
#[test]
fn rejects_redirected_directories_and_extra_source() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("input.json"), SPEC).unwrap();
    run(
        root,
        &["project", "init", "assembly", "--spec", "input.json"],
        0,
    );
    let validate = ["project", "validate", "assembly"];
    let path = root.join("assembly/scripts");
    fs::rename(&path, root.join("elsewhere")).unwrap();
    std::os::unix::fs::symlink(root.join("elsewhere"), &path).unwrap();
    assert_eq!(run(root, &validate, 2)["code"], "read");
    fs::remove_file(&path).unwrap();
    fs::rename(root.join("elsewhere"), &path).unwrap();
    fs::write(path.join("extra.py"), "raise RuntimeError()").unwrap();
    assert_eq!(run(root, &validate, 2)["code"], "unexpected");
}

#[test]
fn optional_operator_pages_and_branding() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut source: Value = serde_json::from_str(SPEC).unwrap();
    source.as_object_mut().unwrap().remove("operator_pages");
    fs::write(root.join("input.json"), source.to_string()).unwrap();
    assert_eq!(
        run(
            root,
            &["project", "init", "compact", "--spec", "input.json"],
            2
        )["code"],
        "spec"
    );
    source.as_object_mut().unwrap().remove("faceplates");
    source["stations"][0]["equipment"][0]["kind"] = serde_json::json!("sensor");
    source["stations"][0]["equipment"][1]["kind"] = serde_json::json!("valve");
    fs::write(root.join("input.json"), source.to_string()).unwrap();
    run(
        root,
        &["project", "init", "compact", "--spec", "input.json"],
        0,
    );
    let compact = run(root, &["project", "preview", "compact"], 0);
    assert_eq!(
        compact["view"]["root"]["props"]["pages"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(compact["signals"][0]["suggested_tag"], "HMI_feed_Detected");
    assert_eq!(compact["signals"][1]["suggested_tag"], "HMI_index_Open");
    source["logo"] = serde_json::json!("https://invalid.example/logo.png");
    let init = ["project", "init", "branded", "--spec", "input.json"];
    fs::write(root.join("input.json"), source.to_string()).unwrap();
    assert_eq!(run(root, &init, 2)["code"], "spec");
    let logo = STANDARD.encode(include_bytes!(
        "../../../apps/designer/src-tauri/icons/icon.png"
    ));
    source["logo"] = serde_json::json!(format!("data:image/png;base64,{logo}"));
    fs::write(root.join("input.json"), source.to_string()).unwrap();
    run(root, &init, 0);
    assert_eq!(
        run(root, &["project", "preview", "branded"], 0)["view"]["root"]["props"]["logo"],
        source["logo"]
    );
}
