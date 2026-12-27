//! Three-way reconciliation of validated simulation sources.
use crate::{Blueprint, Palettes, Project, Result, SOURCE, diff, error, pump};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) fn reconcile(
    ancestor: &Project,
    current: &Project,
    proposed: &Project,
    palettes: &Palettes,
) -> Result<(Project, Value)> {
    let (file, sources) = match (&ancestor.blueprint, &current.blueprint, &proposed.blueprint) {
        (Blueprint::Machine(a), Blueprint::Machine(b), Blueprint::Machine(c)) => {
            (SOURCE, [a, b, c].map(|machine| json!(machine)))
        }
        (Blueprint::Pump(a), Blueprint::Pump(b), Blueprint::Pump(c)) => {
            (pump::SOURCE, [a, b, c].map(|pump| json!(pump)))
        }
        _ => {
            return Err(error(
                "incompatible",
                "",
                "Merge revisions of the same template",
            ));
        }
    };
    let mut conflicts = Vec::new();
    let merged = combine(sources.each_ref().map(Some), "", &mut conflicts);
    let Some(source) = merged.filter(|_| conflicts.is_empty()) else {
        let mut failure = error(
            "conflict",
            file,
            "Resolve overlapping edits and retry with the same ancestor",
        );
        failure["conflicts"] = json!(conflicts);
        failure["ancestor_revision"] = json!(ancestor.revision);
        failure["base_revision"] = json!(current.revision);
        failure["proposed_revision"] = json!(proposed.revision);
        return Err(failure);
    };
    let candidate = match &current.blueprint {
        Blueprint::Machine(_) => Project::generate(
            serde_json::from_value(source).map_err(|reason| error("spec", file, reason))?,
            palettes,
        )?,
        Blueprint::Pump(_) => pump::generate(&source.to_string(), file)?,
    };
    let mut report = diff(current, &candidate)?;
    report["ancestor_revision"] = json!(ancestor.revision);
    report["proposed_revision"] = json!(proposed.revision);
    Ok((candidate, report))
}

fn combine(
    versions: [Option<&Value>; 3],
    path: &str,
    conflicts: &mut Vec<String>,
) -> Option<Value> {
    let [ancestor, current, proposed] = versions;
    if current == proposed || proposed == ancestor {
        return current.cloned();
    }
    if current == ancestor {
        return proposed.cloned();
    }
    if let [
        Some(Value::Object(a)),
        Some(Value::Object(b)),
        Some(Value::Object(c)),
    ] = versions
    {
        let objects = [a, b, c];
        let keys = objects
            .iter()
            .flat_map(|object| object.keys())
            .collect::<BTreeSet<_>>();
        let mut result = json!({});
        for key in keys {
            let fields = objects.map(|object| object.get(key));
            if let Some(value) = combine(fields, &format!("{path}/{key}"), conflicts) {
                result[key] = value;
            }
        }
        return Some(result);
    }
    if let [
        Some(Value::Array(a)),
        Some(Value::Array(b)),
        Some(Value::Array(c)),
    ] = versions
        && (path == "/stations" || path.ends_with("/equipment"))
    {
        // Order determines page and device placement. Never invent an order when
        // both editors independently changed the sequence of stable IDs.
        let lists = [a, b, c];
        let [original, local, incoming] = lists.map(|items| {
            items
                .iter()
                .filter_map(|item| item["id"].as_str())
                .collect::<Vec<_>>()
        });
        let order = if local == original { &incoming } else { &local };
        if local != incoming && local != original && incoming != original {
            conflicts.push(format!("{path}/@order"));
        }
        let mut result = Vec::new();
        // Visit removed IDs too, so a deletion cannot hide an edit.
        for id in order
            .iter()
            .chain(original.iter().filter(|id| !order.contains(id)))
        {
            let items = lists.map(|list| list.iter().find(|item| item["id"] == *id));
            if let Some(item) = combine(items, &format!("{path}/{id}"), conflicts) {
                result.push(item);
            }
        }
        return Some(Value::Array(result));
    }
    conflicts.push(path.to_owned());
    None
}
