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
const BRIEF: &str = include_str!("../../../examples/authoring/assembly.requirements.json");

#[test]
fn acceptance_review_is_bound_to_the_brief_and_project() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("brief.json"), BRIEF).unwrap();
    let report = run(
        root,
        &["project", "init", "draft", "--requirements", "brief.json"],
        0,
    );
    let args = [
        "project",
        "review",
        "draft",
        "--requirements",
        "brief.json",
        "--evidence",
        "results.json",
    ];
    let mut evidence = report["evidence_template"].clone();
    fs::write(root.join("results.json"), evidence.to_string()).unwrap();
    assert_eq!(run(root, &args, 0)["outcome"], "incomplete");
    for result in evidence["results"].as_array_mut().unwrap() {
        result["status"] = "passed".into();
        result["observed"] = "Matched the simulated sequence in the preview".into();
    }
    fs::write(root.join("results.json"), evidence.to_string()).unwrap();
    let review = run(root, &args, 0);
    assert_eq!(review["outcome"], "passed");
    assert_eq!(review["unmapped_devices"].as_array().unwrap().len(), 7);
    evidence["results"][0]["status"] = "failed".into();
    fs::write(root.join("results.json"), evidence.to_string()).unwrap();
    assert_eq!(run(root, &args, 0)["outcome"], "failed");
    for (pointer, value) in [
        ("/revision", "stale"),
        ("/requirements_revision", "stale"),
        ("/results/0/observed", ""),
        ("/results/0/status", "maybe"),
        ("/results/0/check/expected", "silently changed"),
    ] {
        let mut invalid = evidence.clone();
        *invalid.pointer_mut(pointer).unwrap() = value.into();
        fs::write(root.join("results.json"), invalid.to_string()).unwrap();
        assert_eq!(run(root, &args, 2)["code"], "evidence");
    }
    let mut missing = evidence.clone();
    missing["results"].as_array_mut().unwrap().pop();
    fs::write(root.join("results.json"), missing.to_string()).unwrap();
    assert_eq!(run(root, &args, 2)["code"], "evidence");
    fs::write(root.join("results.json"), evidence.to_string()).unwrap();
    let mut changed: Value = serde_json::from_str(BRIEF).unwrap();
    changed["goal"] = "A revised goal".into();
    fs::write(root.join("brief.json"), changed.to_string()).unwrap();
    assert_eq!(run(root, &args, 2)["code"], "evidence");
}

#[test]
fn requirements_plan_and_generation_agree() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("brief.json"), BRIEF).unwrap();
    let plan = ["project", "plan", "--requirements", "brief.json"];
    let report = run(root, &plan, 0);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    assert_eq!(report["simulation"], true);
    assert_eq!(report["controller"]["driver"], "ethernet_ip");
    assert_eq!(
        report["signals"][0]["proposed_address"],
        "FeedMotor_Running"
    );
    assert_eq!(report["signals"][0]["access"], "read");
    assert_eq!(report["signals"][1]["proposed_address"], Value::Null);
    assert_eq!(report["unmapped_devices"].as_array().unwrap().len(), 7);
    assert_eq!(report["acceptance"][0]["status"], "not_run");
    assert_eq!(report["acceptance"][0]["path"], "cell/device/feed");
    assert_eq!(report["pages"].as_array().unwrap().len(), 7);
    assert_eq!(report, run(root, &plan, 0));
    for dest in ["first", "second"] {
        let args = ["project", "init", dest, "--requirements", "brief.json"];
        assert_eq!(report, run(root, &args, 0));
        assert_eq!(run(root, &args, 2)["code"], "destination");
        assert_eq!(
            run(root, &["project", "validate", dest], 0)["revision"],
            report["revision"]
        );
        let preview = run(root, &["project", "preview", dest], 0);
        assert_eq!(
            preview,
            serde_json::from_str::<Value>(include_str!(
                "../../../examples/authoring/assembly.preview.json"
            ))
            .unwrap()
        );
        let project = ProjectStore::open(root).unwrap().load(dest).unwrap();
        assert!(project.drivers.is_empty() && project.scripts.iter().all(|s| !s.enabled));
    }
    let catalog = run(root, &["project", "catalog"], 0);
    let schema = &catalog["requirements_schema"];
    assert_eq!(schema["properties"]["palette"]["enum"], catalog["palettes"]);
    assert_eq!(schema["additionalProperties"], false);
    let mut changed: Value = serde_json::from_str(BRIEF).unwrap();
    changed["goal"] = "Review timing at discharge".into();
    fs::write(root.join("brief.json"), changed.to_string()).unwrap();
    let revised = run(root, &plan, 0);
    assert_ne!(
        report["requirements_revision"],
        revised["requirements_revision"]
    );
    assert_eq!(report["revision"], revised["revision"]);
    changed["palette"] = "Sky".into();
    changed["controller"]["driver"] = "ads".into();
    changed["sources"][0]["address"] = "MAIN.Feed.bRunning".into();
    fs::write(root.join("brief.json"), changed.to_string()).unwrap();
    let revised = run(root, &plan, 0);
    assert_ne!(report["revision"], revised["revision"]);
    assert_eq!(
        revised["signals"][0]["proposed_address"],
        "MAIN.Feed.bRunning"
    );
}

#[test]
fn invalid_requirements_leave_no_project() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for (pointer, value) in [
        ("/schema_version", "2"),
        ("/goal", r#"" ""#),
        ("/controller/driver", r#""guess""#),
        ("/sources/0/device_id", r#""unknown""#),
        ("/sources/0/address", r#"" ""#),
        ("/acceptance", "[]"),
        ("/acceptance/0/device_id", r#""load""#),
        ("/acceptance/0/expected", r#""""#),
        ("/palette", r#""Unknown""#),
        ("/stations/1/id", r#""load""#),
    ] {
        let mut brief: Value = serde_json::from_str(BRIEF).unwrap();
        *brief.pointer_mut(pointer).unwrap() = serde_json::from_str(value).unwrap();
        fs::write(root.join("brief.json"), brief.to_string()).unwrap();
        let result = run(
            root,
            &["project", "init", "out", "--requirements", "brief.json"],
            2,
        );
        assert_eq!(result["file"], "brief.json", "{pointer}");
        assert!(!root.join("out").exists());
    }
    let mut brief: Value = serde_json::from_str(BRIEF).unwrap();
    let duplicate = brief["sources"][0].clone();
    brief["sources"].as_array_mut().unwrap().push(duplicate);
    for key in ["duplicate", "write"] {
        if key == "write" {
            brief["sources"].as_array_mut().unwrap().pop();
            brief["sources"][0]["access"] = "write".into();
        }
        fs::write(root.join("brief.json"), brief.to_string()).unwrap();
        assert_eq!(
            run(
                root,
                &["project", "plan", "--requirements", "brief.json"],
                2
            )["code"],
            "requirements"
        );
    }
}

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

fn packages(root: &Path) {
    setup_edit(root);
    run(root, &EDIT, 0);
    for name in ["base", "candidate"] {
        run(
            root,
            &["package", "export", name, "--out", &format!("{name}.owhmi")],
            0,
        );
    }
}

fn init_target(root: &Path, dir: &str, bytes: &str) {
    run(
        root,
        &[
            "target",
            "init",
            dir,
            "--name",
            "Bench",
            "--capacity-bytes",
            bytes,
        ],
        0,
    );
}

fn install(root: &Path, package: &str) -> Value {
    let check = run(root, &["target", "preflight", "bench", package], 0);
    run(
        root,
        &[
            "target",
            "install",
            "bench",
            package,
            "--reviewed",
            check["review_id"].as_str().unwrap(),
        ],
        0,
    )
}

#[test]
fn deterministic_package_round_trip() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    packages(root);
    let revision = run(root, &["project", "validate", "base"], 0)["revision"].clone();
    fs::create_dir(root.join("base/.git")).unwrap();
    fs::write(root.join("base/.git/config"), "private-token").unwrap();
    run(
        root,
        &["package", "export", "base", "--out", "again.owhmi"],
        0,
    );
    assert_eq!(
        fs::read(root.join("base.owhmi")).unwrap(),
        fs::read(root.join("again.owhmi")).unwrap()
    );
    let manifest = run(root, &["package", "inspect", "base.owhmi"], 0);
    assert_eq!(manifest["revision"], revision);
    assert_eq!(manifest["simulation"], true);
    assert_eq!(manifest["resources"].as_array().unwrap().len(), 10);
    let import = ["package", "import", "base.owhmi", "--out", "restored"];
    run(root, &import, 0);
    assert_eq!(run(root, &import, 2)["code"], "destination");
    assert_eq!(
        run(root, &["project", "validate", "restored"], 0)["revision"],
        revision
    );
    assert!(!root.join("restored/.git").exists());
}

#[test]
fn target_rehearsal_requires_fresh_review_and_preserves_previous() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    packages(root);
    init_target(root, "bench", "4000000");
    let original = install(root, "base.owhmi");
    assert_eq!(
        run(root, &["target", "preflight", "bench", "--rollback"], 2)["code"],
        "no_previous"
    );
    let plan = run(
        root,
        &["target", "preflight", "bench", "candidate.owhmi"],
        0,
    );
    assert_eq!(
        plan["diff"]["changes"]["signals"]["added"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    let current = install(root, "candidate.owhmi");
    assert_eq!(current["previous_revision"], original["revision"]);
    assert_eq!(
        run(root, &["target", "preview", "bench"], 0)["revision"],
        current["revision"]
    );
    let rollback = run(root, &["target", "preflight", "bench", "--rollback"], 0);
    let undo = [
        "target",
        "rollback",
        "bench",
        "--reviewed",
        rollback["review_id"].as_str().unwrap(),
    ];
    let restored = run(root, &undo, 0);
    assert_eq!(restored["revision"], original["revision"]);
    assert_eq!(restored["previous_revision"], current["revision"]);
    assert_eq!(restored["generation"], 3);
    assert_eq!(run(root, &undo, 2)["code"], "stale_review");
    assert_eq!(
        run(
            root,
            &[
                "target",
                "install",
                "bench",
                "candidate.owhmi",
                "--reviewed",
                plan["review_id"].as_str().unwrap()
            ],
            2
        )["code"],
        "stale_review"
    );
    assert_eq!(
        run(root, &["target", "status", "bench"], 0)["revision"],
        original["revision"]
    );
}

#[test]
fn damaged_packages_and_incompatible_targets_leave_state_intact() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    packages(root);
    init_target(root, "bench", "4000000");
    install(root, "base.owhmi");
    let state = fs::read(root.join("bench/state.json")).unwrap();
    let text = fs::read_to_string(root.join("candidate.owhmi")).unwrap();
    for input in [
        text.replace("views/machine.json", "../outside.json"),
        text.replace("scripts/summary.py", "scripts/other.py"),
        text.replace("Assembly Cell", "Other"),
        text[..text.len() / 2].to_string(),
        " ".repeat(1_048_577),
    ] {
        fs::write(root.join("broken.owhmi"), input).unwrap();
        run(root, &["target", "preflight", "bench", "broken.owhmi"], 2);
        run(
            root,
            &["package", "import", "broken.owhmi", "--out", "broken"],
            2,
        );
        assert!(!root.join("broken").exists());
        assert!(!root.join("outside.json").exists());
    }
    init_target(root, "small", "64");
    assert_eq!(
        run(
            root,
            &["target", "preflight", "small", "candidate.owhmi"],
            2
        )["code"],
        "capacity"
    );
    let profile = root.join("bench/profile.json");
    let mut settings: Value = serde_json::from_slice(&fs::read(&profile).unwrap()).unwrap();
    settings["allow_changes"] = serde_json::json!(false);
    fs::write(&profile, settings.to_string()).unwrap();
    assert_eq!(
        run(
            root,
            &["target", "preflight", "bench", "candidate.owhmi"],
            2
        )["code"],
        "denied"
    );
    settings["allow_changes"] = serde_json::json!(true);
    settings["component_version"] = serde_json::json!("other");
    fs::write(&profile, settings.to_string()).unwrap();
    assert_eq!(
        run(
            root,
            &["target", "preflight", "bench", "candidate.owhmi"],
            2
        )["code"],
        "incompatible"
    );
    assert_eq!(fs::read(root.join("bench/state.json")).unwrap(), state);
}

#[test]
fn locked_target_rejects_competing_updates_and_verifies_the_selected_revision() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    packages(root);
    assert_eq!(
        fs::read(root.join("base.owhmi")).unwrap().as_slice(),
        include_bytes!("../../../examples/authoring/assembly.owhmi")
    );
    init_target(root, "bench", "4000000");
    let original = install(root, "base.owhmi");
    let check = run(
        root,
        &["target", "preflight", "bench", "candidate.owhmi"],
        0,
    );
    let command = [
        "target",
        "install",
        "bench",
        "candidate.owhmi",
        "--reviewed",
        check["review_id"].as_str().unwrap(),
    ];
    let lock = fs::File::open(root.join("bench/profile.json")).unwrap();
    lock.try_lock().unwrap();
    assert_eq!(run(root, &command, 2)["code"], "busy");
    drop(lock);
    fs::write(root.join("bench/.interrupted"), "truncated").unwrap();
    let verify = [
        "target",
        "verify",
        "bench",
        "--revision",
        original["revision"].as_str().unwrap(),
    ];
    assert_eq!(run(root, &verify, 0)["verified"], true);
    run(root, &command, 0);
    assert_eq!(run(root, &verify, 2)["code"], "revision_mismatch");
    let state = fs::read(root.join("bench/state.json")).unwrap();
    let profile = root.join("bench/profile.json");
    let mut settings: Value = serde_json::from_slice(&fs::read(&profile).unwrap()).unwrap();
    settings["components"] = serde_json::json!(["MachineLayout"]);
    fs::write(&profile, settings.to_string()).unwrap();
    assert_eq!(
        run(root, &["target", "preflight", "bench", "--rollback"], 2)["code"],
        "incompatible"
    );
    assert_eq!(fs::read(root.join("bench/state.json")).unwrap(), state);
}

#[test]
fn pump_source_round_trips_through_review_and_local_rollback() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let source = include_str!("../../../examples/authoring/pump.json");
    fs::write(root.join("input.json"), source).unwrap();
    let plan = run(root, &["project", "plan", "--pump", "input.json"], 0);
    assert_eq!(plan["signals"].as_array().unwrap().len(), 10);
    assert_eq!(
        run(root, &["project", "catalog"], 0)["pump_schema"]["properties"]["pumps"]["minItems"],
        3
    );
    init_target(root, "bench", "4000000");
    for (dir, speed, package) in [("a", 80, "a.owhmi"), ("b", 70, "b.owhmi")] {
        let mut spec: Value = serde_json::from_str(source).unwrap();
        spec["speed_pct"] = speed.into();
        fs::write(root.join("input.json"), spec.to_string()).unwrap();
        let report = run(root, &["project", "init", dir, "--pump", "input.json"], 0);
        if dir == "a" {
            assert_eq!(plan, report);
        }
        let revision = &report["revision"];
        assert_eq!(
            &run(root, &["project", "validate", dir], 0)["revision"],
            revision
        );
        let snapshot = run(root, &["project", "preview", dir], 0);
        assert_eq!(snapshot["pump"], spec);
        assert_eq!(snapshot["view"]["root"]["kind"], "IoMonitor");
        run(root, &["package", "export", dir, "--out", package], 0);
        assert_eq!(&install(root, package)["revision"], revision);
        assert_eq!(run(root, &["target", "preview", "bench"], 0)["pump"], spec);
    }
    let diff = run(root, &["project", "diff", "a", "b"], 0);
    assert_eq!(diff["changes"]["settings"]["after"]["speed_pct"], 70);
    let rollback = run(root, &["target", "preflight", "bench", "--rollback"], 0);
    let status = run(
        root,
        &[
            "target",
            "rollback",
            "bench",
            "--reviewed",
            rollback["review_id"].as_str().unwrap(),
        ],
        0,
    );
    assert_eq!(status["revision"], plan["revision"]);
    run(root, &["package", "import", "a.owhmi", "--out", "copy"], 0);
    fs::write(root.join("copy/views/diagnostics.json"), "{}").unwrap();
    assert_eq!(
        run(root, &["project", "validate", "copy"], 2)["code"],
        "drift"
    );
}

#[test]
fn pump_rejects_unknown_bindings_and_inconsistent_inputs_before_writing() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for (key, value) in [
        ("pressure_binding", serde_json::json!("tank/level")),
        ("pumps", serde_json::json!(["same", "same", "standby"])),
        ("speed_pct", serde_json::json!(101)),
        ("pressure_limit_kpa", serde_json::json!(0)),
        ("controller", serde_json::json!("network")),
    ] {
        let mut spec: Value =
            serde_json::from_str(include_str!("../../../examples/authoring/pump.json")).unwrap();
        spec[key] = value;
        fs::write(root.join("input.json"), spec.to_string()).unwrap();
        let error = run(
            root,
            &["project", "init", "draft", "--pump", "input.json"],
            2,
        );
        assert_eq!(error["file"], "input.json");
        assert!(error["message"].as_str().unwrap().contains(key));
        assert!(!root.join("draft").exists());
    }
}
