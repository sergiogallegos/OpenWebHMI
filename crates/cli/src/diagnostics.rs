//! Collect a revision-pinned, read-only diagnostic snapshot.
use crate::{Result, digest, error, gateway::Gateway};
use serde_json::{Value, json};
use uuid::Uuid;

fn invalid() -> Value {
    error("gateway_reply", "", "Invalid gateway diagnostics response")
}

fn rejected(code: &str) -> Value {
    match code {
        "permission_denied" => error("gateway_auth", "", "Gateway diagnostic access denied"),
        "revision_conflict" => error(
            "revision_conflict",
            "",
            "Review the active version and generation before collecting again",
        ),
        "too_large" => error(
            "diagnostics_limit",
            "",
            "Diagnostic snapshot exceeds the slot limit",
        ),
        "unavailable" => error(
            "diagnostics_unavailable",
            "",
            "Gateway diagnostics unavailable",
        ),
        _ => invalid(),
    }
}

fn slots<'a>(report: &'a Value, field: &str) -> Result<Option<&'a [Value]>> {
    match report.get(field) {
        Some(Value::Null) => Ok(None),
        Some(Value::Array(values)) if values.len() <= 256 => Ok(Some(values)),
        Some(Value::Array(_)) => Err(rejected("too_large")),
        _ => Err(invalid()),
    }
}

fn report(
    reply: &Value,
    request_id: &str,
    project_id: &str,
    endpoint: &str,
    version: u64,
    generation: u64,
) -> Result<Value> {
    if reply["kind"] != "project.diagnostics_result"
        || reply["request_id"] != request_id
        || reply["project_id"] != project_id
    {
        return Err(invalid());
    }
    match reply.get("error") {
        Some(Value::String(code)) => return Err(rejected(code)),
        Some(Value::Null) => {}
        _ => return Err(invalid()),
    }
    let source = &reply["report"];
    if source["version"].as_u64().ok_or_else(invalid)? != version
        || source["generation"].as_u64().ok_or_else(invalid)? != generation
    {
        return Err(rejected("revision_conflict"));
    }
    let observed_at_ms = source["observed_at_ms"].as_u64().ok_or_else(invalid)?;
    let mut diagnostics = Vec::new();
    let mut summary = Vec::new();
    // Never forward gateway objects. Future fields may include site-specific data.
    let drivers = if let Some(entries) = slots(source, "drivers")? {
        let mut drivers = Vec::with_capacity(entries.len());
        let mut offline = 0;
        for (slot, entry) in entries.iter().enumerate() {
            let connected = entry.as_bool().ok_or_else(invalid)?;
            if !connected {
                diagnostics.push(json!({"code":"driver_disconnected","slot":slot}));
                offline += 1;
            }
            drivers.push(json!({"slot":slot,"connected":connected}));
        }
        summary.push(format!("offline drivers {offline}/{}", entries.len()));
        Value::Array(drivers)
    } else {
        diagnostics.push(json!({"code":"drivers_unavailable"}));
        summary.push("driver status unavailable".to_owned());
        Value::Null
    };
    let signals = if let Some(entries) = slots(source, "signals")? {
        let mut signals = Vec::with_capacity(entries.len());
        let mut degraded = 0;
        for (slot, entry) in entries.iter().enumerate() {
            let changes = entry["changes"].as_u64().ok_or_else(invalid)?;
            let quality = match entry.get("quality") {
                Some(Value::Null) => None,
                Some(Value::String(value))
                    if matches!(value.as_str(), "good" | "bad" | "uncertain" | "stale") =>
                {
                    Some(value.as_str())
                }
                _ => return Err(invalid()),
            };
            if quality != Some("good") {
                diagnostics.push(
                    json!({"code":format!("signal_{}",quality.unwrap_or("missing")),"slot":slot}),
                );
                degraded += 1;
            }
            signals.push(json!({"slot":slot,"quality":quality,"changes":changes}));
        }
        summary.push(format!(
            "degraded or missing signals {degraded}/{}",
            entries.len()
        ));
        Value::Array(signals)
    } else {
        diagnostics.push(json!({"code":"signals_unavailable"}));
        summary.push("signal quality unavailable".to_owned());
        Value::Null
    };
    let script_failures = match source.get("script_failures") {
        Some(Value::Null) => {
            diagnostics.push(json!({"code":"script_failures_unavailable"}));
            summary.push("script failure count unavailable".to_owned());
            None
        }
        Some(value) => {
            let count = value.as_u64().ok_or_else(invalid)?;
            if count > 0 {
                diagnostics.push(json!({"code":"script_failures"}));
            }
            summary.push(format!("script failures {count}"));
            Some(count)
        }
        None => return Err(invalid()),
    };
    let target_id = digest(format!("{endpoint}\0{project_id}").as_bytes());
    Ok(json!({
        "kind":"openwebhmi.diagnostics", "schema_version":1,
        "target_id":target_id, "version":version, "generation":generation, "observed_at_ms":observed_at_ms,
        "drivers":drivers, "signals":signals, "script_failures":script_failures,
        "summary": summary.join(", "), "diagnostics":diagnostics
    }))
}

pub(super) fn run(args: &[&str]) -> Result<Value> {
    let usage = || {
        error(
            "usage",
            "",
            "Expected gateway diagnostics PROJECT --version N --generation N",
        )
    };
    let [project_id, "--version", version, "--generation", generation] = args else {
        return Err(usage());
    };
    if !(1..=128).contains(&project_id.len())
        || !project_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(usage());
    }
    let version = version.parse::<u64>().map_err(|_| usage())?;
    let generation = generation.parse::<u64>().map_err(|_| usage())?;
    let request_id = Uuid::new_v4().to_string();
    let mut gateway = Gateway::connect()?;
    let reply = gateway.request(json!({"kind":"project.diagnostics","project_id":project_id,
        "request_id":request_id,"version":version,"generation":generation}))?;
    report(
        &reply,
        &request_id,
        project_id,
        gateway.endpoint(),
        version,
        generation,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply() -> Value {
        json!({
            "kind":"project.diagnostics_result", "request_id":"request", "project_id":"private-project",
            "error":null, "report":{
                "version":1,"generation":2,"observed_at_ms":1234,
                "drivers":[true,false],"signals":[
                    {"quality":"good","changes":0,"value":"private-value"},
                    {"quality":null,"changes":0},
                    {"quality":"uncertain","changes":1},
                    {"quality":"stale","changes":3},
                    {"quality":"bad","changes":2}
                ],
                "script_failures":4, "script_source":"private-script", "token":"private-token"
            }
        })
    }

    fn check(reply: &Value) -> Result<Value> {
        report(
            reply,
            "request",
            "private-project",
            "wss://private-endpoint/",
            1,
            2,
        )
    }

    #[test]
    fn diagnostics_export_only_bounded_observations() {
        let output = check(&reply()).unwrap();
        assert!(!output.to_string().contains("private"));
        assert_eq!(output["target_id"].as_str().unwrap().len(), 43);
        assert_eq!(output["drivers"][1], json!({"slot":1,"connected":false}));
        assert_eq!(
            output["signals"][3],
            json!({"slot":3,"quality":"stale","changes":3})
        );
        assert_eq!(output["script_failures"], 4);
        assert_eq!(output["observed_at_ms"], 1234);
        assert!(
            output["diagnostics"]
                .as_array()
                .unwrap()
                .contains(&json!({"code":"signal_missing","slot":1}))
        );
        let mut input = reply();
        for field in ["drivers", "signals", "script_failures"] {
            input["report"][field] = Value::Null;
        }
        let unavailable = check(&input).unwrap();
        assert_eq!(unavailable["diagnostics"].as_array().unwrap().len(), 3);
        assert!(
            unavailable["summary"]
                .as_str()
                .unwrap()
                .contains("unavailable")
        );
    }

    #[test]
    fn diagnostics_reject_untrusted_or_stale_replies() {
        for (field, value, code) in [
            ("/error", json!("permission_denied"), "gateway_auth"),
            ("/error", json!("private-server-message"), "gateway_reply"),
            ("/request_id", json!("private-id"), "gateway_reply"),
            ("/project_id", json!("wrong"), "gateway_reply"),
            ("/report/version", json!(2), "revision_conflict"),
            ("/report/generation", json!(3), "revision_conflict"),
            (
                "/report/signals/0/quality",
                json!("private-quality"),
                "gateway_reply",
            ),
            ("/report/drivers/0", json!("private-host"), "gateway_reply"),
            (
                "/report/script_failures",
                json!("private-text"),
                "gateway_reply",
            ),
        ] {
            let mut input = reply();
            *input.pointer_mut(field).unwrap() = value;
            let failure = check(&input).unwrap_err();
            assert_eq!(failure["code"], code, "{field}");
            assert!(!failure.to_string().contains("private"));
        }
    }

    #[test]
    fn diagnostics_limit_each_slot_list_before_export() {
        let mut input = reply();
        input["report"]["drivers"] = json!(vec![false; 256]);
        input["report"]["signals"] =
            json!(vec![json!({"quality":"uncertain","changes":u64::MAX}); 256]);
        assert!(check(&input).unwrap().to_string().len() < 65536);
        for field in ["drivers", "signals"] {
            let mut oversized = input.clone();
            oversized["report"][field]
                .as_array_mut()
                .unwrap()
                .push(Value::Null);
            assert_eq!(check(&oversized).unwrap_err()["code"], "diagnostics_limit");
        }
    }
}
