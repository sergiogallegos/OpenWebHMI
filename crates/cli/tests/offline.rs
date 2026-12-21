//! Headless project contract.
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
