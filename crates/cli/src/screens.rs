//! Review an existing gateway's screen text offline and stage an exact revision.
use crate::{
    Result, digest, error,
    gateway::{self, Gateway},
    read_limited,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashSet, path::Path};
use tempfile::NamedTempFile;
use uuid::Uuid;

const KIND: &str = "openwebhmi.screen-draft";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    schema_version: u32,
    kind: String,
    gateway: String,
    project_id: String,
    version: u64,
    generation: u64,
    managed: bool,
    from_draft: bool,
    published_views: Vec<Value>,
    base_views: Vec<Value>,
    base_id: String,
    views: Vec<Value>,
}

fn invalid() -> Value {
    error(
        "screen_draft",
        "",
        "Expected a pulled screen draft. Only titles and unbound Label text can change",
    )
}

fn conflict() -> Value {
    error(
        "revision_conflict",
        "",
        "Gateway state changed. Pull to a new file and review again",
    )
}

fn identifier(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn encoded(value: impl Serialize) -> Result<Vec<u8>> {
    serde_json::to_vec(&value).map_err(|_| invalid())
}

impl Draft {
    fn baseline(&self) -> Result<String> {
        Ok(digest(&encoded((
            self.schema_version,
            &self.kind,
            &self.gateway,
            &self.project_id,
            self.version,
            self.generation,
            self.managed,
            self.from_draft,
            &self.published_views,
            &self.base_views,
        ))?))
    }
    fn review_id(&self) -> Result<String> {
        Ok(digest(&encoded(("stage", &self.base_id, &self.views))?))
    }
    fn load(file: &str) -> Result<Self> {
        let text = read_limited(Path::new(file), file, 8 * 1024 * 1024)?;
        let draft: Self =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| invalid())?;
        if draft.kind != KIND
            || draft.schema_version != 1
            || !identifier(&draft.project_id)
            || gateway::parse_endpoint(&draft.gateway)? != draft.gateway
            || draft.baseline()? != draft.base_id
            || (!draft.from_draft && draft.base_views != draft.published_views)
        {
            return Err(invalid());
        }
        compare(&draft.published_views, &draft.base_views)?;
        Ok(draft)
    }
    fn summary(&self, action: &str) -> Value {
        json!({"action":action,"gateway":self.gateway,"project_id":self.project_id,"version":self.version,
            "generation":self.generation,"from_draft":self.from_draft,"managed":self.managed,"simulation":false})
    }
}

fn compare(before: &[Value], after: &[Value]) -> Result<Vec<Value>> {
    if !(1..=128).contains(&before.len())
        || before.len() != after.len()
        || encoded(before)?.len() > 512 * 1024
        || encoded(after)?.len() > 512 * 1024
    {
        return Err(invalid());
    }
    let mut changes = Vec::new();
    let mut ids = HashSet::new();
    for (original, candidate) in before.iter().zip(after) {
        let id = original["id"].as_str().ok_or_else(invalid)?;
        if !identifier(id)
            || !ids.insert(id)
            || original["schema_version"] != 1
            || [original, candidate].iter().any(|view| {
                view["title"]
                    .as_str()
                    .is_none_or(|title| title.trim().is_empty())
            })
        {
            return Err(invalid());
        }
        // Reconstruct the only permitted mutations, then compare the entire document.
        let mut expected = original.clone();
        if original["title"] != candidate["title"] {
            changes.push(json!({"view_id":id,"component_id":null,"field":"title","before":original["title"],"after":candidate["title"]}));
            expected["title"] = candidate["title"].clone();
        }
        compare_node(
            id,
            &mut expected["root"],
            &candidate["root"],
            &mut HashSet::new(),
            &mut changes,
        )?;
        if expected != *candidate {
            return Err(invalid());
        }
    }
    Ok(changes)
}

fn compare_node<'a>(
    view: &str,
    expected: &mut Value,
    candidate: &'a Value,
    ids: &mut HashSet<&'a str>,
    changes: &mut Vec<Value>,
) -> Result<()> {
    let id = candidate["id"].as_str().ok_or_else(invalid)?;
    let bindings = expected["bindings"].as_array().ok_or_else(invalid)?;
    if id.trim().is_empty()
        || !ids.insert(id)
        || expected["kind"].as_str().is_none_or(str::is_empty)
    {
        return Err(invalid());
    }
    let old = &expected["props"]["text"];
    let new = &candidate["props"]["text"];
    if old != new {
        if expected["kind"] != "Label"
            || !old.is_string()
            || !new.is_string()
            || bindings.iter().any(|binding| binding["prop"] == "text")
        {
            return Err(invalid());
        }
        changes.push(
            json!({"view_id":view,"component_id":id,"field":"text","before":old,"after":new}),
        );
        expected["props"]["text"] = new.clone();
    }
    let children = expected["children"].as_array_mut().ok_or_else(invalid)?;
    let proposed = candidate["children"].as_array().ok_or_else(invalid)?;
    for (child, updated) in children.iter_mut().zip(proposed) {
        compare_node(view, child, updated, ids, changes)?;
    }
    Ok(())
}

fn revision(client: &mut Gateway, id: &str, stage: Option<&Draft>) -> Result<Value> {
    let request_id = Uuid::new_v4().to_string();
    let (action, version, generation, views) = match stage {
        Some(draft) => ("stage", draft.version, draft.generation, Some(&draft.views)),
        None => ("review", 0, 0, None),
    };
    let uncertain = || {
        if stage.is_some() {
            error(
                "stage_unconfirmed",
                "",
                "Stage result unknown. Pull again before any further submission",
            )
        } else {
            error("gateway_reply", "", "Invalid revision response")
        }
    };
    let reply = client
        .request(
            json!({"kind":"project.revision","project_id":id,"request_id":request_id,
        "action":action,"version":version,"generation":generation,"views":views}),
        )
        .map_err(|reason| {
            if reason["code"] == "gateway_reply" {
                uncertain()
            } else {
                reason
            }
        })?;
    if reply["kind"] != "project.revision_result"
        || reply["request_id"] != request_id
        || reply["project_id"] != id
    {
        return Err(uncertain());
    }
    if let Some(message) = reply["error"].as_str() {
        return Err(match message {
            "permission denied" => error("gateway_auth", "", "Screen author permission required"),
            message if message.starts_with("Revision conflict") => conflict(),
            _ => error(
                "revision_rejected",
                "",
                "Gateway rejected the screen revision. Review the current project and deployment mode",
            ),
        });
    }
    let state = &reply["state"];
    if reply.get("error") != Some(&Value::Null)
        || !state["version"].is_u64()
        || !state["generation"].is_u64()
        || !state["managed"].is_boolean()
        || state
            .get("draft")
            .is_none_or(|draft| !draft.is_null() && !draft.is_array())
    {
        return Err(uncertain());
    }
    if let Some(draft) = stage
        && (state["version"] != version
            || state["generation"].as_u64() != generation.checked_add(1)
            || state["draft"].as_array() != Some(&draft.views))
    {
        return Err(uncertain());
    }
    Ok(state.clone())
}

fn fetch(client: &mut Gateway, id: &str) -> Result<Draft> {
    let reply = client.request(json!({"kind":"project.load","project_id":id}))?;
    let project = &reply["project"];
    let version = reply["version"].as_u64().ok_or_else(invalid)?;
    if reply["kind"] != "project.snapshot"
        || project["id"] != id
        || project["version"] != version
        || project["schema_version"] != 1
        || project["scripts"]
            .as_array()
            .is_none_or(|scripts| !scripts.is_empty())
    {
        return Err(error(
            "screen_project",
            "",
            "Expected a schema 1 project without scripts",
        ));
    }
    let state = revision(client, id, None)?;
    if state["version"] != version {
        return Err(conflict());
    }
    let published = project["views"].as_array().ok_or_else(invalid)?;
    let existing = state["draft"].as_array();
    let base = existing.unwrap_or(published);
    compare(published, base)?;
    let mut draft = Draft {
        schema_version: 1,
        kind: KIND.into(),
        gateway: client.endpoint().into(),
        project_id: id.into(),
        version,
        generation: state["generation"].as_u64().ok_or_else(invalid)?,
        managed: state["managed"].as_bool().ok_or_else(invalid)?,
        from_draft: existing.is_some(),
        published_views: published.clone(),
        base_views: base.clone(),
        base_id: String::new(),
        views: base.clone(),
    };
    draft.base_id = draft.baseline()?;
    Ok(draft)
}

pub(super) fn pull(id: &str, file: &str) -> Result<Value> {
    if !identifier(id) {
        return Err(error("project_id", "", "Invalid project identifier"));
    }
    let draft = fetch(&mut Gateway::connect()?, id)?;
    let path = Path::new(file);
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let failure = |reason: std::io::Error| error("create", file, reason);
    let mut temporary = NamedTempFile::new_in(parent).map_err(failure)?;
    serde_json::to_writer(&mut temporary, &draft)
        .map_err(|reason| error("create", file, reason))?;
    temporary
        .persist_noclobber(path)
        .map_err(|reason| failure(reason.error))?;
    Ok(draft.summary("pull"))
}

pub(super) fn changes(file: &str) -> Result<Value> {
    let draft = Draft::load(file)?;
    let mut report = draft.summary("changes");
    let changes = compare(&draft.base_views, &draft.views)?;
    report["changed"] = json!(!changes.is_empty());
    report["changes"] = Value::Array(changes);
    report["against_published"] = Value::Array(compare(&draft.published_views, &draft.views)?);
    report["review_id"] = json!(draft.review_id()?);
    Ok(report)
}

fn reviewed_draft(file: &str, reviewed: &str) -> Result<Draft> {
    let draft = Draft::load(file)?;
    if draft.review_id()? != reviewed {
        return Err(error("review_mismatch", file, "Review these edits again"));
    }
    if compare(&draft.base_views, &draft.views)?.is_empty() {
        return Err(error("no_changes", file, "No screen edits to stage"));
    }
    if gateway::endpoint()? != draft.gateway {
        return Err(error(
            "gateway_mismatch",
            file,
            "Use the gateway the draft came from",
        ));
    }
    Ok(draft)
}

pub(super) fn reconcile(file: &str, reviewed: &str) -> Result<Value> {
    let draft = reviewed_draft(file, reviewed)?;
    let current = fetch(&mut Gateway::connect()?, &draft.project_id)?;
    // This is an observation of the shared draft. Identical text does not identify its author.
    let status = if current.base_id == draft.base_id {
        "baseline_unchanged"
    } else if current.version == draft.version
        && current.managed == draft.managed
        && Some(current.generation) == draft.generation.checked_add(1)
        && current.published_views == draft.published_views
        && current.from_draft
        && current.base_views == draft.views
    {
        "draft_matches"
    } else {
        "diverged"
    };
    let mut report = current.summary("reconcile");
    report["status"] = json!(status);
    report["review_id"] = json!(reviewed);
    report["reviewed_version"] = json!(draft.version);
    report["reviewed_generation"] = json!(draft.generation);
    Ok(report)
}

pub(super) fn submit(file: &str, reviewed: &str) -> Result<Value> {
    let draft = reviewed_draft(file, reviewed)?;
    let mut client = Gateway::connect()?;
    if fetch(&mut client, &draft.project_id)?.base_id != draft.base_id {
        return Err(conflict());
    }
    let state = revision(&mut client, &draft.project_id, Some(&draft))?;
    let mut receipt = draft.summary("stage");
    receipt["review_id"] = json!(reviewed);
    receipt["generation"] = state["generation"].clone();
    receipt["published"] = json!(false);
    Ok(receipt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn example() -> Draft {
        let views = vec![json!({"id":"home","schema_version":1,"title":"Overview",
        "root":{"kind":"Container","id":"root","bindings":[],"children":[
            {"kind":"Label","id":"caption","props":{"text":"Line 1"},"bindings":[],"children":[]},
            {"kind":"Label","id":"signal","props":{"text":"Speed"},"bindings":[{"prop":"text"}],"children":[]}
        ]}})];
        let mut draft = Draft {
            schema_version: 1,
            kind: KIND.into(),
            gateway: "wss://example.invalid/".into(),
            project_id: "demo".into(),
            version: 1,
            generation: 2,
            managed: false,
            from_draft: false,
            published_views: views.clone(),
            base_views: views.clone(),
            base_id: String::new(),
            views,
        };
        draft.base_id = draft.baseline().unwrap();
        draft
    }

    #[test]
    fn offline_review_separates_pending_and_new_edits() {
        let mut draft = example();
        draft.from_draft = true;
        draft.published_views[0]["title"] = json!("Published");
        draft.base_id = draft.baseline().unwrap();
        draft.views[0]["root"]["children"][0]["props"]["text"] = json!("Line 2");
        let file = NamedTempFile::new().unwrap();
        let path = file.path().to_str().unwrap();
        fs::write(path, encoded(&draft).unwrap()).unwrap();
        let report = changes(path).unwrap();
        assert_eq!(
            report["changes"],
            json!([{"view_id":"home","component_id":"caption","field":"text","before":"Line 1","after":"Line 2"}])
        );
        assert_eq!(report["against_published"].as_array().unwrap().len(), 2);
        for pointer in [
            "/root/children/1/props/text",
            "/root/children/0/id",
            "/root/kind",
            "/root/bindings",
            "/title",
        ] {
            let mut edited = draft.views.clone();
            *edited[0].pointer_mut(pointer).unwrap() = json!(" ");
            assert!(compare(&draft.base_views, &edited).is_err());
        }
    }

    #[test]
    fn offline_review_rejects_credentials_even_in_rehashed_files() {
        let mut draft = example();
        draft.gateway = "wss://example.invalid/?token=private".into();
        draft.base_id = draft.baseline().unwrap();
        let file = NamedTempFile::new().unwrap();
        fs::write(file.path(), encoded(draft).unwrap()).unwrap();
        let reason = changes(file.path().to_str().unwrap()).unwrap_err();
        assert!(!reason.to_string().contains("private"));
    }
}
