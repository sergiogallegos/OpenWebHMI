//! Inspect an OpenWebHMI audit-log chain without opening it for writes.

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use openwebhmi_audit_log::AuditLog;

const USAGE: &str = "Usage: audit-verify <path-to-audit-db> [--audit-hmac-key <key>]
Prefer OPENWEBHMI_AUDIT_HMAC_KEY to keep the key out of process listings.
Without a key, only linkage is checked. Authenticity cannot be verified.";

fn main() -> ExitCode {
    match run() {
        Ok(status) => status,
        Err(error) => {
            eprintln!("ERROR: {error:#}");
            ExitCode::from(2)
        }
    }
}

fn run() -> anyhow::Result<ExitCode> {
    let mut arguments = env::args_os().skip(1);
    let mut path = None;
    let mut key = None;
    while let Some(argument) = arguments.next() {
        if argument == "--help" || argument == "-h" {
            println!("{USAGE}");
            return Ok(ExitCode::SUCCESS);
        }
        if argument == "--audit-hmac-key" {
            ensure!(key.is_none(), "{USAGE}");
            key = Some(arguments.next().context(USAGE)?);
        } else if let Some(value) = argument
            .to_str()
            .and_then(|value| value.strip_prefix("--audit-hmac-key="))
        {
            ensure!(key.is_none(), "{USAGE}");
            key = Some(value.into());
        } else {
            ensure!(
                path.is_none() && !argument.to_string_lossy().starts_with('-'),
                "{USAGE}"
            );
            path = Some(PathBuf::from(argument));
        }
    }
    let path = path.context(USAGE)?;
    let key = key.or_else(|| env::var_os("OPENWEBHMI_AUDIT_HMAC_KEY"));
    let key = key
        .as_deref()
        .map(|value| value.to_str().context("audit HMAC key must be valid UTF-8"))
        .transpose()?
        .map(str::as_bytes);

    match AuditLog::verify_file(path, key)? {
        Ok(count) => {
            match key {
                None => println!(
                    "{count} entries checked: linkage OK; authenticity not verified (no key)"
                ),
                Some(_) if count == 0 => println!("Empty audit log. No entries to authenticate."),
                Some(_) => println!("{count} entries verified with HMAC-SHA256"),
            }
            Ok(ExitCode::SUCCESS)
        }
        Err(error) => {
            if error.first_bad_id == 0 && key.is_some() {
                println!("BROKEN retention boundary. Check the audit key and database integrity.");
            } else if key.is_some() {
                println!(
                    "BROKEN at id {}. Check the audit key and database integrity.",
                    error.first_bad_id
                );
            } else {
                println!(
                    "BROKEN at id {}. Linkage failed; authenticity not verified (no key).",
                    error.first_bad_id
                );
            }
            Ok(ExitCode::FAILURE)
        }
    }
}
