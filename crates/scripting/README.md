# Extend a gateway project with CPython

Use ordinary Python source files in a trusted gateway project. A code editor and an agent can work from the same files. The [offline station generator](../../docs/engineering.md) does not execute Python or register scripts with a gateway.

The gateway starts enabled scripts in worker subprocesses using `python3` by default. Select another CPython 3.11+ interpreter with `OPENWEBHMI_PYTHON`. Check the packages installed in that environment. For a locked Linux project use [managed Python releases](../../docs/python-environments.md). Preparation, verification and trusted module loading are separate operations. The selected release supplies its own worker interpreter.

## Try a read-only handler

Use a test project with a simulated tag named `rockwell-1/Pressure`, or substitute an existing test path in both files. The project store checks that the tag exists. In `scripts/pressure.py` keep the calculation separate from gateway calls.

```python
import system


def pressure_message(sample):
    if sample["quality"] != "good":
        return "Pressure unavailable"
    return f"Pressure reading {sample['value']['value']}"


@system.on_tag_change("rockwell-1/Pressure")
def pressure_changed(sample):
    system.util.log(pressure_message(sample))
```

Add this entry to the array in `scripts/scripts.json`. Keep other registrations intact. Start disabled so review can happen before any Python code runs.

```json
[
  {
    "id": "pressure",
    "path": "scripts/pressure.py",
    "enabled": false,
    "triggers": [{"kind": "on_tag_change", "path": "rockwell-1/Pressure"}]
  }
]
```

For this reviewed example, run the following from the repository root with the project path as the argument. It loads the source with the local Python bridge and calls only the calculation. Importing a Python file executes its top-level code. Review it before using this technique.

```sh
PYTHONPATH=crates/scripting/python python3 - /path/to/project/scripts/pressure.py <<'PY'
import runpy
import sys

message = runpy.run_path(sys.argv[1])["pressure_message"]
assert message({"quality": "good", "value": {"type": "real", "value": 12.5}}) == "Pressure reading 12.5"
for quality in ("bad", "uncertain", "stale"):
    assert message({"quality": quality}) == "Pressure unavailable"
PY
```

To exercise dispatch separately, enable the registration in the isolated simulation project, start the gateway with that project and vary the input. Look for the script ID and message in script events. The offline calculation test alone does not exercise dispatch. The repository's worker integration tests run with `cargo test --locked -p openwebhmi-scripting`.

## Typed handlers

The bridge exports `system.TagChange`, `system.TagSnapshot`, `system.TagValue` and `system.Quality`. Use the [typed pressure example](examples/pressure.py) to see how an event handler checks both quality and the value discriminator. Point the editor’s Python import path at `crates/scripting/python`. With Pyright installed, run `pyright --project crates/scripting` from the repository root.

For a local worker check in a fresh virtual environment on Linux, run the following from the repository root.

```sh
python3 -m venv --without-pip target/pump-venv
OPENWEBHMI_PYTHON="$PWD/target/pump-venv/bin/python" cargo test --locked -p openwebhmi-scripting typed_pressure
```

The host test publishes good, stale, uncertain, bad and wrong-type samples to an in-memory tag store. It verifies log events from the actual worker. Environment creation here is manual. The [live Linux release procedure](../../docs/python-environments.md#publish-and-roll-back-live-on-linux) checks handler registrations and replaces workers without restarting the gateway. A separate [read-only report worker](../../docs/python-reports.md) supports manual and scheduled CSV and PDF generation on managed Linux releases. The [offline pump report](../../docs/pump-station.md) runs independently.

## Supported API

On a tag change and in `system.tag.read`, `ts_ms` records when the gateway observed the value or quality change. The optional `driver_ts_ms` records the driver's time for the reading in Unix milliseconds. A driver may use its own clock. Both fields can move backwards after clock corrections. Check `quality` before using a value. A stale or bad sample can retain the prior reading and driver timestamp. The same value can return with good quality after recovery.

| Python call | Behavior |
|---|---|
| `def job() -> None` | [Scheduled application job](../../docs/python-jobs.md) in a managed Linux release. Only granted paths can be read. Tag writes are denied. |
| `@system.on_tag_change(path)` | Register a handler for a configured path. The sample has `tag_path`, typed `value`, `quality` and `ts_ms`. |
| `system.tag.read(path)` | Return a snapshot with `path`, typed `value`, `quality` and `ts_ms`, or `None` when missing. |
| `system.tag.write(path, value)` | Use `mem/name` for a memory tag or `driver/address` to enqueue a driver write. Unknown drivers and bare names raise `RuntimeError`. Check [routing and audit behavior](../../docs/gateway-drivers.md#python-write-targets) before migrating a script. |
| `system.db.insert(connection, table, rows)` | Append a transaction with a [managed SQLite write grant](../../docs/python-databases.md). |
| `system.db.query(connection, table, where=None, limit=50)` | Read recent records with a separate read grant. Both calls require `project-db`. |
| `system.util.now()` | Return gateway Unix time in milliseconds. |
| `system.util.log(message)` | Emit a script log event. Reserve stdout for the worker protocol. |

## Operator calculations

Use [named on-demand application jobs](../../docs/python-on-demand.md#configure-a-job-catalog) for a private text result with progress or [reports](../../docs/python-reports.md) for document downloads. Use `run(samples, progress)` or `run(samples, progress, parameters)` for a job with [typed inputs](../../docs/python-on-demand.md#declare-typed-job-parameters). These workers receive declared snapshots and have no gateway RPC.

## Limits and planned work

- Workers use newline-delimited JSON over stdin and stdout. A handler timeout defaults to five seconds. A timed-out worker is killed and restarted with backoff. Tag-change handlers have no enforced CPU or memory quota. Managed Linux [scheduled jobs](../../docs/python-jobs.md#budget-scheduled-work) have per-invocation CPU timers, address-space limits and durable attempt history. Treat scripts and dependencies as trusted code with access to host resources.
- Legacy `on_timer`, alarm and button-click registrations remain inactive. Use `scheduled_job` for periodic work. Alarm operations, arbitrary SQL, HTTP helpers and report generation are unavailable through the worker bridge.
- [Project engineering](../../docs/planning/project-engineering.md#optional-python-application-scripting) tracks typed API support and test fixtures (CL), reproducible environments (EC) and bounded jobs with authenticated PDF/CSV artifacts (EB). The [Station recorder](../../docs/station-production.md) is a separate application.
