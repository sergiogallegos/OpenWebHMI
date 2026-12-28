//! Portable, deterministic simulation projects. Untrusted file names are never extracted.
use crate::{Palettes, Project, Result, SOURCE, check_destination, digest, error, read};
use serde_json::{Value, json};
use std::{collections::BTreeSet, io::Write, path::Path};
use tempfile::NamedTempFile;

const COMPONENTS: &str = include_str!("../../../packages/component-library/package.json");
const LIMIT: usize = 1_048_576;

pub(super) fn component_version() -> Result<String> {
    let metadata: Value =
        serde_json::from_str(COMPONENTS).map_err(|e| error("catalog", "package.json", e))?;
    metadata["version"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| error("catalog", "package.json", "Missing component version"))
}

fn components<'a>(node: &'a Value, kinds: &mut BTreeSet<&'a str>) {
    if let Some(kind) = node["kind"].as_str() {
        kinds.insert(kind);
    }
    if let Some(children) = node["children"].as_array() {
        for child in children {
            components(child, kinds);
        }
    }
}

pub(super) fn manifest(project: &Project) -> Result<Value> {
    let mut kinds = BTreeSet::new();
    components(&project.snapshot["view"]["root"], &mut kinds);
    let resources = project
        .files
        .iter()
        .map(|(path, content)| {
            json!({
                "path":path,"bytes":content.len(),"sha256":digest(content.as_bytes())
            })
        })
        .collect::<Vec<_>>();
    let mut manifest = json!({
        "format":"openwebhmi.simulation","package_version":1,"project_schema":1,
        "revision":project.revision,"name":project.name(),"simulation":true,
        "requirements":{
            "engine_version":env!("CARGO_PKG_VERSION"),"component_version":component_version()?,
            "components":kinds,"drivers":[],"services":[],"python":false,"secret_refs":[]
        },
        "resources":resources
    });
    if let Some(extensions) = project.snapshot.get("extensions") {
        manifest["requirements"]["extensions"] = extensions.clone();
    }
    Ok(manifest)
}

pub(super) fn encode(project: &Project) -> Result<String> {
    let result = json!({"manifest":manifest(project)?,"files":project.files}).to_string();
    if result.len() > LIMIT {
        return Err(error("package", "", "Package exceeds 1 MiB"));
    }
    Ok(result)
}

pub(super) fn decode(text: &str, palettes: &Palettes) -> Result<Project> {
    let invalid = || error("package", "", "Unsupported or damaged simulation package");
    if text.len() > LIMIT {
        return Err(invalid());
    }
    let package: Value = serde_json::from_str(text).map_err(|_| invalid())?;
    let project = if let Some(text) = package["files"][crate::pump::SOURCE].as_str() {
        crate::pump::generate(text, crate::pump::SOURCE)?
    } else {
        let spec = package["files"][SOURCE].as_str().ok_or_else(invalid)?;
        let machine = serde_json::from_str(spec).map_err(|_| invalid())?;
        Project::generate(machine, palettes)?
    };
    if package["manifest"]["requirements"]["extensions"] != project.snapshot["extensions"] {
        return Err(error(
            "component_incompatible",
            "manifest",
            "Component identity differs from the installed build. Review project catalog and re-export",
        ));
    }
    // Rebuilding the allowlisted tree also rejects duplicate keys, extra paths and modified scripts.
    if encode(&project)? != text {
        return Err(invalid());
    }
    Ok(project)
}

pub(super) fn load(file: &str, palettes: &Palettes) -> Result<Project> {
    decode(&read(Path::new(file), file)?, palettes)
}

pub(super) fn persist(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let name = path.display().to_string();
    let failure = |e: std::io::Error| error("write", &name, e);
    let parent = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = NamedTempFile::new_in(parent).map_err(failure)?;
    temporary.write_all(bytes).map_err(failure)?;
    temporary.as_file().sync_all().map_err(failure)?;
    if replace {
        temporary.persist(path).map_err(|e| failure(e.error))?;
    } else {
        temporary
            .persist_noclobber(path)
            .map_err(|e| error("destination", &name, e.error))?;
    }
    Ok(())
}

pub(super) fn run(args: &[&str], palettes: &Palettes) -> Result<Value> {
    match args {
        ["export", dir, "--out", file] => {
            let source = Path::new(dir);
            let dest = Path::new(file);
            check_destination(dest, &[source])?;
            let project = Project::load(source, palettes)?;
            let contents = encode(&project)?;
            persist(dest, contents.as_bytes(), false)?;
            manifest(&project)
        }
        ["inspect", file] => manifest(&load(file, palettes)?),
        ["import", file, "--out", dest] => {
            let project = load(file, palettes)?;
            project.write(Path::new(dest), &[])?;
            Project::load(Path::new(dest), palettes).map(|verified| verified.summary())
        }
        _ => Err(error(
            "usage",
            "",
            "owhmi package export DIR --out FILE.owhmi | inspect FILE | import FILE --out NEW",
        )),
    }
}
