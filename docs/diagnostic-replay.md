# Diagnose a gateway and reproduce a stale pressure binding

## Collect a read-only report

Select the intended gateway with `OWHMI_GATEWAY` and use a Designer or
Administrator session in `OWHMI_TOKEN`. Use WSS or a numeric loopback WS
address. The [screen revision workflow](screen-revisions.md) also describes
password login. Obtain the **active version and generation** from a trusted
review of that project. An unpublished draft changes the generation too.
Replace both example numbers with the reviewed pair.

```powershell
owhmi gateway diagnostics phase1-demo --version 4 --generation 0
```

The CLI writes one JSON object to standard output. Keep it local. Check
`ok` and read `summary` first. Exit 2 means the collection failed. A
`revision_conflict` calls for a fresh review. Never change the pin just to
make a report pass. `gateway_auth` can indicate a wrong project, expired
session or insufficient permissions. The gateway must have loaded this
project from the same store with `--project`. A preview connection cannot
collect. Linux Python live-switch mode returns `diagnostics_unavailable`.
The separate HTTP probe listener is optional.

The schema 1 `openwebhmi.diagnostics` report contains these fields.

| Fields | Meaning |
|---|---|
| `target_id`, `version`, `generation` | URL-safe SHA-256 fingerprint of the normalized endpoint, a zero byte and the project ID, followed by the two revision counters as separate fields. The fingerprint helps compare reports and is independent of the offline target profile UUID. |
| `observed_at_ms` | Gateway time in milliseconds since the Unix epoch. The revision is held stable during sampling. Individual live signals can update concurrently. |
| `drivers` | Zero-based slots in driver ID order using the [gateway health checks](architecture.md#gateway-observability), including the read-only monitor. |
| `signals` | Zero-based slots in exact tag path order. Quality is `good`, `uncertain`, `stale`, `bad` or null before the first observation. `changes` counts transitions since that path's first sample in this tag store. |
| `script_failures` | Count of script error events for the selected project since monitoring started. A missing host, closed event channel or missed events leave this null. |
| `diagnostics`, `summary` | Codes such as `signal_missing` or `driver_disconnected` with affected slots, and a readable summary. Null inputs mean unavailable. |

The two arrays each have a 256-slot limit. Larger reports fail with
`diagnostics_limit` instead of returning a partial list. Compare slots only
against the same reviewed configuration. Counts can span revisions and
reset on restart. Collection inspects existing state without polling a PLC,
running a script, acknowledging an alarm or opening an edit. It cannot
publish, activate or roll back anything.

## Inspect tag impact offline

Use a local source tree. No credentials or running gateway are required.

```powershell
$project = 'examples/projects/phase1-demo'
$impact = owhmi project impact $project --tag rockwell-1/Pressure | ConvertFrom-Json
$impact.references
$impact.unresolved
owhmi project impact $project --tag rockwell-1/Pressure --revision $impact.revision
```

Each finding identifies the resource, reference kind, file and location.
Match the complete path, including case. Duplicate declarations fail with
`tag_ambiguous`. A changed source pin fails with `revision_mismatch`.
Inspect unresolved findings manually before renaming anything. The query
checks view properties and bindings, alarm and history settings, tag
declarations, in-tree command files, script triggers and report inputs.
Python is never executed. Simple literal calls are candidates only.
Dynamic bindings, missing script sources and opaque Python require review.
Even a `tag_missing` result includes the source revision and unresolved
locations. Review those [call sites and generated project bindings](agent-projects.md#check-where-a-tag-is-used-before-editing)
before concluding that a tag is unused.

Generated projects use the existing CLI revision. For a regular project
the pin covers the sorted JSON map of scanned source files with normalized
line endings. Limits are 256 files, 1 MiB per file, 8 MiB total and 1,024
findings. SQLite overlays and external command policies are outside this
scan. File names, resource IDs and the queried path are visible locally.

## Offline example

Start with a synthetic [pump station](pump-station.md). During a station
rename, a draft retained the obsolete pressure path `header/pressure_legacy`.
The maintenance display expects the simulated `header/pressure` signal in kPa.

For a real incident, use the authorized diagnostic report to identify the
affected gateway version and generation. Check the corresponding reviewed
source locally before preparing a sanitized example. A missing signal alone
cannot identify an obsolete path. This example models a **source mismatch**.
It does not import live samples, infer a mapping from an anonymous slot or
recreate a PLC outage. The offline revision IDs below identify generated
project contents, separate from gateway version and generation.

## Reproduce the failure

Run PowerShell 7 from the repository root with the debug CLI built. Inspect
the [stale source](../examples/diagnostic-replay/stale-pump.json) without
creating a project.

```powershell
$cli = './target/debug/owhmi.exe'
$source = 'examples/diagnostic-replay/stale-pump.json'
& $cli project plan --pump $source
```

Expect exit 2, code `binding` and the message
`pressure_binding must reference header/pressure (kPa)`. Validation fails
before the generator assigns a revision. Preserve the failing source.

## Prepare a separate candidate

The [reviewed simulation](../examples/authoring/pump.json) establishes the
pressure path. Change only that field in a scratch copy. These preparation
steps create files under a fresh directory in `target`. No gateway, driver,
project script or installation target participates.

```powershell
$work = New-Item -ItemType Directory -Path "target/replay-$([guid]::NewGuid())"
(Get-Content -Raw $source).Replace('"header/pressure_legacy"', '"header/pressure"') |
    Set-Content "$work/fixed.json" -Encoding utf8NoBOM
& $cli project init "$work/base" --pump examples/authoring/pump.json
& $cli project init "$work/candidate" --pump "$work/fixed.json"
```

## Verify recovery without activating anything

The following checks read both projects. First verify that the previous
revision fails against the candidate, then validate the reviewed candidate
ID. Keep the expected IDs independent of the commands being checked.

```powershell
$base = 'RBwH1uXno-A6e9IT1R4gtNc1BT-y_Nj6EZQJDznKXxw'
$candidate = 'vrG2utgxKj56ZrqceIRV5k9VtbLknFQPoPCp24H2NSw'
& $cli project validate "$work/base" --revision $base
& $cli project validate "$work/candidate" --revision $base
& $cli project validate "$work/candidate" --revision $candidate
& $cli project diff "$work/base" "$work/candidate"
$preview = & $cli project preview "$work/candidate" | ConvertFrom-Json
$preview.view.root.props.tagPaths[2]
$preview.signals[2]
```

| Check | Windows observation |
|---|---|
| Previous revision against the candidate | Exit 2 with `revision_mismatch` |
| Matching revisions | Exit 0 and `simulation: true` |
| Diff from the reviewed simulation | Only `pump.spec.json` changed. The new station name remains and the signal mapping is unchanged. |
| Preview | The maintenance view and simulated signal both use `header/pressure`, labeled `Header · kPa`. |

Run `cargo test --locked -p openwebhmi-cli --test offline stale_pressure_binding_replay`
to repeat the checks in a temporary directory and compare project files before
and after verification. This verifies the offline binding. Live recovery
requires separate authorized review and observation. See [screen revision
controls](screen-revisions.md) and [package rehearsal](offline-packages.md)
for their respective activation and rollback procedures.
