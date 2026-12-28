//! Wrap a validated simulation in a standalone checkout without changing its revision.
use crate::{Blueprint, Palettes, Project, Result, SOURCE, check_destination, error, pump};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Write,
    num::NonZeroU16,
    path::{Path, PathBuf},
};

const IGNORE: &str = ".env*\n*.sqlite*\n*.db\n*.pem\n*.key\n.venv/\n__pycache__/\n/private/\n/history/\n/runtime/\n/output/\n/preview.json\n*.owhmi\n";

fn selected_root(path: &Path) -> Result<PathBuf> {
    let invalid = || {
        error(
            "workspace_root",
            "",
            "Select an existing directory without links",
        )
    };
    let metadata = path.symlink_metadata().map_err(|_| invalid())?;
    if !metadata.is_dir() || linked(&metadata) {
        return Err(invalid());
    }
    path.canonicalize().map_err(|_| invalid())
}

#[cfg(windows)]
pub(super) fn linked(metadata: &fs::Metadata) -> bool {
    // Reparse points include directory junctions as well as symbolic links.
    std::os::windows::fs::MetadataExt::file_attributes(metadata) & 0x400 != 0
}

#[cfg(not(windows))]
pub(super) fn linked(metadata: &fs::Metadata) -> bool {
    metadata.is_symlink()
}

fn load_machine(root: &Path, palettes: &Palettes) -> Result<Project> {
    if selected_root(root)? != root {
        return Err(error(
            "workspace_root",
            "",
            "The selected project directory changed",
        ));
    }
    let project = Project::load(root, palettes)?;
    if !matches!(project.blueprint, Blueprint::Machine(_)) {
        return Err(error(
            "workspace_kind",
            "",
            "Select a generated machine simulation project",
        ));
    }
    Ok(project)
}

fn stable_preview(mut load: impl FnMut() -> Result<Project>) -> Result<Value> {
    let before = load()?.revision;
    let mut candidate = load()?;
    if candidate.revision != before {
        return Err(error(
            "workspace_changing",
            "",
            "Project changed during validation. Check again after saving.",
        ));
    }
    candidate.snapshot["ok"] = json!(true);
    candidate.snapshot["schema_version"] = json!(1);
    Ok(candidate.snapshot)
}

pub(super) fn serve(
    project: &Path,
    designer: &Path,
    palettes: Palettes,
    preview_gateway: Option<NonZeroU16>,
) -> Result<Value> {
    let root = selected_root(project)?;
    let build = selected_root(designer)?;
    if root.starts_with(&build) || build.starts_with(&root) {
        return Err(error(
            "workspace_overlap",
            "",
            "Choose separate project and Designer directories",
        ));
    }
    let snapshot = move || stable_preview(|| load_machine(&root, &palettes));
    snapshot()?;
    crate::serve::serve(&build, preview_gateway, snapshot)
}

pub(super) fn migrate(source: &Path, dest: &Path, palettes: &Palettes) -> Result<Value> {
    let project = Project::load(source, palettes)?;
    check_destination(dest, &[source])?;
    let (spec, option) = match project.blueprint {
        Blueprint::Machine(_) => (SOURCE, "--spec"),
        Blueprint::Pump(_) => (pump::SOURCE, "--pump"),
    };
    let readme = format!(
        "# OpenWebHMI simulation workspace\n\n\
        Use the standalone owhmi executable from the matching OpenWebHMI checkout. \
        Run these offline checks from the workspace root. No Python, Git or gateway is required.\n\n\
        ```sh\nowhmi project catalog\nowhmi project validate project\nowhmi project preview project > preview.json\n```\n\n\
        Open preview.json in Designer under Preview project. Record the revision, observations and skipped checks. \
        For CI, run `owhmi project validate project --revision EXPECTED_ID` with the reviewed ID from outside this checkout. \
        Exit 2 returns a JSON diagnostic.\n\n\
        Edit a copy of `project/{spec}` outside the generated directory. \
        Run `owhmi project plan {option} INPUT.json` and then `owhmi project init candidate {option} INPUT.json` in a fresh destination. \
        Review with `owhmi project diff project candidate`. Keep requirements, observations and approvals separately.\n"
    );
    fs::create_dir(dest)
        .map_err(|reason| error("destination", &dest.display().to_string(), reason))?;
    let tree = dest.join("project");
    project.write(&tree, &[])?;
    for (name, content) in [
        ("README.md", readme.as_str()),
        ("AGENTS.md", include_str!("workspace.md")),
        (".gitignore", IGNORE),
    ] {
        File::create_new(dest.join(name))
            .and_then(|mut file| file.write_all(content.replace("\r\n", "\n").as_bytes()))
            .map_err(|reason| error("write", name, reason))?;
    }
    let verified = Project::load(&tree, palettes)?;
    if verified.revision != project.revision {
        return Err(error(
            "revision_mismatch",
            "project",
            "Workspace changed during migration",
        ));
    }
    let mut report = verified.summary();
    report["project"] = json!("project");
    report["layout"] = json!("workspace-v1");
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::stable_preview;
    use crate::{Machine, PALETTES, Project};

    #[test]
    fn rescan_rejects_two_different_valid_revisions() {
        let palettes = serde_json::from_str(PALETTES).unwrap();
        let machine: Machine =
            serde_json::from_str(include_str!("../../../examples/authoring/assembly.json"))
                .unwrap();
        let mut changed = machine.clone();
        changed.name = "Other line".into();
        let mut inputs = [machine.clone(), changed].into_iter();
        let diagnostic =
            stable_preview(|| Project::generate(inputs.next().unwrap(), &palettes)).unwrap_err();
        assert_eq!(diagnostic["code"], "workspace_changing");
        let snapshot = stable_preview(|| Project::generate(machine.clone(), &palettes)).unwrap();
        assert_eq!(snapshot["ok"], true);
        assert_eq!(snapshot["schema_version"], 1);
        assert_eq!(snapshot["simulation"], true);
    }
}
