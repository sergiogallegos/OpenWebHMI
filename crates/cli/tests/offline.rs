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

const PATCH: &str = include_str!("../../../examples/authoring/add-inspection.json");

fn setup_edit(root: &Path) {
    fs::write(root.join("source.json"), SPEC).unwrap();
    fs::write(root.join("patch.json"), PATCH).unwrap();
    run(
        root,
        &["project", "init", "base", "--spec", "source.json"],
        0,
    );
}
const EDIT: [&str; 7] = [
    "project",
    "edit",
    "base",
    "--patch",
    "patch.json",
    "--out",
    "candidate",
];

#[test]
fn review_station_change_and_apply_to_fresh_directory() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup_edit(root);
    let original = run(root, &["project", "inspect", "base"], 0);
    let report = run(root, &EDIT, 0);
    assert_eq!(
        report,
        run(root, &["project", "diff", "base", "candidate"], 0)
    );
    assert_eq!(report["base_revision"], original["revision"]);
    assert_eq!(report["changes"]["stations"]["added"][0]["id"], "verify");
    assert_eq!(
        report["changes"]["devices"]["added"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        report["changes"]["signals"]["added"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        report["changes"]["signals"]["modified"],
        serde_json::json!([])
    );
    let id = report["review_id"].as_str().unwrap();
    let preview = run(root, &["project", "preview", "candidate"], 0);
    assert_eq!(preview["revision"], report["candidate_revision"]);
    assert_eq!(
        preview["view"]["root"]["props"]["pages"][3],
        "Final inspection"
    );
    assert_eq!(
        run(
            root,
            &[
                "project",
                "apply",
                "base",
                "candidate",
                "--reviewed",
                "wrong",
                "--out",
                "accepted"
            ],
            2
        )["code"],
        "stale_review"
    );
    let apply = [
        "project",
        "apply",
        "base",
        "candidate",
        "--reviewed",
        id,
        "--out",
        "accepted",
    ];
    run(root, &apply, 0);
    assert_eq!(run(root, &apply, 2)["code"], "destination");
    assert_eq!(run(root, &["project", "preview", "accepted"], 0), preview);
    assert_eq!(run(root, &["project", "inspect", "base"], 0), original);
    assert_eq!(
        fs::read(root.join("base/theme/theme.json")).unwrap(),
        fs::read(root.join("accepted/theme/theme.json")).unwrap()
    );
    assert_eq!(
        ProjectStore::open(root)
            .unwrap()
            .load("accepted")
            .unwrap()
            .views
            .len(),
        1
    );
}

#[test]
fn reject_partial_edits_nested_output_and_stale_review() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup_edit(root);
    let mut nested = EDIT;
    nested[6] = "base/new";
    assert_eq!(run(root, &nested, 2)["code"], "destination");
    let report = run(root, &EDIT, 0);
    let id = report["review_id"].as_str().unwrap();
    fs::write(root.join("patch.json"), PATCH.replace("verify", "load")).unwrap();
    let mut bad = EDIT;
    bad[6] = "bad";
    run(root, &bad, 2);
    assert!(!root.join("bad").exists());
    fs::write(
        root.join("patch.json"),
        PATCH.replace("verify", "different"),
    )
    .unwrap();
    bad[6] = "different";
    run(root, &bad, 0);
    for (base, candidate) in [("base", "different"), ("different", "candidate")] {
        assert_eq!(
            run(
                root,
                &[
                    "project",
                    "apply",
                    base,
                    candidate,
                    "--reviewed",
                    id,
                    "--out",
                    "accepted"
                ],
                2
            )["code"],
            "stale_review"
        );
    }
    assert!(!root.join("accepted").exists());
    fs::write(root.join("base/scripts/summary.py"), "print('custom')").unwrap();
    assert_eq!(run(root, &bad, 2)["code"], "drift");
}

#[test]
fn patch_catalog_and_review_preserve_custom_tags_and_branding() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    setup_edit(root);
    let catalog = run(root, &["project", "catalog"], 0);
    assert!(catalog["patch_schema"]["properties"]["operations"].is_object());
    let settings = serde_json::json!({"schema_version":1,"operations":[
      {"op":"rename","id":"feed","label":"Supply motor"},
      {"op":"set_feedback","id":"feed","tag":"SupplyRunning"},
      {"op":"set_theme","palette":"Sky","mode":"dark"},
      {"op":"remove","id":"index"},
      {"op":"add_device","station_id":"load","device":{"id":"inlet","label":"Inlet valve","kind":"valve"}}
    ]});
    fs::write(root.join("setup.json"), settings.to_string()).unwrap();
    let report = run(
        root,
        &[
            "project",
            "edit",
            "base",
            "--patch",
            "setup.json",
            "--out",
            "custom",
        ],
        0,
    );
    assert_eq!(
        report["changes"]["signals"]["modified"][0]["after"]["suggested_tag"],
        "SupplyRunning"
    );
    assert_eq!(report["changes"]["devices"]["removed"][0]["id"], "index");
    let edited = run(
        root,
        &[
            "project",
            "edit",
            "custom",
            "--patch",
            "patch.json",
            "--out",
            "next",
        ],
        0,
    );
    let snapshot = run(root, &["project", "preview", "next", "--base", "custom"], 0);
    assert_eq!(snapshot["review"]["review_id"], edited["review_id"]);
    assert_eq!(
        snapshot["review"]["candidate_revision"],
        snapshot["revision"]
    );
    assert_eq!(snapshot["signals"][0]["suggested_tag"], "SupplyRunning");
    assert_eq!(snapshot["mode"], "dark");
    assert_eq!(snapshot["palette"], "Sky");
    assert_eq!(
        snapshot["view"]["root"]["children"][2],
        run(root, &["project", "preview", "custom"], 0)["view"]["root"]["children"][2]
    );
    fs::write(
        root.join("patch.json"),
        settings
            .to_string()
            .replace("SupplyRunning", "hmi_exit_running"),
    )
    .unwrap();
    assert_eq!(run(root, &EDIT, 2)["code"], "spec");
    assert!(!root.join("candidate").exists());
}
