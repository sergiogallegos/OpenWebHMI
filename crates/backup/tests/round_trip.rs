use flate2::Compression;
use flate2::write::GzEncoder;
use openwebhmi_alarm_engine::{AlarmJournal, AlarmState, AlarmTransition};
use openwebhmi_backup::{BackupManifest, BackupOptions, ImportMode, RestoreOptions};
use openwebhmi_historian::{Aggregation, HistorianStore};
use openwebhmi_project_store::{ArtifactKind, ProjectStore, RevisionAction};
use openwebhmi_protocol::{Quality, TagValue};
use std::io::Write;

fn backup_options(configure: impl FnOnce(&mut BackupOptions)) -> BackupOptions {
    let mut options = BackupOptions::default();
    configure(&mut options);
    options
}

fn restore_options(configure: impl FnOnce(&mut RestoreOptions)) -> RestoreOptions {
    let mut options = RestoreOptions::default();
    configure(&mut options);
    options
}

#[test]
fn export_import_round_trip_preserves_project_artifacts() {
    let source_dir = tempfile::tempdir().unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let source = ProjectStore::open(source_dir.path()).unwrap();
    let target = ProjectStore::open(target_dir.path()).unwrap();
    seed_project(&source);

    let archive = openwebhmi_backup::export_project(
        &source,
        "demo",
        backup_options(|options| {
            options.historian_sqlite = Some(b"history".to_vec());
            options.alarm_journal_sqlite = Some(b"alarms".to_vec());
        }),
    )
    .unwrap();
    let manifest =
        openwebhmi_backup::import_project(&target, &archive, RestoreOptions::default()).unwrap();

    assert_eq!(manifest.schema_version, 1);
    assert!(manifest.includes_historian);
    assert!(manifest.includes_alarm_journal);
    assert_eq!(source.load("demo").unwrap(), target.load("demo").unwrap());
}

#[test]
fn manifest_schema_version_round_trips() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = ProjectStore::open(source_dir.path()).unwrap();
    seed_project(&source);

    let archive =
        openwebhmi_backup::export_project(&source, "demo", BackupOptions::default()).unwrap();
    let entries = read_archive_entries(&archive);
    let manifest_bytes = entries
        .iter()
        .find(|(path, _)| path == "manifest.json")
        .unwrap()
        .1
        .clone();
    let manifest: BackupManifest = serde_json::from_slice(&manifest_bytes).unwrap();

    assert_eq!(manifest.schema_version, 1);
    assert_eq!(manifest.project_id, "demo");
}

#[test]
fn export_uses_online_backup_for_live_sqlite_stores() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = ProjectStore::open(source_dir.path()).unwrap();
    seed_project(&source);
    let historian = HistorianStore::memory().unwrap();
    historian
        .write_sample("rockwell-1/value", 10, &TagValue::Real(12.5), Quality::Good)
        .unwrap();
    let alarm_journal = AlarmJournal::memory().unwrap();
    alarm_journal
        .write_transition(&AlarmTransition {
            alarm_id: "pressure-high".into(),
            ts_ms: 10,
            from_state: AlarmState::Clear,
            to_state: AlarmState::Active,
            who: Some("admin".into()),
            note: None,
        })
        .unwrap();

    let archive = openwebhmi_backup::export_project(
        &source,
        "demo",
        backup_options(|options| {
            options.historian_store = Some(historian);
            options.alarm_journal = Some(alarm_journal);
        }),
    )
    .unwrap();
    let entries = read_archive_entries(&archive);

    assert!(
        entries
            .iter()
            .any(|(path, bytes)| path == "historian.sqlite" && !bytes.is_empty())
    );
    assert!(
        entries
            .iter()
            .any(|(path, bytes)| path == "alarm-journal.sqlite" && !bytes.is_empty())
    );
}

#[test]
fn historian_rows_round_trip_through_export_import() {
    let source_dir = tempfile::tempdir().unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let source = ProjectStore::open(source_dir.path()).unwrap();
    let target = ProjectStore::open(target_dir.path()).unwrap();
    seed_project(&source);
    let source_historian = HistorianStore::memory().unwrap();
    let target_historian = HistorianStore::memory().unwrap();
    source_historian
        .write_sample("rockwell-1/value", 10, &TagValue::Real(12.5), Quality::Good)
        .unwrap();
    source_historian
        .write_sample(
            "rockwell-1/value",
            20,
            &TagValue::Real(13.5),
            Quality::Stale,
        )
        .unwrap();

    let archive = openwebhmi_backup::export_project(
        &source,
        "demo",
        backup_options(|options| {
            options.historian_store = Some(source_historian.clone());
        }),
    )
    .unwrap();
    openwebhmi_backup::import_project(
        &target,
        &archive,
        restore_options(|options| {
            options.historian_store = Some(target_historian.clone());
        }),
    )
    .unwrap();

    assert_eq!(
        target_historian
            .read("rockwell-1/value", 0, 30, Aggregation::Raw, 10)
            .unwrap(),
        source_historian
            .read("rockwell-1/value", 0, 30, Aggregation::Raw, 10)
            .unwrap()
    );
}

#[test]
fn alarm_transitions_round_trip_through_export_import() {
    let source_dir = tempfile::tempdir().unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let source = ProjectStore::open(source_dir.path()).unwrap();
    let target = ProjectStore::open(target_dir.path()).unwrap();
    seed_project(&source);
    let source_journal = AlarmJournal::memory().unwrap();
    let target_journal = AlarmJournal::memory().unwrap();
    source_journal
        .write_transition(&alarm_transition("pressure-high", 10))
        .unwrap();
    source_journal
        .write_transition(&AlarmTransition {
            ts_ms: 20,
            from_state: AlarmState::Active,
            to_state: AlarmState::Acked,
            ..alarm_transition("pressure-high", 20)
        })
        .unwrap();

    let archive = openwebhmi_backup::export_project(
        &source,
        "demo",
        backup_options(|options| {
            options.alarm_journal = Some(source_journal.clone());
        }),
    )
    .unwrap();
    openwebhmi_backup::import_project(
        &target,
        &archive,
        restore_options(|options| {
            options.alarm_journal = Some(target_journal.clone());
        }),
    )
    .unwrap();

    assert_eq!(
        target_journal.read_alarm("pressure-high").unwrap(),
        source_journal.read_alarm("pressure-high").unwrap()
    );
}

#[test]
fn replace_mode_wipes_target_historian_and_alarm_journal() {
    let source_dir = tempfile::tempdir().unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let source = ProjectStore::open(source_dir.path()).unwrap();
    let target = ProjectStore::open(target_dir.path()).unwrap();
    seed_project(&source);
    let source_historian = HistorianStore::memory().unwrap();
    let target_historian = HistorianStore::memory().unwrap();
    let source_journal = AlarmJournal::memory().unwrap();
    let target_journal = AlarmJournal::memory().unwrap();
    source_historian
        .write_sample("rockwell-1/value", 10, &TagValue::Real(12.5), Quality::Good)
        .unwrap();
    target_historian
        .write_sample("target-only", 5, &TagValue::Real(1.0), Quality::Good)
        .unwrap();
    source_journal
        .write_transition(&alarm_transition("pressure-high", 10))
        .unwrap();
    target_journal
        .write_transition(&alarm_transition("target-only", 5))
        .unwrap();

    let archive = openwebhmi_backup::export_project(
        &source,
        "demo",
        backup_options(|options| {
            options.historian_store = Some(source_historian);
            options.alarm_journal = Some(source_journal);
        }),
    )
    .unwrap();
    openwebhmi_backup::import_project(
        &target,
        &archive,
        restore_options(|options| {
            options.mode = ImportMode::Replace;
            options.historian_store = Some(target_historian.clone());
            options.alarm_journal = Some(target_journal.clone());
        }),
    )
    .unwrap();

    assert!(
        target_historian
            .read("target-only", 0, 20, Aggregation::Raw, 10)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        target_historian
            .read("rockwell-1/value", 0, 20, Aggregation::Raw, 10)
            .unwrap()
            .len(),
        1
    );
    assert!(target_journal.read_alarm("target-only").unwrap().is_empty());
    assert_eq!(target_journal.read_alarm("pressure-high").unwrap().len(), 1);
}

#[test]
fn malicious_archive_path_is_rejected() {
    let target_dir = tempfile::tempdir().unwrap();
    let target = ProjectStore::open(target_dir.path()).unwrap();
    let archive = make_malicious_archive();

    let err = openwebhmi_backup::import_project(
        &target,
        &archive,
        restore_options(|options| {
            options.mode = ImportMode::Replace;
        }),
    )
    .unwrap_err();

    assert!(err.to_string().contains("unsafe archive path"));
    assert!(!target_dir.path().join("evil").exists());
}

#[test]
fn replace_rejects_invalid_project_identifier_in_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    seed_project(&store);
    let archive = archive_with_manifest_edit(&store, |manifest| {
        manifest.project_id = ".hidden".into();
    });

    let error =
        openwebhmi_backup::import_project(&store, &archive, RestoreOptions::default()).unwrap_err();
    assert!(error.to_string().contains("invalid project identifier"));
    assert!(!dir.path().join(".hidden").exists());
}

#[test]
fn replace_rejects_invalid_artifact_identifier_before_deleting_project() {
    let dir = tempfile::tempdir().unwrap();
    let store = ProjectStore::open(dir.path()).unwrap();
    seed_project(&store);
    let archive = archive_with_manifest_edit(&store, |manifest| {
        let view = manifest
            .artifacts
            .iter_mut()
            .find(|artifact| matches!(artifact.kind, ArtifactKind::View { .. }))
            .unwrap();
        view.kind = ArtifactKind::View {
            id: ".hidden".into(),
        };
    });
    store
        .save_artifact("demo", ArtifactKind::Tags, serde_json::json!([]))
        .unwrap();
    let before_restore = store.load("demo").unwrap();

    let error =
        openwebhmi_backup::import_project(&store, &archive, RestoreOptions::default()).unwrap_err();
    assert!(error.to_string().contains("invalid artifact identifier"));
    assert_eq!(store.load("demo").unwrap(), before_restore);
}

#[test]
fn replace_mode_removes_target_orphan_artifacts() {
    let source_dir = tempfile::tempdir().unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let source = ProjectStore::open(source_dir.path()).unwrap();
    let target = ProjectStore::open(target_dir.path()).unwrap();
    seed_project(&source);
    seed_project(&target);
    target
        .save_artifact(
            "demo",
            ArtifactKind::View {
                id: "orphan".into(),
            },
            serde_json::json!({
                "id": "orphan",
                "title": "Orphan",
                "schema_version": 1,
                "root": {"id":"root","kind":"Container","props":{},"bindings":[],"children":[]}
            }),
        )
        .unwrap();

    let archive =
        openwebhmi_backup::export_project(&source, "demo", BackupOptions::default()).unwrap();
    openwebhmi_backup::import_project(
        &target,
        &archive,
        restore_options(|options| {
            options.mode = ImportMode::Replace;
        }),
    )
    .unwrap();

    assert!(
        target
            .read_artifact(
                "demo",
                ArtifactKind::View {
                    id: "orphan".into()
                }
            )
            .unwrap()
            .is_none()
    );
}

fn seed_project(store: &ProjectStore) {
    store
        .save_artifact(
            "demo",
            ArtifactKind::ProjectMeta,
            serde_json::json!({
                "schema_version": 1,
                "name": "Demo",
                "drivers": [{"id": "rockwell-1", "type": "rockwell", "config": {"host":"127.0.0.1","slot":0}}],
                "tags": []
            }),
        )
        .unwrap();
    store
        .save_artifact(
            "demo",
            ArtifactKind::Tags,
            serde_json::json!([{"path":"rockwell-1/value","driver":"rockwell-1","address":"value","data_type":"real"}]),
        )
        .unwrap();
    store
        .save_artifact("demo", ArtifactKind::Alarms, serde_json::json!([]))
        .unwrap();
    store
        .save_artifact(
            "demo",
            ArtifactKind::View { id: "home".into() },
            serde_json::json!({
                "id": "home",
                "title": "Home",
                "schema_version": 1,
                "root": {"id":"root","kind":"Container","props":{},"bindings":[],"children":[]}
            }),
        )
        .unwrap();
}

fn alarm_transition(alarm_id: &str, ts_ms: u64) -> AlarmTransition {
    AlarmTransition {
        alarm_id: alarm_id.into(),
        ts_ms,
        from_state: AlarmState::Clear,
        to_state: AlarmState::Active,
        who: Some("admin".into()),
        note: None,
    }
}

fn make_malicious_archive() -> Vec<u8> {
    let mut tar = Vec::new();
    append_test_tar_file(&mut tar, "../evil", b"owned");
    tar.extend([0u8; 1024]);
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&tar).unwrap();
    encoder.finish().unwrap()
}

fn archive_with_manifest_edit(
    store: &ProjectStore,
    edit: impl FnOnce(&mut BackupManifest),
) -> Vec<u8> {
    let archive =
        openwebhmi_backup::export_project(store, "demo", BackupOptions::default()).unwrap();
    let mut entries = read_archive_entries(&archive);
    let (_, manifest_bytes) = entries
        .iter_mut()
        .find(|(path, _)| path == "manifest.json")
        .unwrap();
    let mut manifest: BackupManifest = serde_json::from_slice(manifest_bytes).unwrap();
    edit(&mut manifest);
    *manifest_bytes = serde_json::to_vec(&manifest).unwrap();

    let mut tar = Vec::new();
    for (path, bytes) in entries {
        append_test_tar_file(&mut tar, &path, &bytes);
    }
    tar.extend([0u8; 1024]);
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&tar).unwrap();
    encoder.finish().unwrap()
}

fn read_archive_entries(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut decoder = flate2::read::GzDecoder::new(archive);
    let mut tar = Vec::new();
    std::io::Read::read_to_end(&mut decoder, &mut tar).unwrap();
    let mut entries = Vec::new();
    let mut offset = 0usize;
    while offset + 512 <= tar.len() {
        let header = &tar[offset..offset + 512];
        offset += 512;
        if header.iter().all(|byte| *byte == 0) {
            break;
        }
        let path_end = header[0..100]
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(100);
        let path = std::str::from_utf8(&header[0..path_end])
            .unwrap()
            .to_string();
        let size_text = std::str::from_utf8(&header[124..136])
            .unwrap()
            .trim_matches(char::from(0))
            .trim();
        let size = usize::from_str_radix(size_text, 8).unwrap();
        entries.push((path, tar[offset..offset + size].to_vec()));
        offset += size + ((512 - (size % 512)) % 512);
    }
    entries
}

fn append_test_tar_file(out: &mut Vec<u8>, path: &str, bytes: &[u8]) {
    let mut header = [0u8; 512];
    header[0..path.len()].copy_from_slice(path.as_bytes());
    write_octal(&mut header[100..108], 0o644);
    write_octal(&mut header[108..116], 0);
    write_octal(&mut header[116..124], 0);
    write_octal(&mut header[124..136], bytes.len() as u64);
    write_octal(&mut header[136..148], 0);
    header[148..156].fill(b' ');
    header[156] = b'0';
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");
    let checksum = header.iter().map(|byte| *byte as u64).sum::<u64>();
    let text = format!("{checksum:06o}\0 ");
    header[148..148 + text.len()].copy_from_slice(text.as_bytes());
    out.extend(header);
    out.extend(bytes);
    out.extend(std::iter::repeat_n(0, (512 - (bytes.len() % 512)) % 512));
}

fn write_octal(field: &mut [u8], value: u64) {
    field.fill(0);
    let text = format!("{value:0width$o}", width = field.len() - 1);
    field[..text.len()].copy_from_slice(text.as_bytes());
}

#[test]
fn backup_restores_published_application_without_pending_draft_or_duplicate_inline_tags() {
    let source_dir = tempfile::tempdir().unwrap();
    let target_dir = tempfile::tempdir().unwrap();
    let source = ProjectStore::open(source_dir.path()).unwrap();
    let target = ProjectStore::open(target_dir.path()).unwrap();
    seed_project(&source);
    let mut meta = source
        .read_artifact("demo", ArtifactKind::ProjectMeta)
        .unwrap()
        .unwrap();
    meta["tags"] =
        serde_json::json!([{"path":"rockwell-1/inline","driver":"rockwell-1","address":"inline"}]);
    source
        .save_artifact("demo", ArtifactKind::ProjectMeta, meta)
        .unwrap();
    let before = source.load("demo").unwrap();
    let mut body = serde_json::json!({"project_id":"demo","schema_version":1,"tags":before.tags,"views":before.views,"alarms":before.alarms});
    body["tags"][1]["history"] = serde_json::json!({"rate_ms":200,"deadband":null});
    body["views"][0]["title"] = serde_json::json!("Published");
    source
        .deploy(
            "demo",
            "admin",
            RevisionAction::Stage,
            before.version,
            0,
            Some(body.clone()),
        )
        .unwrap();
    source
        .deploy(
            "demo",
            "admin",
            RevisionAction::Publish,
            before.version,
            1,
            None,
        )
        .unwrap();
    body["views"][0]["title"] = serde_json::json!("Draft");
    source
        .deploy(
            "demo",
            "admin",
            RevisionAction::Stage,
            before.version + 1,
            2,
            Some(body),
        )
        .unwrap();
    let archive =
        openwebhmi_backup::export_project(&source, "demo", BackupOptions::default()).unwrap();
    openwebhmi_backup::import_project(&target, &archive, RestoreOptions::default()).unwrap();
    let restored = target.load("demo").unwrap();
    assert_eq!(restored.views[0].title, "Published");
    assert_eq!(restored.tags.len(), 2);
    assert_eq!(
        restored.tags[1].history.as_ref().unwrap().rate_ms,
        Some(200)
    );
}
