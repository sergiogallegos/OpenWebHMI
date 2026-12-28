//! The compiled-in inventory is independent of project files and package contents.
use crate::{Result, digest, error, package, read, workspace};
use serde_json::{Value, json};
use std::path::Path;

const MANIFEST: &str =
    include_str!("../../../packages/component-library/src/extensions/pressure-badge/manifest.json");
const IDENTITY: &str =
    include_str!("../../../packages/component-library/src/extensions/pressure-badge/identity.json");
const SOURCE: &str = include_str!(
    "../../../packages/component-library/src/extensions/pressure-badge/PressureBadge.tsx"
);
const STYLE: &str =
    include_str!("../../../packages/component-library/src/extensions/pressure-badge/styles.css");

fn fingerprint(files: [&str; 3]) -> String {
    let hashes = files.map(|text| digest(text.replace("\r\n", "\n").as_bytes()));
    digest(hashes.concat().as_bytes())
}

fn mismatch() -> Value {
    error(
        "component_incompatible",
        "manifest.json",
        "Expected the reviewed PressureBadge 1.0.0 build. Check engine, renderer, entry and CSS against project catalog",
    )
}

pub(super) fn identity() -> Result<Value> {
    let identity: Value = serde_json::from_str(IDENTITY).map_err(|_| mismatch())?;
    if identity["kind"] != "PressureBadge"
        || identity["version"] != "1.0.0"
        || identity["engine_version"] != env!("CARGO_PKG_VERSION")
        || identity["renderer_version"] != package::component_version()?
        || identity["source_sha256"] != fingerprint([MANIFEST, SOURCE, STYLE])
        || !identity["artifact_sha256"]
            .as_str()
            .is_some_and(|hash| hash.len() == 43)
    {
        return Err(mismatch());
    }
    Ok(identity)
}

pub(super) fn catalog() -> Result<Value> {
    let manifest: Value = serde_json::from_str(MANIFEST).map_err(|_| mismatch())?;
    Ok(json!({"PressureBadge":{"manifest":manifest,"identity":identity()?}}))
}

pub(super) fn inspect(root: &Path) -> Result<Value> {
    if !root
        .symlink_metadata()
        .is_ok_and(|metadata| metadata.is_dir() && !workspace::linked(&metadata))
    {
        return Err(error(
            "component_missing",
            "",
            "Choose a regular PressureBadge source directory",
        ));
    }
    // Never follow entry or asset paths supplied by an untrusted manifest.
    let load = |name: &str| {
        read(&root.join(name), name).map_err(|_| {
            error(
                "component_missing",
                name,
                "Missing or unreadable component file",
            )
        })
    };
    let manifest = load("manifest.json")?;
    let source = load("PressureBadge.tsx")?;
    let style = load("styles.css")?;
    let supplied: Value = serde_json::from_str(&load("identity.json")?).map_err(|_| mismatch())?;
    let installed = identity()?;
    if supplied != installed
        || installed["source_sha256"] != fingerprint([&manifest, &source, &style])
    {
        return Err(mismatch());
    }
    Ok(json!({"identity":installed,"verified_source":true}))
}
