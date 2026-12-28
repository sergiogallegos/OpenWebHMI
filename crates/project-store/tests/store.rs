#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::sync::{Arc, Barrier};

use openwebhmi_project_store::{
    ArtifactKind, Binding, BindingSource, ChangeAction, Component, ProjectStore, RevisionAction,
    View,
};
use serde_json::json;
use tempfile::tempdir;
use tokio::task;
use tokio::time::{Duration, timeout};

#[test]
fn guarded_screen_save_preserves_unknown_source_fields() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    let base = sample_view();
    let kind = ArtifactKind::View {
        id: base.id.clone(),
    };
    let mut original = json!(&base);
    original["root"]["extension"] = json!({"line":"alpha"});
    store
        .save_artifact("demo", kind.clone(), original.clone())
        .unwrap();
    let mut next = base.clone();
    next.title = "Edited".into();
    assert!(
        store
            .save_view_with_receipt("demo", Some(&base), &next, |_| {})
            .is_err()
    );
    assert_eq!(store.read_artifact("demo", kind).unwrap(), Some(original));
}

#[test]
fn save_list_load_and_read_artifacts() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();

    store
        .save_artifact(
            "demo",
            ArtifactKind::ProjectMeta,
            json!({
                "schema_version": 1,
                "name": "Demo",
                "drivers": [{
                    "id": "rockwell-1",
                    "type": "rockwell",
                    "config": { "host": "127.0.0.1", "slot": 0 }
                }]
            }),
        )
        .unwrap();
    store
        .save_artifact(
            "demo",
            ArtifactKind::Tags,
            json!([
                {
                    "path": "rockwell-1/Pressure",
                    "driver": "rockwell-1",
                    "address": "Pressure",
                    "history": { "rate_ms": 500, "deadband": 0.1 }
                }
            ]),
        )
        .unwrap();
    store
        .save_artifact(
            "demo",
            ArtifactKind::View { id: "home".into() },
            serde_json::to_value(sample_view()).unwrap(),
        )
        .unwrap();
    store
        .save_artifact(
            "demo",
            ArtifactKind::Alarms,
            json!([
                {
                    "id": "pressure-high",
                    "label": "High pressure",
                    "priority": 2,
                    "tag_path": "rockwell-1/Pressure",
                    "condition": { "kind": "high_limit", "threshold": 200.0 },
                    "message": "Pressure high: {value}",
                    "enabled": true,
                    "require_ack": true
                }
            ]),
        )
        .unwrap();

    assert_eq!(store.list().unwrap()[0].id, "demo");
    let project = store.load("demo").unwrap();
    assert_eq!(project.version, 4);
    assert_eq!(project.tags.len(), 1);
    assert_eq!(project.tags[0].history.as_ref().unwrap().rate_ms, Some(500));
    assert_eq!(project.alarms[0].id, "pressure-high");
    assert_eq!(project.views[0].id, "home");
    assert!(
        store
            .read_artifact("demo", ArtifactKind::View { id: "home".into() })
            .unwrap()
            .is_some()
    );
}

#[test]
fn invalid_project_identifiers_are_rejected() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    for id in [".hidden", "two.parts", "two words", &"p".repeat(129), ""] {
        let error = store
            .read_artifact(id, ArtifactKind::ProjectMeta)
            .unwrap_err();
        assert!(error.to_string().contains("invalid project identifier"));
    }
    assert!(store.list().unwrap().is_empty());
}

#[test]
fn invalid_artifact_identifiers_are_rejected_before_creating_layout() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    for kind in [
        ArtifactKind::View {
            id: ".hidden".into(),
        },
        ArtifactKind::Script {
            id: "two.parts".into(),
        },
        ArtifactKind::ScriptSource {
            id: "two words".into(),
        },
    ] {
        let error = store.save_artifact("demo", kind, json!({})).unwrap_err();
        assert!(error.to_string().contains("invalid artifact identifier"));
        assert!(!dir.path().join("demo").exists());
    }
}

#[test]
fn load_rejects_invalid_script_configuration_paths() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    store
        .save_artifact("demo", ArtifactKind::ProjectMeta, meta_body())
        .unwrap();

    let source_path = dir.path().join("demo/scripts/local.py");
    for path in [source_path, "nested/../local.py".into()] {
        let config = json!({ "id": "local", "path": path, "enabled": true, "triggers": [] });
        std::fs::write(
            dir.path().join("demo/scripts/local.json"),
            config.to_string(),
        )
        .unwrap();

        let error = store.load("demo").unwrap_err();
        assert!(error.to_string().contains("invalid script path"));
    }
}

#[test]
fn script_source_artifact_round_trips_as_raw_python() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    store
        .save_artifact("demo", ArtifactKind::ProjectMeta, meta_body())
        .unwrap();
    store
        .save_artifact(
            "demo",
            ArtifactKind::Tags,
            json!([{ "path": "rockwell-1/Pressure", "driver": "rockwell-1", "address": "Pressure" }]),
        )
        .unwrap();
    store
        .save_artifact(
            "demo",
            ArtifactKind::Script {
                id: "derived-setpoint".into(),
            },
            json!({
                "id": "derived-setpoint",
                "path": "derived_setpoint.py",
                "enabled": true,
                "triggers": [{ "kind": "on_tag_change", "path": "rockwell-1/Pressure" }]
            }),
        )
        .unwrap();

    let source = "import system\n\nsystem.util.log('saved')\n";
    store
        .save_artifact(
            "demo",
            ArtifactKind::ScriptSource {
                id: "derived-setpoint".into(),
            },
            json!({ "source": source }),
        )
        .unwrap();

    let path = dir.path().join("demo/scripts/derived_setpoint.py");
    assert_eq!(std::fs::read_to_string(path).unwrap(), source);
    assert_eq!(
        store
            .read_artifact(
                "demo",
                ArtifactKind::ScriptSource {
                    id: "derived-setpoint".into(),
                },
            )
            .unwrap()
            .unwrap(),
        json!({ "source": source })
    );
    let kind = ArtifactKind::ScriptSource {
        id: "derived-setpoint".into(),
    };
    let guarded = |next: &str| {
        store.save_artifact(
            "demo",
            kind.clone(),
            json!({"base_source":source,"next_source":next}),
        )
    };
    let agent = "# agent\r\npass\r\n";
    let version = guarded(agent).unwrap();
    assert!(
        guarded("# local")
            .unwrap_err()
            .to_string()
            .contains("changed")
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("demo/scripts/derived_setpoint.py")).unwrap(),
        agent
    );
    assert!(
        store
            .save_artifact(
                "demo",
                kind.clone(),
                json!({"base_source":source,"source":"bypass"})
            )
            .is_err()
    );
    assert_eq!(
        store
            .save_artifact(
                "demo",
                kind,
                json!({"base_source":agent,"next_source":"# merged"})
            )
            .unwrap(),
        version + 1
    );
}

#[test]
fn versions_increment_on_each_save() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();

    let v1 = store
        .save_artifact("p", ArtifactKind::ProjectMeta, meta_body())
        .unwrap();
    let v2 = store
        .save_artifact("p", ArtifactKind::Tags, json!([]))
        .unwrap();

    assert_eq!((v1, v2), (1, 2));
}

#[tokio::test]
async fn broadcasts_project_changes() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    let mut rx = store.subscribe_changes(Some("p"));

    let version = store
        .save_artifact("p", ArtifactKind::ProjectMeta, meta_body())
        .unwrap();
    let change = timeout(Duration::from_millis(100), rx.recv())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(change.project_id, "p");
    assert_eq!(change.version, version);
    assert_eq!(change.action, ChangeAction::Created);
}

#[tokio::test]
async fn concurrent_saves_do_not_lose_version_updates() {
    let dir = tempdir().unwrap();
    let store = Arc::new(ProjectStore::open(dir.path()).unwrap());

    let a = {
        let store = Arc::clone(&store);
        task::spawn_blocking(move || {
            store.save_artifact("p", ArtifactKind::ProjectMeta, meta_body())
        })
    };
    let b = {
        let store = Arc::clone(&store);
        task::spawn_blocking(move || store.save_artifact("p", ArtifactKind::Tags, json!([])))
    };

    a.await.unwrap().unwrap();
    b.await.unwrap().unwrap();

    assert_eq!(store.list().unwrap()[0].version, 2);
}

#[tokio::test]
async fn concurrent_saves_replace_the_same_view_without_sharing_staging_files() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    store
        .save_artifact("p", ArtifactKind::ProjectMeta, meta_body())
        .unwrap();
    let kind = ArtifactKind::View { id: "home".into() };
    store
        .save_artifact("p", kind.clone(), json!(sample_view()))
        .unwrap();
    let views = dir.path().join("p/views");
    let legacy = views.join("home.json.tmp");
    std::fs::write(&legacy, "another writer").unwrap();

    let bodies = (0..4)
        .map(|index| {
            let mut view = sample_view();
            view.title = format!("Writer {index}");
            view.root.props = json!({"payload": index.to_string().repeat(16_384)});
            json!(view)
        })
        .collect::<Vec<_>>();
    // Clones share the writer lock. Separate stores exercise competing replacements.
    let stores = (0..bodies.len())
        .map(|_| ProjectStore::open(dir.path()).unwrap())
        .collect::<Vec<_>>();
    let barrier = Arc::new(Barrier::new(bodies.len()));
    let mut writers = Vec::new();
    for (writer, body) in stores.into_iter().zip(&bodies) {
        let barrier = Arc::clone(&barrier);
        let kind = kind.clone();
        let body = body.clone();
        writers.push(task::spawn_blocking(move || {
            barrier.wait();
            writer.save_artifact("p", kind, body)
        }));
    }
    for writer in writers {
        writer.await.unwrap().unwrap();
    }
    let committed = store.read_artifact("p", kind).unwrap().unwrap();
    assert!(bodies.contains(&committed));
    let loaded = store.load("p").unwrap();
    assert_eq!(loaded.version, 2 + bodies.len() as u64);
    assert_eq!(json!(loaded.views), json!([committed]));
    assert_eq!(std::fs::read_to_string(&legacy).unwrap(), "another writer");
    std::fs::remove_file(legacy).unwrap();
    assert_eq!(std::fs::read_dir(views).unwrap().count(), 1);
}

#[test]
fn stray_tmp_file_does_not_replace_committed_artifact() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    store
        .save_artifact("p", ArtifactKind::ProjectMeta, meta_body())
        .unwrap();
    let project_path = dir.path().join("p/project.toml");
    let interrupted = [
        project_path.with_extension("toml.tmp"),
        project_path.with_file_name(".openwebhmi-4321-7.tmp"),
    ];
    for path in &interrupted {
        std::fs::write(path, "name = \"incomplete").unwrap();
    }

    assert_eq!(store.load("p").unwrap().name, "Demo");
    let mut replacement = meta_body();
    replacement["name"] = json!("Replacement");
    store
        .save_artifact("p", ArtifactKind::ProjectMeta, replacement)
        .unwrap();
    assert_eq!(store.load("p").unwrap().name, "Replacement");
    for path in interrupted {
        assert_eq!(
            std::fs::read_to_string(path).unwrap(),
            "name = \"incomplete"
        );
    }
}

#[test]
fn failed_replacement_cleans_up_only_its_own_temporary_file() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    store
        .save_artifact("p", ArtifactKind::ProjectMeta, meta_body())
        .unwrap();
    let parent = dir.path().join("p/tags");
    // Replacing a directory with a regular file fails even under elevated privileges.
    let destination = parent.join("tags.json");
    std::fs::create_dir_all(&destination).unwrap();
    let other = parent.join(".openwebhmi-4321-7.tmp");
    std::fs::write(&other, "pending").unwrap();
    assert!(
        store
            .save_artifact("p", ArtifactKind::Tags, json!([]))
            .is_err()
    );
    assert!(destination.is_dir());
    assert_eq!(std::fs::read_to_string(other).unwrap(), "pending");
    assert_eq!(std::fs::read_dir(parent).unwrap().count(), 2);
}

#[cfg(windows)]
#[test]
fn locked_artifact_preserves_committed_version_and_allows_retry_after_release() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    let version = store
        .save_artifact("p", ArtifactKind::ProjectMeta, meta_body())
        .unwrap();
    let parent = dir.path().join("p");
    let initial_entries = std::fs::read_dir(&parent).unwrap().count();
    let reader = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1 | 0x2) // FILE_SHARE_READ | FILE_SHARE_WRITE, deliberately excluding delete.
        .open(parent.join("project.toml"))
        .unwrap();
    let mut replacement = meta_body();
    replacement["name"] = json!("Replacement");
    assert!(
        store
            .save_artifact("p", ArtifactKind::ProjectMeta, replacement.clone())
            .is_err()
    );
    assert_eq!(store.load("p").unwrap().name, "Demo");
    assert_eq!(store.list().unwrap()[0].version, version);
    assert_eq!(std::fs::read_dir(&parent).unwrap().count(), initial_entries);
    drop(reader);
    let next = store
        .save_artifact("p", ArtifactKind::ProjectMeta, replacement)
        .unwrap();
    assert_eq!(next, version + 1);
    assert_eq!(store.load("p").unwrap().name, "Replacement");
    assert_eq!(std::fs::read_dir(parent).unwrap().count(), initial_entries);
}

#[test]
fn validation_rejects_schema_and_tag_prefix_errors() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    store
        .save_artifact(
            "p",
            ArtifactKind::ProjectMeta,
            json!({
                "schema_version": 2,
                "name": "Bad",
                "drivers": []
            }),
        )
        .unwrap();
    assert!(store.load("p").is_err());

    store
        .save_artifact("p", ArtifactKind::ProjectMeta, meta_body())
        .unwrap();
    store
        .save_artifact(
            "p",
            ArtifactKind::Tags,
            json!([{ "path": "wrong/Tag", "driver": "rockwell-1", "address": "Tag" }]),
        )
        .unwrap();
    assert!(store.load("p").is_err());
}

fn meta_body() -> serde_json::Value {
    json!({
        "schema_version": 1,
        "name": "Demo",
        "drivers": [{
            "id": "rockwell-1",
            "type": "rockwell",
            "config": { "host": "127.0.0.1", "slot": 0 }
        }]
    })
}

fn sample_view() -> View {
    View {
        id: "home".to_string(),
        title: "Home".to_string(),
        allowed_roles: None,
        schema_version: 1,
        root: Component {
            id: "root".to_string(),
            kind: "Container".to_string(),
            props: json!({ "direction": "column" }),
            bindings: Vec::new(),
            children: vec![Component {
                id: "value".to_string(),
                kind: "ValueDisplay".to_string(),
                props: json!({ "format": "number" }),
                bindings: vec![Binding {
                    prop: "value".to_string(),
                    source: BindingSource::Tag {
                        path: "rockwell-1/Pressure".to_string(),
                    },
                }],
                children: Vec::new(),
            }],
        },
    }
}

#[test]
fn draft_review_excludes_rollback_and_refuses_scripted_projects() {
    let directory = tempdir().unwrap();
    let store = ProjectStore::open(directory.path()).unwrap();
    store
        .save_artifact("demo", ArtifactKind::ProjectMeta, meta_body())
        .unwrap();
    let mut screen = sample_view();
    screen.root.children.clear();
    store
        .save_artifact(
            "demo",
            ArtifactKind::View {
                id: screen.id.clone(),
            },
            json!(screen),
        )
        .unwrap();
    let version = store.load("demo").unwrap().version;
    screen.title = "Updated".into();
    store
        .revise(
            "demo",
            "author",
            RevisionAction::Stage,
            version,
            0,
            Some(vec![screen]),
        )
        .unwrap();
    let published = store
        .revise("demo", "admin", RevisionAction::Publish, version, 1, None)
        .unwrap();
    assert!(published.previous.is_some());
    let review = |id| store.revise_draft(id, "author", RevisionAction::Review, 0, 0, None);
    let draft = review("demo").unwrap();
    assert!(draft.previous.is_none());
    assert_eq!(draft.generation, published.generation);

    store
        .save_artifact("scripted", ArtifactKind::ProjectMeta, meta_body())
        .unwrap();
    store
        .save_artifact(
            "scripted",
            ArtifactKind::Script {
                id: "sample".into(),
            },
            json!({"id":"sample","path":"sample.py","enabled":false,"triggers":[]}),
        )
        .unwrap();
    assert_eq!(store.load("scripted").unwrap().scripts.len(), 1);
    assert_eq!(
        review("scripted").unwrap_err().to_string(),
        "permission denied"
    );
}

#[test]
fn unindexed_project_migrates_and_failed_journal_commit_preserves_draft() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("legacy");
    std::fs::create_dir_all(root.join("views")).unwrap();
    std::fs::write(
        root.join("project.toml"),
        "schema_version = 1\nname = 'Bench'\ndrivers = []\n",
    )
    .unwrap();
    let mut original = sample_view();
    original.root.children.clear();
    std::fs::write(
        root.join("views/home.json"),
        serde_json::to_vec(&original).unwrap(),
    )
    .unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    let mut candidate = original.clone();
    candidate.title = "Candidate".into();
    let mut redirected = candidate.clone();
    redirected.root.props = json!({"tagPath":"other"});
    assert!(
        store
            .revise(
                "legacy",
                "author",
                RevisionAction::Stage,
                0,
                0,
                Some(vec![redirected])
            )
            .is_err()
    );
    store
        .revise(
            "legacy",
            "author",
            RevisionAction::Stage,
            0,
            0,
            Some(vec![candidate.clone()]),
        )
        .unwrap();
    let index = rusqlite::Connection::open(dir.path().join("_index.sqlite")).unwrap();
    index.execute_batch("CREATE TRIGGER fail_journal BEFORE INSERT ON view_journal_v1 BEGIN SELECT RAISE(ABORT,'simulated failure'); END;").unwrap();
    assert!(
        store
            .revise("legacy", "admin", RevisionAction::Publish, 0, 1, None)
            .is_err()
    );
    drop(store);
    let reopened = ProjectStore::open(dir.path()).unwrap();
    assert_eq!(reopened.load("legacy").unwrap().views, [original]);
    let recovered = reopened
        .revise("legacy", "admin", RevisionAction::Review, 0, 0, None)
        .unwrap();
    assert_eq!((recovered.version, recovered.generation), (0, 1));
    assert_eq!(recovered.draft, Some(vec![candidate.clone()]));
    index.execute_batch("DROP TRIGGER fail_journal").unwrap();
    reopened
        .revise("legacy", "admin", RevisionAction::Publish, 0, 1, None)
        .unwrap();
    assert_eq!(reopened.load("legacy").unwrap().views, [candidate]);
}

#[test]
fn deployment_isolated_atomic_and_recoverable() {
    let dir = tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    store.save_artifact("demo", ArtifactKind::ProjectMeta, json!({
        "schema_version":1,"name":"Demo","drivers":[{"id":"rockwell-1","type":"rockwell","config":{"slot":0}}],
        "tags":[{"path":"rockwell-1/Pressure","driver":"rockwell-1","address":"Pressure"}]
    })).unwrap();
    store
        .save_artifact(
            "demo",
            ArtifactKind::View { id: "home".into() },
            json!(sample_view()),
        )
        .unwrap();
    store.save_artifact("demo", ArtifactKind::Alarms,json!([{
        "id":"high","label":"High","tag_path":"rockwell-1/Pressure","priority":2,
        "condition":{"kind":"high_limit","threshold":420},"message":"High","enabled":true,"require_ack":false
    }])).unwrap();
    let before = store.load("demo").unwrap();
    let version = before.version;
    let mut candidate = json!({"schema_version":1,"project_id":"demo","tags":before.tags,"alarms":before.alarms,"views":before.views});
    candidate["views"][0]["title"] = json!("Inspection");
    candidate["tags"][0]["history"] = json!({"rate_ms":250,"deadband":null});
    candidate["alarms"][0]["condition"]["threshold"] = json!(380);
    for (pointer, value) in [
        ("/project_id", json!("other")),
        ("/tags/0/address", json!("Other")),
        ("/tags", json!([])),
        ("/tags/0/history/rate_ms", json!(0)),
        ("/tags/0/history", json!({"rate_mss":500})),
        ("/alarms", json!([])),
        ("/alarms/0/enabled", json!(false)),
        ("/views/0/root/props", json!({})),
        ("/schema_version", json!(2)),
    ] {
        let mut invalid = candidate.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        assert!(
            store
                .deploy(
                    "demo",
                    "admin",
                    RevisionAction::Stage,
                    version,
                    0,
                    Some(invalid)
                )
                .is_err(),
            "{pointer}"
        );
    }
    let preview = store
        .deploy(
            "demo",
            "admin",
            RevisionAction::Review,
            version,
            0,
            Some(candidate.clone()),
        )
        .unwrap();
    assert_eq!(preview.generation, 0);
    assert!(preview.draft.is_none());
    assert!(
        store
            .deploy(
                "demo",
                "admin",
                RevisionAction::Review,
                version,
                1,
                Some(candidate.clone())
            )
            .is_err()
    );
    let staged = store
        .deploy(
            "demo",
            "admin",
            RevisionAction::Stage,
            version,
            0,
            Some(candidate),
        )
        .unwrap();
    assert_eq!(store.load("demo").unwrap(), before);
    assert!(
        store
            .revise("demo", "admin", RevisionAction::Publish, version, 1, None)
            .is_err()
    );
    assert!(
        store
            .deploy("demo", "admin", RevisionAction::Publish, version, 0, None)
            .is_err()
    );
    let index = rusqlite::Connection::open(dir.path().join("_index.sqlite")).unwrap();
    index.execute_batch("CREATE TRIGGER fail_publish BEFORE INSERT ON view_journal_v1 BEGIN SELECT RAISE(ABORT,'failed'); END;").unwrap();
    assert!(
        store
            .deploy("demo", "admin", RevisionAction::Publish, version, 1, None)
            .is_err()
    );
    assert_eq!(store.load("demo").unwrap(), before);
    index.execute_batch("DROP TRIGGER fail_publish").unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    assert_eq!(
        store
            .deploy("demo", "admin", RevisionAction::Review, 0, 0, None)
            .unwrap(),
        staged
    );
    store
        .deploy("demo", "admin", RevisionAction::Publish, version, 1, None)
        .unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    let live = store.load("demo").unwrap();
    let draft = staged.draft.unwrap();
    assert_eq!(live.views, draft.views);
    assert_eq!(live.tags, draft.tags);
    assert_eq!(live.alarms, draft.alarms);
    assert_eq!(
        store
            .read_artifact("demo", ArtifactKind::Tags)
            .unwrap()
            .unwrap(),
        json!(live.tags)
    );
    assert_eq!(
        store
            .read_artifact("demo", ArtifactKind::Alarms)
            .unwrap()
            .unwrap(),
        json!(live.alarms)
    );
    assert!(
        store
            .read_artifact("demo", ArtifactKind::ProjectMeta)
            .unwrap()
            .unwrap()
            .get("tags")
            .is_none()
    );
    assert!(
        store
            .save_artifact("demo", ArtifactKind::Tags, json!([]))
            .is_err()
    );
    store
        .deploy(
            "demo",
            "admin",
            RevisionAction::Rollback,
            version + 1,
            2,
            None,
        )
        .unwrap();
    let mut restored = store.load("demo").unwrap();
    assert_eq!(restored.version, version + 2);
    restored.version = version;
    assert_eq!(restored, before);
}

#[test]
fn prepared_release_rejects_legacy_and_revision_edits() {
    let root = tempdir().unwrap();
    let store = ProjectStore::open(root.path()).unwrap();
    store
        .save_artifact(
            "demo",
            ArtifactKind::ProjectMeta,
            json!({"schema_version":1,"name":"Demo"}),
        )
        .unwrap();
    let pinned = store.pin_release();
    assert!(
        pinned
            .save_artifact(
                "demo",
                ArtifactKind::ScriptSource { id: "flow".into() },
                json!({"source":"pass"})
            )
            .is_err()
    );
    assert!(
        pinned
            .save_artifact("demo", ArtifactKind::Tags, json!([]))
            .is_err()
    );
    assert!(pinned.delete_project("demo").is_err());
    assert!(
        pinned
            .revise("demo", "admin", RevisionAction::Review, 0, 0, None)
            .is_err()
    );
    assert!(
        pinned
            .deploy("demo", "admin", RevisionAction::Review, 0, 0, None)
            .is_err()
    );
    assert_eq!(pinned.load("demo").unwrap().version, 1);
}
