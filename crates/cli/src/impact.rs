//! Offline source index. This module never opens the gateway's writable project store.
use crate::{Palettes, Project, Result, SOURCE, digest, error, pump, read, workspace};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

type Files = BTreeMap<String, String>;

fn invalid() -> Value {
    error(
        "impact_source",
        "",
        "Check the selected source files and their size limits",
    )
}

fn snapshot(root: &Path, palettes: &Palettes) -> Result<(String, Files)> {
    let metadata = root.symlink_metadata().map_err(|_| invalid())?;
    if !metadata.is_dir() || workspace::linked(&metadata) {
        return Err(invalid());
    }
    if [SOURCE, pump::SOURCE]
        .iter()
        .any(|name| root.join(name).symlink_metadata().is_ok())
    {
        let project = Project::load(root, palettes).map_err(|_| invalid())?;
        return Ok((
            project.revision,
            project
                .files
                .into_iter()
                .map(|(file, text)| (file.into(), text))
                .collect(),
        ));
    }
    let mut files = Files::new();
    let mut budget = 8 * 1024 * 1024usize;
    let mut include = |file: &str| -> Result<()> {
        let text = read(&root.join(file), file)
            .map_err(|_| invalid())?
            .replace("\r\n", "\n");
        budget = budget.checked_sub(text.len()).ok_or_else(invalid)?;
        if files.len() >= 256 {
            return Err(invalid());
        }
        files.insert(file.into(), text);
        Ok(())
    };
    include("project.toml")?;
    for file in ["commands.json", "commands.example.json"] {
        if root.join(file).try_exists().map_err(|_| invalid())? {
            include(file)?;
        }
    }
    for folder in ["views", "scripts", "alarms", "tags"] {
        let path = root.join(folder);
        if !path.try_exists().map_err(|_| invalid())? {
            continue;
        }
        let metadata = path.symlink_metadata().map_err(|_| invalid())?;
        if !metadata.is_dir() || workspace::linked(&metadata) {
            return Err(invalid());
        }
        for entry in fs::read_dir(path).map_err(|_| invalid())? {
            let name = entry
                .map_err(|_| invalid())?
                .file_name()
                .into_string()
                .map_err(|_| invalid())?;
            let accepted = match folder {
                "tags" => name == "tags.json",
                "alarms" => name == "alarms.json",
                "scripts" => name.ends_with(".json") || name.ends_with(".py"),
                _ => name.ends_with(".json"),
            };
            if accepted {
                if !identifier(&name) {
                    return Err(invalid());
                }
                include(&format!("{folder}/{name}"))?;
            }
        }
    }
    Ok((
        digest(&serde_json::to_vec(&files).map_err(|_| invalid())?),
        files,
    ))
}

fn identifier(text: &str) -> bool {
    (1..=128).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

#[derive(Default)]
struct Impact {
    references: Vec<Value>,
    unresolved: Vec<Value>,
    declarations: usize,
}

struct Source<'a> {
    file: &'a str,
    files: &'a Files,
    tag: &'a str,
    result: &'a mut Impact,
}

fn resource_id(value: &Value) -> Result<&str> {
    value
        .as_str()
        .filter(|name| identifier(name))
        .ok_or_else(invalid)
}

fn entries(value: &Value) -> Result<&[Value]> {
    if value.is_null() {
        return Ok(&[]);
    }
    value.as_array().map(Vec::as_slice).ok_or_else(invalid)
}

// Accept only a complete, unescaped first argument. Python concatenates adjacent
// literals, so a closing quote alone does not establish the value of the path.
fn literal_path(arguments: &str) -> Option<&str> {
    let arguments = arguments.trim_start();
    let value = arguments
        .strip_prefix("path")
        .and_then(|tail| tail.trim_start().strip_prefix('='))
        .map_or(arguments, str::trim_start);
    let quote @ ('\'' | '"') = value.chars().next()? else {
        return None;
    };
    let (path, tail) = value[1..].split_once(quote)?;
    (!path.contains('\\') && tail.trim_start().starts_with([',', ')'])).then_some(path)
}

impl Source<'_> {
    fn emit(&mut self, id: &str, kind: &str, location: &str, unresolved: bool) -> Result<()> {
        if self.result.references.len() + self.result.unresolved.len() >= 1024
            || location.len() > 512
        {
            return Err(error(
                "impact_limit",
                "",
                "Narrow the source set before querying",
            ));
        }
        let item = json!({"resource_id":id,"kind":kind,"file":self.file,"location":location});
        if unresolved {
            self.result.unresolved.push(item);
        } else {
            self.result.references.push(item);
        }
        Ok(())
    }

    fn check(&mut self, id: &str, kind: &str, location: &str, path: &Value) -> Result<()> {
        match path.as_str() {
            Some(value) if value == self.tag => self.emit(id, kind, location, false),
            Some(value) if !value.contains(['$', '{', '*']) => Ok(()),
            _ => self.emit(id, kind, location, true),
        }
    }

    fn list(&mut self, id: &str, kind: &str, location: &str, paths: &Value) -> Result<()> {
        for (index, path) in entries(paths)?.iter().enumerate() {
            self.check(id, kind, &format!("{location}/{index}"), path)?;
        }
        Ok(())
    }

    fn component(&mut self, view: &str, location: &str, node: &Value) -> Result<()> {
        let id = format!("{view}/{}", resource_id(&node["id"])?);
        let props = &node["props"];
        if let Some(path) = props.get("tagPath") {
            self.check(&id, "view", &format!("{location}/props/tagPath"), path)?;
        }
        self.list(
            &id,
            "view",
            &format!("{location}/props/tagPaths"),
            &props["tagPaths"],
        )?;
        for (index, binding) in entries(&node["bindings"])?.iter().enumerate() {
            let source = &binding["source"];
            let pointer = format!("{location}/bindings/{index}/source");
            match source["kind"].as_str() {
                Some("tag") => {
                    self.check(&id, "binding", &format!("{pointer}/path"), &source["path"])?
                }
                Some("constant") => (),
                _ => self.emit(&id, "binding", &pointer, true)?,
            }
        }
        for (index, child) in entries(&node["children"])?.iter().enumerate() {
            self.component(view, &format!("{location}/children/{index}"), child)?;
        }
        Ok(())
    }

    fn declarations(&mut self, items: &Value, prefix: &str) -> Result<()> {
        for (index, item) in entries(items)?.iter().enumerate() {
            if item["path"].as_str().ok_or_else(invalid)? == self.tag {
                self.result.declarations += 1;
                self.emit(
                    self.tag,
                    "declaration",
                    &format!("{prefix}/{index}/path"),
                    false,
                )?;
                if !item["history"].is_null() {
                    self.emit(
                        self.tag,
                        "historian",
                        &format!("{prefix}/{index}/history"),
                        false,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn script(&mut self, script: &Value, location: &str) -> Result<()> {
        let id = resource_id(&script["id"])?;
        self.script_source(id, &format!("{location}/path"), &script["path"])?;
        for (index, trigger) in entries(&script["triggers"])?.iter().enumerate() {
            let prefix = format!("{location}/triggers/{index}");
            match trigger["kind"].as_str() {
                Some("on_tag_change") => self.check(
                    id,
                    "script_trigger",
                    &format!("{prefix}/path"),
                    &trigger["path"],
                )?,
                Some("scheduled_job") => self.list(
                    id,
                    "script_read",
                    &format!("{prefix}/reads"),
                    &trigger["reads"],
                )?,
                Some("on_timer" | "on_alarm" | "on_button_click") => (),
                _ => self.emit(id, "script_trigger", &prefix, true)?,
            }
        }
        Ok(())
    }

    fn script_source(&mut self, id: &str, location: &str, path: &Value) -> Result<()> {
        // Only match against files already captured. A manifest path is never opened.
        if let Some(path) = path.as_str()
            && path.ends_with(".py")
            && self.files.contains_key(&format!(
                "scripts/{}",
                path.strip_prefix("scripts/").unwrap_or(path)
            ))
        {
            return Ok(());
        }
        self.emit(id, "script_source", location, true)
    }

    fn python(&mut self, text: &str) -> Result<()> {
        // A literal candidate is useful for review, but aliases, computed paths and
        // Python syntax cannot be resolved soundly without a language front end.
        self.emit(self.file, "python_review", "/", true)?;
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            let expression = line
                .split_once('=')
                .filter(|(name, _)| identifier(name.trim()))
                .map_or(line, |(_, expression)| expression.trim());
            let Some(arguments) = [
                "system.tag.read(",
                "system.tag.write(",
                "@system.on_tag_change(",
                "system.on_tag_change(",
            ]
            .into_iter()
            .find_map(|prefix| expression.strip_prefix(prefix)) else {
                continue;
            };
            let location = format!("line:{}", index + 1);
            match literal_path(arguments) {
                Some(path) if path == self.tag => {
                    self.emit(self.file, "python_literal_candidate", &location, false)?
                }
                Some(_) => (),
                None => self.emit(self.file, "python_dynamic", &location, true)?,
            }
        }
        Ok(())
    }

    fn scan(&mut self, text: &str) -> Result<()> {
        if self.file.ends_with(".py") {
            return self.python(text);
        }
        if self.file == "project.toml" {
            let manifest: Value = toml::from_str(text).map_err(|_| invalid())?;
            self.declarations(&manifest["tags"], "/tags")?;
            if let Some(path) = manifest["report"].get("path") {
                self.script_source("report", "/report/path", path)?;
            }
            return self.list(
                "report",
                "report",
                "/report/tags",
                &manifest["report"]["tags"],
            );
        }
        if !self.file.ends_with(".json") {
            return Ok(());
        }
        let document: Value = serde_json::from_str(text).map_err(|_| invalid())?;
        if self.file.starts_with("views/") {
            return self.component(resource_id(&document["id"])?, "/root", &document["root"]);
        }
        let collection = |key: &str| {
            if document.is_array() {
                (&document, String::new())
            } else {
                (&document[key], format!("/{key}"))
            }
        };
        match self.file {
            pump::SOURCE => self.check(
                "pump",
                "spec_binding",
                "/pressure_binding",
                &document["pressure_binding"],
            )?,
            "mapping.json" => self.declarations(&document, "")?,
            "tags/tags.json" => {
                let (items, prefix) = collection("tags");
                self.declarations(items, &prefix)?;
            }
            "alarm-proposal.json" | "alarms/alarms.json" => {
                let (items, prefix) = collection("alarms");
                for (index, alarm) in entries(items)?.iter().enumerate() {
                    self.check(
                        resource_id(&alarm["id"])?,
                        "alarm",
                        &format!("{prefix}/{index}/tag_path"),
                        &alarm["tag_path"],
                    )?;
                }
            }
            "commands.json" | "commands.example.json" => {
                for (index, command) in entries(&document["commands"])?.iter().enumerate() {
                    let id = resource_id(&command["action"])?;
                    for key in ["request", "feedback", "permissive", "remote_mode"] {
                        if let Some(path) = command.get(key) {
                            self.check(id, "command", &format!("/commands/{index}/{key}"), path)?;
                        }
                    }
                }
            }
            "scripts/scripts.json" => {
                let (items, prefix) = collection("scripts");
                for (index, script) in entries(items)?.iter().enumerate() {
                    self.script(script, &format!("{prefix}/{index}"))?;
                }
            }
            file if file.starts_with("scripts/") => self.script(&document, "")?,
            _ => (),
        }
        Ok(())
    }
}

pub(super) fn run(args: &[&str], palettes: &Palettes) -> Result<Value> {
    let (root, tag, expected) = match args {
        [root, "--tag", tag] => (*root, *tag, None),
        [root, "--tag", tag, "--revision", expected] => (*root, *tag, Some(*expected)),
        _ => {
            return Err(error(
                "usage",
                "",
                "project impact DIR --tag PATH [--revision EXPECTED]",
            ));
        }
    };
    if tag.len() > 256
        || tag.trim() != tag
        || tag.chars().any(char::is_control)
        || tag
            .split('/')
            .any(|segment| matches!(segment, "" | "." | ".."))
    {
        return Err(error("tag_path", "", "Supply an exact project tag path"));
    }
    let (revision, files) = snapshot(Path::new(root), palettes)?;
    if expected.is_some_and(|expected| expected != revision) {
        let mut failure = error(
            "revision_mismatch",
            "",
            "Review the current revision before querying",
        );
        failure["revision"] = json!(revision);
        return Err(failure);
    }
    let mut result = Impact::default();
    for (file, text) in &files {
        Source {
            file,
            files: &files,
            tag,
            result: &mut result,
        }
        .scan(text)?;
    }
    if result.declarations > 1 {
        return Err(error("tag_ambiguous", "", "Duplicate tag declarations"));
    }
    if revision != snapshot(Path::new(root), palettes)?.0 {
        return Err(error(
            "workspace_changing",
            "",
            "Source changed during inspection",
        ));
    }
    if result.references.is_empty() {
        let mut failure = error(
            "tag_missing",
            "",
            "No exact declaration or static reference found",
        );
        failure["revision"] = json!(revision);
        failure["unresolved"] = Value::Array(result.unresolved);
        return Err(failure);
    }
    Ok(
        json!({"schema_version":1,"ok":true,"revision":revision,"tag":tag,"declared":result.declarations==1,"references":result.references,"unresolved":result.unresolved}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::write;
    use std::io::ErrorKind;
    use std::net::TcpListener;

    #[test]
    fn impact_does_not_dial_configured_drivers_or_follow_external_scripts() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        write(root.join("project.toml"), format!(
            "schema_version=1\nname='private'\n[[drivers]]\nid='mb'\ntype='modbus'\n[drivers.config]\nhost='{}'\nport={}\n[[tags]]\npath='mb/start'\n",
            address.ip(), address.port()
        )).unwrap();
        fs::create_dir(root.join("scripts")).unwrap();
        write(
            root.join("scripts/scripts.json"),
            r#"[{"id":"worker","path":"../private.py","triggers":[]}]"#,
        )
        .unwrap();
        let query = || {
            run(
                &[root.to_str().unwrap(), "--tag", "mb/start"],
                &Palettes::new(),
            )
        };
        let report = query().unwrap();
        assert_eq!(report["unresolved"][0]["kind"], "script_source");
        assert!(!report.to_string().contains("private"));
        assert!(!report.to_string().contains("127.0.0.1"));
        assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
        fs::create_dir(root.join("views")).unwrap();
        write(
            root.join("views/home.json"),
            json!({"id":"home","root":{"id":"signals","props":{"tagPaths":vec!["mb/start";1024]}}})
                .to_string(),
        )
        .unwrap();
        assert_eq!(query().unwrap_err()["code"], "impact_limit");
    }

    #[test]
    fn impact_exact_read_only_redacted_and_revision_bound() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        for folder in ["scripts", "views", "alarms"] {
            fs::create_dir(root.join(folder)).unwrap();
        }
        let manifest = r#"schema_version = 1
name = "private"
[[tags]]
path = "cell/run"
address = "private"
[tags.history]
rate_ms = 500
[[tags]]
path = "cell/running"
[report]
tags = ["cell/running","cell/run"]
"#;
        write(root.join("project.toml"), manifest).unwrap();
        write(root.join("commands.json"), r#"{"commands":[{"action":"cell.start","request":"cell/run","feedback":"cell/running"}]}"#).unwrap();
        write(
            root.join("alarms/alarms.json"),
            r#"[{"id":"warning","tag_path":"cell/run","message":"private"}]"#,
        )
        .unwrap();
        write(root.join("views/home.json"), r#"{"id":"home","root":{"id":"power","props":{"tagPaths":["cell/running","cell/run"]},"bindings":[{"source":{"kind":"tag","path":"cell/run"}},{"source":{"kind":"expression","code":"private"}}]}}"#).unwrap();
        write(root.join("scripts/scripts.json"), r#"[{"id":"calc","path":"calc.py","triggers":[{"kind":"on_tag_change","path":"cell/run"}]}]"#).unwrap();
        write(root.join("scripts/calc.py"), format!("open(r'{}','w')\nsystem.tag.write('cell/running', 'private')\nx = system.tag.read('cell/run')\nsystem.tag.read(dynamic)\n",root.join("executed").display())).unwrap();
        let before = snapshot(root, &Palettes::new()).unwrap();
        let query = |tag: &str, expected: &str| {
            run(
                &[root.to_str().unwrap(), "--tag", tag, "--revision", expected],
                &Palettes::new(),
            )
        };
        let result = query("cell/run", &before.0).unwrap();
        assert_eq!(result, query("cell/run", &before.0).unwrap());
        assert!(!result.to_string().contains("private"));
        assert_eq!(result["references"].as_array().unwrap().len(), 9);
        assert_eq!(result["unresolved"].as_array().unwrap().len(), 3);
        assert!(
            result["references"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["kind"] == "command" && item["location"] == "/commands/0/request")
        );
        assert_eq!(query("run", &before.0).unwrap_err()["code"], "tag_missing");
        assert_eq!(snapshot(root, &Palettes::new()).unwrap(), before);
        assert!(!root.join("executed").exists());
        assert_eq!(fs::read_dir(root).unwrap().count(), 5);
        write(
            root.join("project.toml"),
            format!("{manifest}\n[[tags]]\npath='cell/run'\n"),
        )
        .unwrap();
        assert_eq!(
            query("cell/run", &before.0).unwrap_err()["code"],
            "revision_mismatch"
        );
        assert_eq!(
            query("cell/run", &snapshot(root, &Palettes::new()).unwrap().0).unwrap_err()["code"],
            "tag_ambiguous"
        );
    }

    #[test]
    fn impact_preserves_simulation_revision() {
        let directory = tempfile::tempdir().unwrap();
        let project = pump::generate(r#"{"schema_version":1,"name":"Flow","tanks":["A","B"],"pumps":["P1","P2","P3"],"speed_pct":50,"pressure_limit_kpa":400,"pressure_binding":"header/pressure"}"#,pump::SOURCE).unwrap();
        let root = directory.path().join("project");
        project.write(&root, &[]).unwrap();
        let result = run(
            &[root.to_str().unwrap(), "--tag", "header/pressure"],
            &Palettes::new(),
        )
        .unwrap();
        assert_eq!(result["revision"], project.revision);
        assert_eq!(result["references"].as_array().unwrap().len(), 3);
        assert_eq!(
            result["references"][1],
            json!({
                "file":"pump.spec.json","resource_id":"pump","kind":"spec_binding","location":"/pressure_binding"
            })
        );
    }
}
