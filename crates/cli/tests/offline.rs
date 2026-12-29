//! Headless project contract.
use base64::{Engine, engine::general_purpose::STANDARD};
use openwebhmi_project_store::ProjectStore;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Command, Stdio},
    thread,
};
use tungstenite::{Message, accept};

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
const DRIVES: &str = include_str!("../../../examples/authoring/drives.json");

#[test]
fn impact_tracks_call_sites_and_keeps_review_evidence_on_a_miss() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::create_dir(root.join("scripts")).unwrap();
    fs::write(root.join("project.toml"), "[[tags]]\npath = 'cell/run'\n").unwrap();
    let source = r#"system.on_tag_change("cell/run", handler)
state = system.tag.read(path = 'cell/run')
system.tag.write(path="cell/run", value="private")
system.tag.read('cell/running')
system.tag.write(f'cell/{private}', False)
system.on_tag_change(tag_name, handler)
system.tag.read('cell/run' + suffix)
# system.tag.read('cell/run')
system.tag.read(
    "cell/run"
)
"#;
    let path = root.join("scripts/check.py");
    fs::write(&path, source).unwrap();
    let query = ["project", "impact", ".", "--tag", "cell/run"];
    let report = run(root, &query, 0);
    let locations = |key: &str| {
        report[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["location"].as_str().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        locations("references"),
        ["/tags/0/path", "line:1", "line:2", "line:3"]
    );
    assert_eq!(
        locations("unresolved"),
        ["/", "line:5", "line:6", "line:7", "line:9"]
    );
    assert_eq!(report["unresolved"][1]["kind"], "python_dynamic");
    assert_eq!(report["unresolved"][1]["file"], "scripts/check.py");
    assert!(!report.to_string().contains("private"));
    let revision = report["revision"].as_str().unwrap();
    let missing = run(
        root,
        &[
            "project",
            "impact",
            ".",
            "--tag",
            "cell/missing",
            "--revision",
            revision,
        ],
        2,
    );
    assert_eq!(missing["code"], "tag_missing");
    assert_eq!(missing["revision"], revision);
    assert_eq!(missing["unresolved"], report["unresolved"]);
    assert!(!missing.to_string().contains("private"));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    fs::write(path, "system.tag.read(other)\n").unwrap();
    let stale = run(
        root,
        &[
            "project",
            "impact",
            ".",
            "--tag",
            "cell/missing",
            "--revision",
            revision,
        ],
        2,
    );
    assert_eq!(stale["code"], "revision_mismatch");
    assert!(stale.get("unresolved").is_none());
}

#[test]
fn agents_can_discover_command_effects_without_a_project() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let help = run(root, &["--help"], 0);
    assert_eq!(help, run(root, &["help"], 0));
    assert_eq!(
        help["commands"],
        run(root, &["project", "catalog"], 0)["commands"]
    );
    let commands = &help["commands"];
    assert_eq!(commands["project pull"]["effect"], "gateway_pull");
    assert_eq!(commands["project changes"]["effect"], "read_only");
    assert_eq!(commands["project submit"]["effect"], "stage_draft");
    assert_eq!(commands["project reconcile"]["effect"], "gateway_read");
    assert_eq!(commands["project serve"]["effect"], "loopback_preview");
    assert_eq!(commands["project review"]["effect"], "read_only");
    assert!(
        commands["project review"]["arguments"]
            .as_str()
            .unwrap()
            .contains("--require-passed")
    );
    assert_eq!(commands["project migrate"]["effect"], "create");
    assert_eq!(commands["target install"]["effect"], "update_local_target");
    assert_eq!(commands["package export"]["effect"], "create");
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[test]
fn lost_stage_acknowledgement_can_be_checked_without_resubmitting() {
    let directory = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("ws://{}", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let views = json!([{"schema_version":1,"id":"home","title":"Original",
            "root":{"id":"root","kind":"Label","props":{"text":"Before"},"bindings":[],"children":[]}}]);
        let mut draft = Value::Null;
        for action in ["pull", "submit", "reconcile"] {
            let mut socket = accept(listener.accept().unwrap().0).unwrap();
            let mut request = |response: Option<Value>| {
                if let Some(value) = response {
                    socket.send(Message::text(value.to_string())).unwrap();
                }
                serde_json::from_str::<Value>(socket.read().unwrap().to_text().unwrap()).unwrap()
            };
            assert_eq!(request(None)["kind"], "project.load");
            let review = request(Some(json!({"kind":"project.snapshot","version":7,
                "project":{"id":"demo","schema_version":1,"scripts":[],"version":7,"views":views}})));
            assert_eq!(review["action"], "review");
            let reply = json!({"kind":"project.revision_result","request_id":review["request_id"],
                "project_id":"demo","error":null,"state":{"version":7,"generation":if draft.is_null(){2}else{3},
                "managed":false,"previous":null,"draft":draft}});
            if action == "submit" {
                let stage = request(Some(reply));
                assert_eq!(stage["action"], "stage");
                draft = stage["views"].clone();
                // Drop the connection after recording the edit, before sending its receipt.
            } else {
                socket.send(Message::text(reply.to_string())).unwrap();
                assert!(socket.read().is_err());
            }
        }
    });
    let invoke = |args: &[&str], status: i32| {
        let output = Command::new(env!("CARGO_BIN_EXE_owhmi"))
            .current_dir(directory.path())
            .env("OWHMI_GATEWAY", &endpoint)
            .env("OWHMI_TOKEN", "fixture")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(status), "{output:?}");
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    invoke(&["project", "pull", "demo", "--out", "draft.json"], 0);
    let path = directory.path().join("draft.json");
    let mut draft: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    draft["views"][0]["title"] = json!("New");
    fs::write(&path, serde_json::to_vec(&draft).unwrap()).unwrap();
    let review = run(directory.path(), &["project", "changes", "draft.json"], 0);
    let mut command = [
        "project",
        "submit",
        "draft.json",
        "--reviewed",
        review["review_id"].as_str().unwrap(),
    ];
    assert_eq!(invoke(&command, 2)["code"], "stage_unconfirmed");
    command[1] = "reconcile";
    let observation = invoke(&command, 0);
    assert_eq!(observation["status"], "draft_matches");
    assert_eq!(observation["reviewed_generation"], 2);
    assert_eq!(observation["generation"], 3);
    server.join().unwrap();
}

#[test]
fn workspace_preview_limits_gateway_connections_to_the_selected_loopback_route() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let gateway = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("ws://{}", gateway.local_addr().unwrap());
    let start = ["project", "serve", "draft", "--designer", "designer"];
    draft(root, "draft", SPEC, "--spec");
    fs::create_dir_all(root.join("designer/assets")).unwrap();
    fs::write(
        root.join("designer/index.html"),
        r#"<script src="/assets/app.js"></script>"#,
    )
    .unwrap();
    fs::write(root.join("designer/assets/app.js"), "export {};").unwrap();
    for enabled in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_owhmi"));
        // Windows needs SystemRoot to load the Winsock provider for this listener.
        command.current_dir(root).args(start);
        if enabled {
            command.args(["--preview-gateway", &endpoint]);
        }
        let mut child = command.stdout(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let ready: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(ready["ok"], true, "{ready}");
        let host = ready["url"]
            .as_str()
            .unwrap()
            .strip_prefix("http://")
            .unwrap()
            .split('/')
            .next()
            .unwrap();
        let mut socket = TcpStream::connect(host).unwrap();
        write!(
            socket,
            "GET /?preview&workspace HTTP/1.1\r\nHost: {host}\r\n\r\n"
        )
        .unwrap();
        let mut reply = String::new();
        socket.read_to_string(&mut reply).unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        let policy = reply
            .lines()
            .find(|line| line.starts_with("Content-Security-Policy:"))
            .unwrap();
        let extra = if enabled {
            format!(" {endpoint}/preview")
        } else {
            String::new()
        };
        assert!(
            policy.contains(&format!("connect-src ws://{host}{extra};")),
            "{policy}"
        );
    }
}

#[test]
fn workspace_preview_refuses_nonlocal_or_ambiguous_gateway_addresses() {
    let temp = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let endpoint = format!("ws://127.0.0.1:{port}");
    for invalid in [
        format!("ws://localhost:{port}"),
        format!("ws://192.0.2.1:{port}"),
        format!("wss://127.0.0.1:{port}"),
        format!("ws://127.0.0.1:0{port}"),
        "ws://127.0.0.1:0".to_owned(),
        "ws://127.0.0.1:65536".to_owned(),
        format!("{endpoint}/preview"),
        format!("{endpoint}?token=private"),
        format!("{endpoint} ws://example.org"),
    ] {
        let result = run(
            temp.path(),
            &[
                "project",
                "serve",
                "draft",
                "--designer",
                "designer",
                "--preview-gateway",
                &invalid,
            ],
            2,
        );
        assert_eq!(result["code"], "preview_gateway", "{result}");
        assert!(!result.to_string().contains("private"));
    }
}

#[test]
fn workspace_preview_refuses_missing_and_overlapping_roots_before_listening() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let start = ["project", "serve", "draft", "--designer", "draft"];
    assert_eq!(run(root, &start, 2)["code"], "workspace_root");
    draft(root, "draft", SPEC, "--spec");
    assert_eq!(run(root, &start, 2)["code"], "workspace_overlap");
    assert_eq!(
        run(root, &["project", "serve", "draft", "--designer", "."], 2)["code"],
        "workspace_overlap"
    );
    assert_eq!(
        run(
            root,
            &["project", "serve", "draft", "--designer", "draft/views"],
            2
        )["code"],
        "workspace_overlap"
    );
}

#[test]
fn evidence_export_requires_the_matching_draft_and_never_replaces_observations() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let generated = draft(root, "draft", BRIEF, "--requirements");
    let mut export = [
        "project",
        "evidence",
        "draft",
        "--requirements",
        "input.json",
        "--out",
        "checks.json",
    ];
    let report = run(root, &export, 0);
    assert_eq!(
        report["requirements_revision"],
        generated["requirements_revision"]
    );
    assert_eq!(report["revision"], generated["revision"]);
    let checks = root.join("checks.json");
    let template: Value = serde_json::from_slice(&fs::read(&checks).unwrap()).unwrap();
    assert_eq!(template, generated["evidence_template"]);
    let review = run(
        root,
        &[
            "project",
            "review",
            "draft",
            "--requirements",
            "input.json",
            "--evidence",
            "checks.json",
        ],
        0,
    );
    assert_eq!(review["outcome"], "incomplete");
    fs::write(&checks, "saved observations").unwrap();
    assert_eq!(run(root, &export, 2)["code"], "destination");
    assert_eq!(fs::read_to_string(&checks).unwrap(), "saved observations");
    export[6] = "draft/checks.json";
    assert_eq!(run(root, &export, 2)["code"], "destination");
    export[6] = "unrelated.json";
    fs::write(
        root.join("input.json"),
        BRIEF.replace("Feed motor", "Another motor"),
    )
    .unwrap();
    assert_eq!(run(root, &export, 2)["code"], "revision_mismatch");
    assert!(!root.join("unrelated.json").exists());
}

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
    let mut strict = args.to_vec();
    strict.push("--require-passed");
    let mut mapped = args.to_vec();
    mapped.push("--require-mapped");
    let mut both = strict.clone();
    both.push("--require-mapped");
    fs::write(root.join("results.json"), evidence.to_string()).unwrap();
    assert_eq!(run(root, &args, 0)["outcome"], "incomplete");
    let blocked = run(root, &both, 2);
    assert_eq!(blocked["code"], "review_blocked");
    assert_eq!(blocked["outcome"], "incomplete");
    assert_eq!(
        blocked["blockers"],
        serde_json::json!(["incomplete", "unmapped_devices"])
    );
    assert_eq!(blocked["revision"], report["revision"]);
    assert_eq!(blocked["ok"], false);
    for result in evidence["results"].as_array_mut().unwrap() {
        result["status"] = "passed".into();
        result["observed"] = "Matched the simulated sequence in the preview".into();
    }
    fs::write(root.join("results.json"), evidence.to_string()).unwrap();
    let review = run(root, &args, 0);
    assert_eq!(review["outcome"], "passed");
    assert_eq!(run(root, &strict, 0), review);
    assert_eq!(
        run(root, &mapped, 2)["blockers"],
        serde_json::json!(["unmapped_devices"])
    );
    assert_eq!(review["unmapped_devices"].as_array().unwrap().len(), 7);
    evidence["results"][0]["status"] = "failed".into();
    fs::write(root.join("results.json"), evidence.to_string()).unwrap();
    assert_eq!(run(root, &args, 0)["outcome"], "failed");
    assert_eq!(
        run(root, &strict, 2)["blockers"],
        serde_json::json!(["failed"])
    );
    let mut duplicate = strict.clone();
    duplicate.push("--require-passed");
    assert_eq!(run(root, &duplicate, 2)["code"], "usage");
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
        assert_eq!(run(root, &both, 2)["code"], "evidence");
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
fn review_checks_mappings_independently_of_observations() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut brief: Value = serde_json::from_str(BRIEF).unwrap();
    let sources = brief["stations"].as_array().unwrap().iter()
        .flat_map(|station| station["equipment"].as_array().unwrap())
        .map(|device| serde_json::json!({"device_id":device["id"],"address":format!("fixture_{}",device["id"].as_str().unwrap())}))
        .collect::<Vec<_>>();
    brief["sources"] = sources.into();
    let report = draft(root, "draft", &brief.to_string(), "--requirements");
    let mut evidence = report["evidence_template"].clone();
    let mut args = vec![
        "project",
        "review",
        "draft",
        "--requirements",
        "input.json",
        "--evidence",
        "results.json",
        "--require-mapped",
    ];
    fs::write(root.join("results.json"), evidence.to_string()).unwrap();
    assert_eq!(run(root, &args, 0)["outcome"], "incomplete");
    args.push("--require-passed");
    assert_eq!(run(root, &args, 2)["code"], "review_blocked");
    for check in evidence["results"].as_array_mut().unwrap() {
        check["status"] = "passed".into();
        check["observed"] = "Synthetic test observation".into();
    }
    fs::write(root.join("results.json"), evidence.to_string()).unwrap();
    assert_eq!(run(root, &args, 0)["outcome"], "passed");
}

#[test]
fn machine_plan_predicts_the_generated_tree_without_writing_it() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("input.json"), SPEC).unwrap();
    let plan = run(root, &["project", "plan", "--spec", "input.json"], 0);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    let generated = run(
        root,
        &["project", "init", "draft", "--spec", "input.json"],
        0,
    );
    assert_eq!(plan["revision"], generated["revision"]);
    assert_eq!(
        plan["signals"],
        run(root, &["project", "inspect", "draft"], 0)["signals"]
    );
    run(
        root,
        &["package", "export", "draft", "--out", "draft.owhmi"],
        0,
    );
    let exported: Value =
        serde_json::from_slice(&fs::read(root.join("draft.owhmi")).unwrap()).unwrap();
    assert_eq!(plan["manifest"], exported["manifest"]);
    fs::write(
        root.join("input.json"),
        SPEC.replace("Fern", "MissingPalette"),
    )
    .unwrap();
    let error = run(root, &["project", "plan", "--spec", "input.json"], 2);
    assert_eq!(error["file"], "input.json");
    assert_eq!(error["code"], "spec");
}

#[test]
fn migrate_both_templates_without_changing_the_revision_or_copying_git_state() {
    for (source, flag) in [
        (SPEC, "--spec"),
        (
            include_str!("../../../examples/authoring/pump.json"),
            "--pump",
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let generated = draft(root, "original", source, flag);
        fs::create_dir_all(root.join("original/.git/hooks")).unwrap();
        fs::write(root.join("original/.git/hooks/pre-commit"), "untrusted").unwrap();
        let mut args = [
            "project",
            "migrate",
            "original",
            "--to",
            "workspace-v1",
            "--out",
            "team",
        ];
        let result = run(root, &args, 0);
        assert_eq!(result["revision"], generated["revision"]);
        assert_eq!(result["project"], "project");
        for file in ["README.md", "AGENTS.md", ".gitignore"] {
            assert!(root.join("team").join(file).is_file());
        }
        assert!(!root.join("team/.git").exists());
        assert!(!root.join("team/project/.git").exists());
        assert_eq!(
            run(root, &["project", "preview", "original"], 0),
            run(root, &["project", "preview", "team/project"], 0)
        );
        let revision = result["revision"].as_str().unwrap();
        let mut verify = [
            "project",
            "validate",
            "team/project",
            "--revision",
            revision,
        ];
        assert_eq!(run(root, &verify, 0)["verified"], true);
        verify[4] = "old";
        let stale = run(root, &verify, 2);
        assert_eq!(stale["code"], "revision_mismatch");
        assert_eq!(stale["revision"], revision);
        assert_eq!(run(root, &args, 2)["code"], "destination");
        args[6] = "original/team";
        assert_eq!(run(root, &args, 2)["code"], "destination");
        assert!(!root.join("original/team").exists());
        args[6] = "broken";
        fs::write(root.join("original/mapping.json"), "[]").unwrap();
        assert_eq!(run(root, &args, 2)["code"], "drift");
        assert!(!root.join("broken").exists());
    }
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
        for (flag, input) in [
            ("--requirements", "brief.json".to_owned()),
            ("--spec", format!("{dest}/machine.spec.json")),
        ] {
            assert_eq!(run(root, &["project", "preview", flag, &input], 0), preview);
        }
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
fn vfd_instances_keep_their_bindings_when_reordered_or_cloned() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let generate = |name: &str, source: &Value| {
        fs::write(root.join("drives.json"), source.to_string()).unwrap();
        run(root, &["project", "init", name, "--spec", "drives.json"], 0);
        run(root, &["project", "validate", name], 0);
        run(root, &["project", "preview", name], 0)
    };
    let mut source: Value = serde_json::from_str(DRIVES).unwrap();
    let original = generate("drives", &source);
    assert_eq!(original["simulation"], true);
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../examples/authoring/drives.preview.json"
    ))
    .unwrap();
    assert_eq!(original, fixture);
    assert_eq!(original, generate("regenerated", &source));
    let catalog = run(root, &["project", "catalog"], 0);
    for schema in ["machine_schema", "requirements_schema"] {
        let kinds = &catalog[schema]["properties"]["stations"]["items"]["properties"]["equipment"]
            ["items"]["properties"]["kind"]["enum"];
        assert!(kinds.as_array().unwrap().contains(&json!("vfd")));
    }
    let page = &original["view"]["root"]["children"][2];
    assert_eq!(page["id"], "page-convey");
    let cards = &page["children"];
    let signals = &original["signals"];
    assert_eq!(signals.as_array().unwrap().len(), 2);
    assert_eq!(cards.as_array().unwrap().len(), 2);
    let binding = |prop: &str, path: String| json!({"prop":prop, "source":{"kind":"tag", "path":format!("cell/{path}")}});
    for (index, id) in ["feed", "discharge"].into_iter().enumerate() {
        let card = &cards[index];
        let tag = format!("HMI_{id}_Running");
        assert_eq!(
            signals[index],
            json!({
                "station":"convey", "kind":"vfd", "path":format!("cell/device/{id}"),
                "suggested_tag":tag, "data_type":"BOOL", "access":"read"
            })
        );
        assert_eq!(card["id"], format!("device-{id}"));
        assert_eq!(card["kind"], "DeviceCard");
        assert_eq!(card["props"]["simulationTag"], tag);
        assert_eq!(
            card["bindings"],
            json!([
                binding("healthy", format!("device/{id}")),
                binding("hz", format!("{id}/hz"))
            ])
        );
        let commands = card["children"].as_array().unwrap();
        assert_eq!(commands.len(), 4);
        for (command, direction) in commands.iter().zip(["on", "off", "low", "high"]) {
            let action = format!("device.{id}.{direction}");
            assert_eq!(command["id"], action);
            assert_eq!(command["kind"], "MachineCommand");
            assert_eq!(command["props"]["action"], format!("simulation.{action}"));
            assert_eq!(
                command["bindings"],
                json!([
                    binding("permitted", format!("{action}/allowed")),
                    binding("actual", format!("{action}/active"))
                ])
            );
        }
    }
    source["stations"][0]["equipment"]
        .as_array_mut()
        .unwrap()
        .reverse();
    let reversed = generate("reversed", &source);
    assert_ne!(original["revision"], reversed["revision"]);
    assert_eq!(reversed["signals"], json!([signals[1], signals[0]]));
    assert_eq!(
        reversed["view"]["root"]["children"][2]["children"],
        json!([cards[1], cards[0]])
    );
    source["stations"][0]["equipment"]
        .as_array_mut()
        .unwrap()
        .pop();
    let single = generate("single", &source);
    assert_eq!(single["signals"], json!([signals[1]]));
    assert_eq!(
        single["view"]["root"]["children"][2]["children"],
        json!([cards[1]])
    );
    assert_eq!(run(root, &["project", "preview", "drives"], 0), original);
    let project = ProjectStore::open(root).unwrap().load("drives").unwrap();
    assert!(project.drivers.is_empty() && project.scripts.iter().all(|script| !script.enabled));
}

#[test]
fn vfd_invalid_identity_or_feedback_is_rejected_before_creation() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for (field, value, diagnostic) in [
        ("id", "feed", "duplicate id"),
        ("feedback_tag", "hmi_FEED_running", "feedback tag"),
        ("feedback_tag", "Discharge[0].Running", "feedback tag"),
    ] {
        let mut source: Value = serde_json::from_str(DRIVES).unwrap();
        source["stations"][0]["equipment"][1][field] = value.into();
        fs::write(root.join("drives.json"), source.to_string()).unwrap();
        let error = run(
            root,
            &["project", "init", "invalid", "--spec", "drives.json"],
            2,
        );
        assert_eq!(error["code"], "spec");
        assert!(
            error["message"].as_str().unwrap().contains(diagnostic),
            "{error}"
        );
        assert!(!root.join("invalid").exists());
    }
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

const MERGE: [&str; 7] = [
    "project", "merge", "base", "current", "agent", "--out", "merged",
];

fn draft(root: &Path, directory: &str, source: &str, flag: &str) -> Value {
    fs::write(root.join("input.json"), source).unwrap();
    run(root, &["project", "init", directory, flag, "input.json"], 0)
}

#[test]
fn merge_matches_ids_across_reordering_and_reviews_against_current() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let base = draft(root, "base", SPEC, "--spec");
    let mut manual: Value = serde_json::from_str(SPEC).unwrap();
    manual["stations"][0]["equipment"]
        .as_array_mut()
        .unwrap()
        .reverse();
    manual["stations"][0]["equipment"][3]["feedback_tag"] = "FeedRunning".into();
    let current = draft(root, "current", &manual.to_string(), "--spec");
    let agent = draft(
        root,
        "agent",
        &SPEC.replace("Feed motor", "Infeed motor"),
        "--spec",
    );
    let result = run(root, &MERGE, 0);
    assert_eq!(result["ancestor_revision"], base["revision"]);
    assert_eq!(result["proposed_revision"], agent["revision"]);
    assert_eq!(result["base_revision"], current["revision"]);
    let review = run(root, &["project", "diff", "current", "merged"], 0);
    assert_eq!(result["review_id"], review["review_id"]);
    let merged = run(root, &["project", "inspect", "merged"], 0);
    let feed = &merged["machine"]["stations"][0]["equipment"][3];
    assert_eq!(feed["id"], "feed");
    assert_eq!(feed["label"], "Infeed motor");
    assert_eq!(feed["feedback_tag"], "FeedRunning");
    assert_eq!(run(root, &MERGE, 2)["code"], "destination");
    let mut nested = MERGE;
    nested[6] = "current/merged";
    assert_eq!(run(root, &nested, 2)["code"], "destination");
    assert!(!root.join("current/merged").exists());
    let reviewed = result["review_id"].as_str().unwrap();
    let mut apply = [
        "project",
        "apply",
        "base",
        "merged",
        "--reviewed",
        reviewed,
        "--out",
        "accepted",
    ];
    assert_eq!(run(root, &apply, 2)["code"], "stale_review");
    apply[2] = "current";
    assert_eq!(run(root, &apply, 0)["revision"], merged["revision"]);
}

#[test]
fn merge_preserves_overlapping_edits_and_rejects_deletion_against_rename() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let base = draft(root, "base", SPEC, "--spec");
    let current = draft(
        root,
        "current",
        &SPEC.replace("Feed motor", "Operator feed"),
        "--spec",
    );
    let agent = draft(
        root,
        "agent",
        &SPEC.replace("Feed motor", "Agent feed"),
        "--spec",
    );
    let conflict = run(root, &MERGE, 2);
    assert_eq!(conflict["code"], "conflict");
    assert_eq!(conflict["ancestor_revision"], base["revision"]);
    assert_eq!(conflict["base_revision"], current["revision"]);
    assert_eq!(conflict["proposed_revision"], agent["revision"]);
    assert_eq!(
        conflict["conflicts"][0],
        "/stations/load/equipment/feed/label"
    );
    let mut removed: Value = serde_json::from_str(SPEC).unwrap();
    removed["stations"][0]["equipment"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    draft(root, "removed", &removed.to_string(), "--spec");
    let mut args = MERGE;
    args[4] = "removed";
    assert_eq!(
        run(root, &args, 2)["conflicts"][0],
        "/stations/load/equipment/feed"
    );
    let mut reordered: Value = serde_json::from_str(SPEC).unwrap();
    reordered["stations"][0]["equipment"]
        .as_array_mut()
        .unwrap()
        .reverse();
    draft(root, "reordered", &reordered.to_string(), "--spec");
    args[3] = "reordered";
    assert_eq!(
        run(root, &args, 2)["conflicts"][0],
        "/stations/load/equipment/@order"
    );
    // Each name is valid separately, but a merged project would have duplicate pages.
    draft(
        root,
        "left",
        &SPEC.replace("Loading", "Conveyors"),
        "--spec",
    );
    draft(
        root,
        "right",
        &SPEC.replace("Inspection", "Conveyors"),
        "--spec",
    );
    args[3] = "left";
    args[4] = "right";
    assert_eq!(run(root, &args, 2)["code"], "spec");
    assert!(!root.join("merged").exists());
    for (dir, before) in [("base", base), ("current", current), ("agent", agent)] {
        assert_eq!(run(root, &["project", "validate", dir], 0), before);
    }
}

#[test]
fn merge_pump_fields_and_reject_partial_sources() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let pump = include_str!("../../../examples/authoring/pump.json");
    draft(root, "base", pump, "--pump");
    draft(root, "current", &pump.replace("Intake", "Inlet"), "--pump");
    draft(root, "agent", &pump.replace("420", "440"), "--pump");
    run(root, &MERGE, 0);
    let merged = run(root, &["project", "inspect", "merged"], 0);
    assert_eq!(merged["pump"]["tanks"][0], "Inlet");
    assert_eq!(merged["pump"]["pressure_limit_kpa"], 440);
    fs::write(root.join("agent/pump.spec.json"), "<<<<<<< HEAD").unwrap();
    let mut args = MERGE;
    args[6] = "invalid";
    assert_eq!(run(root, &args, 2)["code"], "spec");
    assert!(!root.join("invalid").exists());
}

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
fn pressure_badge_inspection_checks_the_installed_files_without_running_code() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packages/component-library/src/extensions/pressure-badge");
    for file in ["manifest.json", "identity.json", "PressureBadge.tsx"] {
        fs::copy(source.join(file), root.join(file)).unwrap();
    }
    let inspect = |status| run(root, &["component", "inspect", "."], status);
    assert_eq!(inspect(2)["file"], "styles.css");
    fs::copy(source.join("styles.css"), root.join("styles.css")).unwrap();
    assert_eq!(inspect(0)["verified_source"], true);
    let manifest = fs::read_to_string(root.join("manifest.json")).unwrap();
    for key in [
        "engine_version",
        "renderer_version",
        "unexpected",
        "assets",
        "version",
    ] {
        let mut edited: Value = serde_json::from_str(&manifest).unwrap();
        edited[key] = "other".into();
        fs::write(root.join("manifest.json"), edited.to_string()).unwrap();
        assert_eq!(inspect(2)["code"], "component_incompatible");
    }
    fs::write(root.join("manifest.json"), manifest).unwrap();
    fs::write(root.join("PressureBadge.tsx"), "throw Error('unreviewed')").unwrap();
    assert_eq!(inspect(2)["code"], "component_incompatible");
}

#[test]
fn pressure_badge_requires_exact_package_and_target_identity() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let source = include_str!("../../../examples/authoring/pressure-badge.json");
    fs::write(root.join("input.json"), source).unwrap();
    let plan = run(
        root,
        &["project", "init", "station", "--pump", "input.json"],
        0,
    );
    let snapshot = run(root, &["project", "preview", "station"], 0);
    let badge = &snapshot["view"]["root"]["children"][0];
    assert_eq!(badge["kind"], "PressureBadge");
    assert_eq!(badge["bindings"][0]["source"]["path"], "header/pressure");
    let catalog = run(root, &["project", "catalog"], 0);
    let identity = &catalog["extensions"]["PressureBadge"]["identity"];
    assert_eq!(identity["version"], "1.0.0");
    assert_eq!(identity["artifact_sha256"].as_str().unwrap().len(), 43);
    let exported = run(
        root,
        &["package", "export", "station", "--out", "badge.owhmi"],
        0,
    );
    let bytes = fs::read_to_string(root.join("badge.owhmi")).unwrap();
    assert_eq!(
        bytes,
        include_str!("../../../examples/authoring/pressure-badge.owhmi")
    );
    let mut damaged: Value = serde_json::from_str(&bytes).unwrap();
    damaged["manifest"]["requirements"]["extensions"]["PressureBadge"]["artifact_sha256"] =
        "wrong".into();
    fs::write(root.join("damaged.owhmi"), damaged.to_string()).unwrap();
    assert_eq!(
        run(
            root,
            &["package", "import", "damaged.owhmi", "--out", "rejected"],
            2
        )["code"],
        "component_incompatible"
    );
    assert!(!root.join("rejected").exists());
    assert_eq!(
        &exported["requirements"]["extensions"]["PressureBadge"],
        identity
    );
    let imported = run(
        root,
        &["package", "import", "badge.owhmi", "--out", "copy"],
        0,
    );
    assert_eq!(imported["revision"], plan["revision"]);
    init_target(root, "bench", "4000000");
    let profile_path = root.join("bench/profile.json");
    let original = fs::read(&profile_path).unwrap();
    let mut profile: Value = serde_json::from_slice(&original).unwrap();
    for incompatible in [
        serde_json::json!({}),
        serde_json::json!({"PressureBadge":{"version":"0.1.0"}}),
    ] {
        profile["extensions"] = incompatible;
        fs::write(&profile_path, profile.to_string()).unwrap();
        assert_eq!(
            run(root, &["target", "preflight", "bench", "badge.owhmi"], 2)["code"],
            "incompatible"
        );
    }
    fs::write(&profile_path, original).unwrap();
    assert_eq!(install(root, "badge.owhmi")["revision"], plan["revision"]);
    assert_eq!(
        run(root, &["target", "preview", "bench"], 0)["extensions"],
        snapshot["extensions"]
    );
    profile.as_object_mut().unwrap().remove("extensions");
    fs::write(&profile_path, profile.to_string()).unwrap();
    assert_eq!(
        run(root, &["target", "preview", "bench"], 2)["code"],
        "incompatible"
    );
    for bad in [
        serde_json::json!({"label":"Pressure"}),
        serde_json::json!({"label":"Pressure","version":"2.0.0"}),
        serde_json::json!({"label":"Pressure","version":"1.0.0","onclick":"untrusted"}),
    ] {
        let mut spec: Value = serde_json::from_str(source).unwrap();
        spec["pressure_badge"] = bad;
        fs::write(root.join("input.json"), spec.to_string()).unwrap();
        run(root, &["project", "plan", "--pump", "input.json"], 2);
    }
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
fn stale_pressure_binding_replay_checks_the_reviewed_candidate_without_activation() {
    const BASE: &str = "RBwH1uXno-A6e9IT1R4gtNc1BT-y_Nj6EZQJDznKXxw";
    const CANDIDATE: &str = "vrG2utgxKj56ZrqceIRV5k9VtbLknFQPoPCp24H2NSw";
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let stale = include_str!("../../../examples/diagnostic-replay/stale-pump.json");
    fs::write(root.join("stale.json"), stale).unwrap();
    let failure = run(root, &["project", "plan", "--pump", "stale.json"], 2);
    assert_eq!(failure["code"], "binding");
    assert_eq!(failure["file"], "stale.json");
    assert!(failure.get("revision").is_none());
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);

    let fixed = stale.replace("header/pressure_legacy", "header/pressure");
    fs::write(root.join("fixed.json"), fixed).unwrap();
    fs::write(
        root.join("base.json"),
        include_str!("../../../examples/authoring/pump.json"),
    )
    .unwrap();
    for (dir, source, revision) in [
        ("base", "base.json", BASE),
        ("candidate", "fixed.json", CANDIDATE),
    ] {
        let prepared = run(root, &["project", "init", dir, "--pump", source], 0);
        assert_eq!(prepared["revision"], revision);
    }

    let snapshot = || {
        ["base", "candidate"].map(|dir| {
            let project = root.join(dir);
            assert_eq!(fs::read_dir(&project).unwrap().count(), 4);
            assert_eq!(fs::read_dir(project.join("views")).unwrap().count(), 1);
            [
                "pump.spec.json",
                "AGENTS.md",
                "mapping.json",
                "views/diagnostics.json",
            ]
            .map(|file| fs::read(project.join(file)).unwrap())
        })
    };
    let original = snapshot();
    let mismatch = run(
        root,
        &["project", "validate", "candidate", "--revision", BASE],
        2,
    );
    assert_eq!(mismatch["code"], "revision_mismatch");
    let recovery = run(
        root,
        &["project", "validate", "candidate", "--revision", CANDIDATE],
        0,
    );
    assert_eq!(recovery["revision"], CANDIDATE);
    let diff = run(root, &["project", "diff", "base", "candidate"], 0);
    assert_eq!(diff["changed_files"], json!(["pump.spec.json"]));
    let preview = run(root, &["project", "preview", "candidate"], 0);
    assert_eq!(preview["revision"], CANDIDATE);
    assert_eq!(preview["simulation"], true);
    assert_eq!(
        preview["view"]["root"]["props"]["tagPaths"][2],
        "header/pressure"
    );
    assert_eq!(preview["signals"][2]["access"], "simulation");
    assert_eq!(snapshot(), original);
    assert_eq!(fs::read_to_string(root.join("stale.json")).unwrap(), stale);
    assert_eq!(fs::read_dir(root).unwrap().count(), 5);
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
