//! Offline authoring of simulation-only machine projects.
#![deny(missing_docs)]
mod machine;

use machine::Machine;
use serde_json::{Value, json};
use std::{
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
    let failure = |reason: std::io::Error| error("read", file, reason);
    if !path.symlink_metadata().map_err(failure)?.is_file() {
        return Err(error("read", file, "Expected regular file"));
    }
    let mut text = String::new();
    File::open(path)
        .map_err(failure)?
        .take(1_048_577)
        .read_to_string(&mut text)
        .map_err(failure)?;
    if text.len() > 1_048_576 {
        return Err(error("read", file, "File exceeds 1 MiB"));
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
    if !path.symlink_metadata().map_err(failure)?.is_dir() {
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

fn run(args: &[String]) -> Result<Value> {
    let palettes: serde_json::Map<String, Value> =
        serde_json::from_str(PALETTES).map_err(|e| error("catalog", "project-palettes.json", e))?;
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    let (command, path, input) = match args.as_slice() {
        ["project", "catalog"] => {
            let graphics: Value =
                serde_json::from_str(GRAPHICS).map_err(|e| error("catalog", "graphics.json", e))?;
            let mut schema: Value = serde_json::from_str(include_str!("machine.schema.json"))
                .map_err(|e| error("catalog", "machine.schema.json", e))?;
            let names = palettes.keys().collect::<Vec<_>>();
            schema["properties"]["palette"]["enum"] = json!(names);
            return Ok(json!({
                "graphics": graphics,
                "palettes": names,
                "machine_schema": schema,
            }));
        }
        ["project", "init", dest, "--spec", input] => ("init", Path::new(dest), Some(*input)),
        ["project", cmd @ ("inspect" | "validate" | "preview"), dir] => {
            (*cmd, Path::new(dir), None)
        }
        _ => {
            return Err(error(
                "usage",
                "",
                "owhmi project catalog | init DEST --spec INPUT.json | inspect DIR | validate DIR | preview DIR",
            ));
        }
    };
    let text = if let Some(file) = input {
        read(Path::new(file), file)?
    } else {
        if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(error(
                "read",
                &path.display().to_string(),
                "Expected project directory",
            ));
        }
        read(&path.join(SOURCE), SOURCE)?
    };
    let machine: Machine =
        serde_json::from_str(&text).map_err(|reason| error("spec", SOURCE, reason))?;
    let mut theme = palettes
        .get(&machine.palette)
        .cloned()
        .ok_or_else(|| error("spec", SOURCE, "Unknown palette. See project catalog"))?;
    let snapshot = machine.generate(&mut theme)?;
    let files = machine.files(&snapshot, theme)?;
    if input.is_some() {
        fs::create_dir(path)
            .map_err(|reason| error("destination", &path.display().to_string(), reason))?;
        for (name, content) in &files {
            let target = path.join(name);
            let failure = |reason: std::io::Error| error("write", name, reason);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(failure)?
            }
            File::create_new(target)
                .and_then(|mut file| file.write_all(content.as_bytes()))
                .map_err(failure)?;
        }
    } else {
        check_tree(path, "", &files.keys().copied().collect::<Vec<_>>())?;
        for (name, content) in &files {
            if *name != SOURCE && read(&path.join(name), name)?.replace("\r\n", "\n") != *content {
                return Err(error(
                    "drift",
                    name,
                    "Generated file differs. Review changes and regenerate into a new directory from machine.spec.json",
                ));
            }
        }
    }
    Ok(match command {
        "preview" => snapshot,
        "inspect" => {
            json!({"machine":machine,"signals":snapshot["signals"],"files":files.keys().collect::<Vec<_>>()})
        }
        _ => json!({"name":machine.name,"files":files.len(),"simulation":true}),
    })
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
