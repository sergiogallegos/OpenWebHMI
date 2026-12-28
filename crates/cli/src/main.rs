//! Offline machine authoring and authenticated gateway screen drafts.
#![deny(missing_docs)]
mod diagnostics;
mod extensions;
mod gateway;
mod impact;
mod machine;
mod merge;
mod package;
mod pump;
mod screens;
mod serve;
mod target;
mod workspace;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use machine::Machine;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Value>;
const SOURCE: &str = "machine.spec.json";
const PALETTES: &str =
    include_str!("../../../packages/component-library/src/project-palettes.json");
const GRAPHICS: &str = include_str!("../../../packages/component-library/src/graphics.json");

fn error(code: &str, file: &str, message: impl ToString) -> Value {
    json!({"schema_version":1,"ok":false,"code":code,"file":file,"message":message.to_string()})
}

fn read(path: &Path, file: &str) -> Result<String> {
    read_limited(path, file, 1_048_576)
}

fn read_limited(path: &Path, file: &str, limit: usize) -> Result<String> {
    let failure = |reason: std::io::Error| error("read", file, reason);
    let metadata = path.symlink_metadata().map_err(failure)?;
    if !metadata.is_file() || workspace::linked(&metadata) {
        return Err(error("read", file, "Expected regular file"));
    }
    bounded(&File::open(path).map_err(failure)?, file, limit)
}

fn bounded(input: &File, file: &str, limit: usize) -> Result<String> {
    let failure = |reason: std::io::Error| error("read", file, reason);
    let mut text = String::new();
    input
        .take(limit as u64 + 1)
        .read_to_string(&mut text)
        .map_err(failure)?;
    if text.len() > limit {
        return Err(error("read", file, "File exceeds size limit"));
    }
    Ok(text)
}

fn check_tree(root: &Path, folder: &str, files: &[&str]) -> Result<()> {
    let path = if folder.is_empty() {
        root.to_owned()
    } else {
        root.join(folder.trim_end_matches('/'))
    };
    let failure = |reason: std::io::Error| error("read", folder, reason);
    let metadata = path.symlink_metadata().map_err(failure)?;
    if !metadata.is_dir() || workspace::linked(&metadata) {
        return Err(error("read", folder, "Expected directory"));
    }
    for item in fs::read_dir(path).map_err(failure)? {
        let item = item.map_err(failure)?;
        let name = format!("{folder}{}", item.file_name().to_string_lossy());
        if name == ".git" && item.file_type().map_err(failure)?.is_dir() {
            continue;
        }
        let prefix = format!("{name}/");
        if files.iter().any(|file| file.starts_with(&prefix)) {
            check_tree(root, &prefix, files)?;
        } else if !files.contains(&name.as_str()) {
            return Err(error(
                "unexpected",
                &name,
                "Outside generated project layout",
            ));
        }
    }
    Ok(())
}

fn digest(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(bytes))
}

enum Blueprint {
    Machine(Machine),
    Pump(pump::Pump),
}

struct Project {
    blueprint: Blueprint,
    snapshot: Value,
    files: BTreeMap<&'static str, String>,
    revision: String,
}

type Palettes = serde_json::Map<String, Value>;

fn check_destination(path: &Path, inputs: &[&Path]) -> Result<()> {
    let dest = path.display().to_string();
    let failure = |reason: std::io::Error| error("destination", &dest, reason);
    if !inputs.is_empty() {
        let parent = path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .canonicalize()
            .map_err(failure)?;
        for input in inputs {
            if parent.starts_with(input.canonicalize().map_err(failure)?) {
                return Err(error(
                    "destination",
                    &dest,
                    "Choose a destination outside the input trees",
                ));
            }
        }
    }
    Ok(())
}

impl Project {
    fn generate(machine: Machine, palettes: &Palettes) -> Result<Self> {
        let mut theme = palettes
            .get(&machine.palette)
            .cloned()
            .ok_or_else(|| error("spec", SOURCE, "Unknown palette. See project catalog"))?;
        let snapshot = machine.generate(&mut theme)?;
        let files = machine.files(&snapshot, theme)?;
        Self::assemble(Blueprint::Machine(machine), snapshot, files)
    }

    fn assemble(
        blueprint: Blueprint,
        mut snapshot: Value,
        files: BTreeMap<&'static str, String>,
    ) -> Result<Self> {
        let canonical = serde_json::to_vec(&files).map_err(|e| error("serialize", SOURCE, e))?;
        let revision = digest(&canonical);
        snapshot["revision"] = json!(revision);
        Ok(Self {
            blueprint,
            snapshot,
            files,
            revision,
        })
    }

    fn load(path: &Path, palettes: &Palettes) -> Result<Self> {
        if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(error(
                "read",
                &path.display().to_string(),
                "Expected project directory",
            ));
        }
        let (source, project) = if path.join(pump::SOURCE).symlink_metadata().is_ok() {
            (
                pump::SOURCE,
                pump::generate(&read(&path.join(pump::SOURCE), pump::SOURCE)?, pump::SOURCE)?,
            )
        } else {
            (
                SOURCE,
                Self::generate(load_spec(&path.join(SOURCE), SOURCE)?, palettes)?,
            )
        };
        check_tree(path, "", &project.files.keys().copied().collect::<Vec<_>>())?;
        for (name, content) in &project.files {
            if *name != source && read(&path.join(name), name)?.replace("\r\n", "\n") != *content {
                return Err(error(
                    "drift",
                    name,
                    format!(
                        "Generated file differs. Review changes and regenerate into a new directory from {source}"
                    ),
                ));
            }
        }
        Ok(project)
    }

    fn write(&self, path: &Path, inputs: &[&Path]) -> Result<()> {
        let dest = path.display().to_string();
        let failure = |reason: std::io::Error| error("destination", &dest, reason);
        check_destination(path, inputs)?;
        fs::create_dir(path).map_err(failure)?;
        for (name, content) in &self.files {
            let target = path.join(name);
            let failure = |reason: std::io::Error| error("write", name, reason);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(failure)?
            }
            File::create_new(target)
                .and_then(|mut file| file.write_all(content.as_bytes()))
                .map_err(failure)?;
        }
        Ok(())
    }

    fn name(&self) -> &str {
        match &self.blueprint {
            Blueprint::Machine(machine) => &machine.name,
            Blueprint::Pump(pump) => &pump.name,
        }
    }

    fn review_sections(&self) -> Value {
        match &self.blueprint {
            Blueprint::Machine(machine) => machine.review_sections(&self.snapshot),
            Blueprint::Pump(pump) => {
                json!({"settings":pump,"stations":[],"devices":[],"signals":self.snapshot["signals"]})
            }
        }
    }

    fn summary(&self) -> Value {
        json!({"name":self.name(),"files":self.files.len(),"simulation":true,"revision":self.revision})
    }
}

fn load_spec(path: &Path, name: &str) -> Result<Machine> {
    serde_json::from_str(&read(path, name)?).map_err(|reason| error("spec", name, reason))
}

fn indexed<'a>(items: &'a Value, key: &str) -> Result<BTreeMap<&'a str, &'a Value>> {
    let invalid = || error("diff", SOURCE, "Missing generated review key");
    items
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .map(|item| Ok((item[key].as_str().ok_or_else(invalid)?, item)))
        .collect()
}

fn diff(base: &Project, candidate: &Project) -> Result<Value> {
    if std::mem::discriminant(&base.blueprint) != std::mem::discriminant(&candidate.blueprint) {
        return Err(error(
            "incompatible",
            "",
            "Compare revisions of the same template",
        ));
    }
    let before = base.review_sections();
    let after = candidate.review_sections();
    let mut changes = json!({});
    for (group, key) in [("stations", "id"), ("devices", "id"), ("signals", "path")] {
        let old = indexed(&before[group], key)?;
        let new = indexed(&after[group], key)?;
        let mut added = vec![];
        let mut removed = vec![];
        let mut modified = vec![];
        for (id, item) in &new {
            match old.get(id) {
                None => added.push(item),
                Some(previous) if previous != item => {
                    modified.push(json!({"before":previous,"after":item}))
                }
                _ => {}
            }
        }
        for (id, item) in &old {
            if !new.contains_key(id) {
                removed.push(item)
            }
        }
        changes[group] = json!({"added":added,"removed":removed,"modified":modified});
    }
    if before["settings"] != after["settings"] {
        changes["settings"] = json!({"before":before["settings"],"after":after["settings"]});
    }
    let files = base
        .files
        .iter()
        .filter_map(|(file, content)| (candidate.files.get(file) != Some(content)).then_some(file))
        .collect::<Vec<_>>();
    let review_id =
        digest(format!("owhmi-review-v1/{}/{}", base.revision, candidate.revision).as_bytes());
    Ok(
        json!({"base_revision":base.revision,"candidate_revision":candidate.revision,
        "review_id":review_id,"changed_files":files,"changes":changes,"simulation":true}),
    )
}

fn commands() -> Value {
    let mut commands = json!({});
    for (effect, entries) in [
        (
            "read_only",
            &[
                ("project catalog", ""),
                ("component inspect", "DIR"),
                ("project changes", "DRAFT.json"),
                (
                    "project plan",
                    "--spec INPUT.json | --requirements BRIEF.json | --pump INPUT.json",
                ),
                ("project inspect", "DIR"),
                ("project validate", "DIR [--revision EXPECTED]"),
                ("project impact", "DIR --tag PATH [--revision EXPECTED]"),
                (
                    "project preview",
                    "DIR [--base BASE] | --spec FILE | --requirements FILE",
                ),
                ("project diff", "BASE CANDIDATE"),
                (
                    "project review",
                    "DIR --requirements BRIEF.json --evidence RESULTS.json [--require-passed] [--require-mapped]",
                ),
                ("package inspect", "FILE.owhmi"),
                ("target status", "DIR"),
                ("target verify", "DIR --revision EXPECTED"),
                ("target preview", "DIR"),
                ("target preflight", "DIR (FILE.owhmi | --rollback)"),
            ][..],
        ),
        (
            "create",
            &[
                (
                    "project init",
                    "DEST (--spec INPUT.json | --requirements BRIEF.json | --pump INPUT.json)",
                ),
                ("project migrate", "DIR --to workspace-v1 --out NEW"),
                (
                    "project evidence",
                    "DIR --requirements BRIEF.json --out RESULTS.json",
                ),
                ("project edit", "BASE --patch PATCH.json --out NEW"),
                ("project merge", "ANCESTOR CURRENT PROPOSED --out NEW"),
                ("project apply", "BASE CANDIDATE --reviewed ID --out NEW"),
                ("package export", "DIR --out FILE.owhmi"),
                ("package import", "FILE.owhmi --out NEW"),
                ("target init", "DIR --name NAME --capacity-bytes N"),
            ][..],
        ),
        (
            "gateway_pull",
            &[("project pull", "PROJECT_ID --out NEW.json")][..],
        ),
        (
            "gateway_read",
            &[
                ("project reconcile", "DRAFT.json --reviewed ID"),
                ("gateway diagnostics", "PROJECT --version N --generation N"),
            ][..],
        ),
        (
            "stage_draft",
            &[("project submit", "DRAFT.json --reviewed ID")][..],
        ),
        (
            "loopback_preview",
            &[(
                "project serve",
                "DIR --designer DIST [--preview-gateway ws://127.0.0.1:PORT]",
            )][..],
        ),
        (
            "update_local_target",
            &[
                ("target install", "DIR FILE.owhmi --reviewed ID"),
                ("target rollback", "DIR --reviewed ID"),
            ][..],
        ),
    ] {
        for &(command, arguments) in entries {
            commands[command] = json!({"arguments": arguments, "effect": effect});
        }
    }
    commands
}

fn run(args: &[String]) -> Result<Value> {
    let palettes: Palettes =
        serde_json::from_str(PALETTES).map_err(|e| error("catalog", "project-palettes.json", e))?;
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    let load = |path: &str| Project::load(Path::new(path), &palettes);
    match args.as_slice() {
        ["help" | "--help"] => Ok(json!({
            "commands": commands(), "exit_codes":{"0":"success","2":"diagnostic"}
        })),
        ["target", rest @ ..] => target::run(rest, &palettes),
        ["gateway", "diagnostics", rest @ ..] => diagnostics::run(rest),
        ["project", "impact", rest @ ..] => impact::run(rest, &palettes),
        ["project", "pull", id, "--out", file] => screens::pull(id, file),
        ["project", "changes", file] => screens::changes(file),
        ["project", "submit", file, "--reviewed", reviewed] => screens::submit(file, reviewed),
        ["project", "reconcile", file, "--reviewed", reviewed] => {
            screens::reconcile(file, reviewed)
        }
        ["package", rest @ ..] => package::run(rest, &palettes),
        ["component", "inspect", dir] => extensions::inspect(Path::new(dir)),
        ["project", "catalog"] => {
            let graphics: Value =
                serde_json::from_str(GRAPHICS).map_err(|e| error("catalog", "graphics.json", e))?;
            let mut schema: Value = serde_json::from_str(include_str!("machine.schema.json"))
                .map_err(|e| error("catalog", "machine.schema.json", e))?;
            let names = palettes.keys().collect::<Vec<_>>();
            schema["properties"]["palette"]["enum"] = json!(names);
            Ok(json!({
                "extensions":extensions::catalog()?,
                "commands":commands(),"pump_schema":pump::schema(),"graphics": graphics, "palettes": names, "machine_schema": schema,
                "requirements_schema": machine::requirements::schema(&schema),
                "patch_schema": machine::patch_schema(&schema)
            }))
        }
        ["project", "plan", "--pump", input] | ["project", "init", _, "--pump", input] => {
            let project = pump::compile(input)?;
            if let ["project", "init", dest, _, _] = args.as_slice() {
                project.write(Path::new(dest), &[])?;
            }
            let mut report = project.summary();
            report["signals"] = project.snapshot["signals"].clone();
            report["pump"] = project.snapshot["pump"].clone();
            Ok(report)
        }
        [
            "project",
            operation @ ("plan" | "preview"),
            "--requirements",
            input,
        ] => {
            let (project, report) = machine::requirements::compile(input, &palettes)?;
            if *operation == "preview" {
                return Ok(project.snapshot);
            }
            Ok(report)
        }
        [
            "project",
            "evidence",
            dir,
            "--requirements",
            input,
            "--out",
            output,
        ] => {
            let source = Path::new(dir);
            let destination = Path::new(output);
            check_destination(destination, &[source])?;
            let project = load(dir)?;
            let (planned, report) = machine::requirements::compile(input, &palettes)?;
            if project.revision != planned.revision {
                return Err(error(
                    "revision_mismatch",
                    input,
                    "The brief generates a different project. Compare the plan with the selected draft.",
                ));
            }
            let template = &report["evidence_template"];
            package::persist(destination, machine::pretty(template)?.as_bytes(), false)?;
            Ok(
                json!({"revision":project.revision,"requirements_revision":report["requirements_revision"],
                "file":output,"simulation":true}),
            )
        }
        [
            "project",
            "review",
            dir,
            "--requirements",
            input,
            "--evidence",
            evidence,
            flags @ ..,
        ] => {
            let policy = machine::requirements::ReviewPolicy::parse(flags)?;
            let (_, report) = machine::requirements::compile(input, &palettes)?;
            machine::requirements::review(report, &load(dir)?.revision, evidence, policy)
        }
        ["project", "init", dest, "--requirements", input] => {
            let (project, report) = machine::requirements::compile(input, &palettes)?;
            project.write(Path::new(dest), &[])?;
            Ok(report)
        }
        ["project", "plan" | "preview", "--spec", input]
        | ["project", "init", _, "--spec", input] => {
            let project = Project::generate(load_spec(Path::new(input), input)?, &palettes)
                .map_err(|mut reason| {
                    reason["file"] = json!(input);
                    reason
                })?;
            if let ["project", "preview", ..] = args.as_slice() {
                return Ok(project.snapshot);
            }
            let mut report = project.summary();
            if let ["project", "init", dest, _, _] = args.as_slice() {
                project.write(Path::new(dest), &[])?;
            } else {
                report["signals"] = project.snapshot["signals"].clone();
                report["manifest"] = package::manifest(&project)?;
            }
            Ok(report)
        }
        ["project", "validate", dir] => Ok(load(dir)?.summary()),
        ["project", "serve", dir, "--designer", designer] => {
            workspace::serve(Path::new(dir), Path::new(designer), palettes, None)
        }
        [
            "project",
            "serve",
            dir,
            "--designer",
            designer,
            "--preview-gateway",
            endpoint,
        ] => {
            let port = serve::preview_gateway_port(endpoint)?;
            workspace::serve(Path::new(dir), Path::new(designer), palettes, Some(port))
        }
        ["project", "validate", dir, "--revision", expected] => {
            let project = load(dir)?;
            if project.revision != *expected {
                let mut reason = error(
                    "revision_mismatch",
                    dir,
                    "Recheck the source and review the current revision",
                );
                reason["revision"] = json!(project.revision);
                return Err(reason);
            }
            let mut result = project.summary();
            result["verified"] = json!(true);
            Ok(result)
        }
        [
            "project",
            "migrate",
            dir,
            "--to",
            "workspace-v1",
            "--out",
            dest,
        ] => workspace::migrate(Path::new(dir), Path::new(dest), &palettes),
        ["project", "preview", dir, "--base", original] => {
            let base = load(original)?;
            let mut candidate = load(dir)?;
            candidate.snapshot["review"] = diff(&base, &candidate)?;
            Ok(candidate.snapshot)
        }
        ["project", "preview", dir] => Ok(load(dir)?.snapshot),
        ["project", "inspect", dir] => {
            let project = load(dir)?;
            let mut report = json!({"signals":project.snapshot["signals"],
                "revision":project.revision,"files":project.files.keys().collect::<Vec<_>>()});
            match project.blueprint {
                Blueprint::Machine(machine) => report["machine"] = json!(machine),
                Blueprint::Pump(pump) => report["pump"] = json!(pump),
            }
            Ok(report)
        }
        ["project", "edit", dir, "--patch", patch, "--out", output] => {
            let base = load(dir)?;
            let Blueprint::Machine(machine) = &base.blueprint else {
                return Err(error(
                    "patch",
                    pump::SOURCE,
                    "Edit the pump specification and regenerate with --pump",
                ));
            };
            let edited = machine.edited(patch, &read(Path::new(patch), patch)?)?;
            let candidate = Project::generate(edited, &palettes)?;
            let report = diff(&base, &candidate)?;
            if candidate.revision == base.revision {
                return Err(error("unchanged", patch, "Patch has no effect"));
            }
            candidate.write(Path::new(output), &[Path::new(dir)])?;
            Ok(report)
        }
        [
            "project",
            "merge",
            ancestor,
            current,
            proposed,
            "--out",
            output,
        ] => {
            let inputs = [Path::new(ancestor), Path::new(current), Path::new(proposed)];
            let (candidate, report) = merge::reconcile(
                &load(ancestor)?,
                &load(current)?,
                &load(proposed)?,
                &palettes,
            )?;
            candidate.write(Path::new(output), &inputs)?;
            Ok(report)
        }
        ["project", "diff", dir, next] => diff(&load(dir)?, &load(next)?),
        [
            "project",
            "apply",
            dir,
            next,
            "--reviewed",
            review,
            "--out",
            output,
        ] => {
            let base = load(dir)?;
            let candidate = load(next)?;
            let report = diff(&base, &candidate)?;
            if report["review_id"] != *review {
                return Err(error(
                    "stale_review",
                    SOURCE,
                    "Review ID differs. Compare the current projects and repeat the preview.",
                ));
            }
            candidate.write(Path::new(output), &[Path::new(dir), Path::new(next)])?;
            Ok(candidate.summary())
        }
        _ => Err(error(
            "usage",
            "",
            "Run owhmi --help for command arguments and effects, or owhmi project catalog for offline schemas",
        )),
    }
}

fn main() -> ExitCode {
    let args = env::args_os()
        .skip(1)
        .map(|arg| {
            arg.into_string()
                .map_err(|_| error("usage", "", "Expected UTF-8 arguments"))
        })
        .collect::<Result<Vec<_>>>();
    match args.and_then(|args| run(&args)) {
        Ok(mut result) => {
            result["ok"] = json!(true);
            result["schema_version"] = json!(1);
            println!("{result}");
            ExitCode::SUCCESS
        }
        Err(reason) => {
            println!("{reason}");
            ExitCode::from(2)
        }
    }
}
