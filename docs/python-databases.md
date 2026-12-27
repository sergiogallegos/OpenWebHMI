# Record batches in a managed Linux project

The experimental `project-db` gateway feature lets trusted Python handlers append and read project-owned SQLite records. It is disabled by default. Use [managed releases](python-environments.md) on Linux. A gateway without the feature rejects a database declaration.

## Reproduce the simulated batch

From the repository root with workspace dependencies installed, CPython 3.11+ and Chromium, run

```sh
cargo build --locked -p openwebhmi-gateway -p sim-modbus --features project-db
OWHMI_TEST_DATABASE=1 STATION_CHROME=chromium python3 scripts/test_python_env.py EnvironmentTests.test_project_database
```

This creates a temporary store, accounts and loopback Modbus simulator. A handler records 1,234 L/min. A replacement worker reads the previous batch. After rollback there are three records and the original ID appears in both CSV and PDF downloads. Chromium checks the grant display in Designer. Omit `STATION_CHROME` to skip the browser check. The test then stops the gateway, backs up the connection, keeps one batch, restores all three and restarts a pinned gateway to write a fourth.

## Configure a test project

1. Use a separate project and store with a simulated numeric tag named `mb/flow`. Copy [batches.py](../crates/scripting/examples/batches.py) to `scripts/flow.py` and [batch_report.py](../crates/scripting/examples/batch_report.py) to `scripts/batch_report.py`.
2. Add the following registration to the array in `scripts/scripts.json` after reviewing the handler.

```json
{"id":"flow","path":"scripts/flow.py","enabled":true,"triggers":[{"kind":"on_tag_change","path":"mb/flow"}]}
```

3. Add [batches.toml](../crates/scripting/examples/batches.toml) alongside the Python lock in `project.toml`. It declares a connection named `production`, a table named `batches` and a report. Merge any existing report configuration since only one report is supported.
4. Run the managed release plan, prepare and verify steps. Start the feature-enabled gateway with that release. Inspect the selected script's grants in Designer or review the manifest directly.

The example writes once per worker start. For actual batches, trigger on a confirmed completion and use a stable batch ID from the process. A timestamp generated on each retry can create duplicates.

## Read and append records

```python
import system

row = {"batch_id": "RUN-01", "flow_lpm": 125.5, "sample_ms": system.util.now()}
count = system.db.insert("production", "batches", [row])
saved = system.db.query("production", "batches", {"batch_id": "RUN-01"}, limit=1)
```

Each connection grants `readers` and `writers` independently across all its tables. Use separate connections for different access policies. Each list accepts up to 32 distinct registered script IDs. The gateway identifies the worker and binds values to generated statements. The API accepts no SQL, paths or credentials and exposes no gateway service stores. SQLite needs no secret. External providers and secret references are deferred.

**Run only trusted code.** These grants govern gateway calls. Python workers retain operating system access under their account. Use isolated test accounts and disposable stores for fixtures.

| Setting | Limit and behavior |
|---|---|
| Schema 1 | 1–8 connections, 1–16 tables each, 1–16 ordered columns per table. Names match `[a-z][a-z0-9_]{0,31}`. |
| Insert | 1–32 complete rows per transaction. The first column is a unique nonempty string per table. Duplicate keys or invalid rows fail the whole transaction. Returns the inserted count. |
| Values | UTF-8 strings up to 4,096 bytes, signed 64-bit integers, finite floats or `None`. Booleans and nested values are rejected. |
| Query | Optional `where` dictionary of equality filters combined with AND. Omit to read all matching rows up to `limit` (1–100, default 50). Newest inserts first. |
| Size | 64 KiB each for request and result. Generated SQL is capped at 4,096 bytes. Each file is limited to 16,384 pages, normally 64 MiB. |

Each active release holds a connection per database until its last reference drops. Concurrent calls can fail busy. SQLite waits up to 50 ms for locks. Operations have a 250 ms budget with cooperative interruption and a cancellation check before commit. A timeout or lost reply can coincide with a completed commit. Check the stable key before retrying.

## Report on saved batches

Grant `@report` read access and select a connection, table and limit of 1–100 under `report.records`. The gateway supplies the latest rows as `samples["$records"]` alongside any declared tags when the job starts. Review the report roles before exposing these rows. Report workers have no database RPC. The [report limits](python-reports.md) still apply, including 64 KiB of input and 24 output rows.

For the example's offline report test use this mock samples file. The offline runner reads the supplied rows without opening SQLite.

```json
{"$records":[{"batch_id":"RUN-01","flow_lpm":125.5,"sample_ms":1000}]}
```

## Preserve and recover data

Files live in `<store>/<project-id>/databases/<connection>.sqlite3`. Publishing or rolling back Python keeps the data. Changing grants or declarations requires a restart. The gateway checks the project, connection, table definitions and column order when reopening a file. Use a new connection for schema changes and plan a separate reviewed migration.

### Offline backup

Use [project_db.py](../scripts/project_db.py) with CPython 3.11+ and SQLite 3.37+ on Linux. Run it as the owner of a private managed store. Set `release` to the [verified release directory](python-environments.md) and `archive` to an existing protected directory outside the project store. Keep the matching release and environment separately. Each command operates on **one connection**, independently of the platform backup and historian retention settings.

Stop the gateway cleanly and close external SQLite clients first. The CLI takes exclusive locks against current pinned and live gateways. Older binaries and external tools may ignore those locks. Use a local filesystem supporting file locks, hard links and atomic rename. Leave space for a staged database, its transaction journal and a full recovery copy.

```sh
backup="$archive/production-001.sqlite3"
python3 -I scripts/project_db.py "$release" production backup "$backup"
```

The CLI verifies the release, SQLite integrity, schema and project identity before copying. It refuses existing destinations and returns JSON with `rows`, `bytes` and `sha256`. Record that checksum separately with the release revision and archive the file in a secure location. Only restore trusted backups. A checksum detects accidental changes but cannot authenticate the source.

### Keep the newest records

Preview the effect on the `batches` table. Review the current counts in `before.rows`, the projected counts in `after` and the number to `remove`. Set `review` to the returned `review` value only after approving that exact change.

```sh
python3 -I scripts/project_db.py "$release" production prune batches --keep 1000
python3 -I scripts/project_db.py "$release" production prune batches --keep 1000 --reviewed "$review"
```

Retention uses insertion order. It keeps at least one record when data exists and leaves other tables unchanged. A plan with nothing to remove returns `applied: false`. Deleted pages can be reused by SQLite. The file can remain the same size, and old keys can be inserted again. Account for this if you use keys to detect duplicates. No scheduled deletion or secure erasure is performed.

### Restore a connection

Set `sha256` to the saved backup checksum. Compare all table counts and approve a fresh `review` value for the restore. This replaces **all tables** in the named connection. Test the procedure in a separate compatible store first.

```sh
python3 -I scripts/project_db.py "$release" production restore "$backup" --sha256 "$sha256"
python3 -I scripts/project_db.py "$release" production restore "$backup" --sha256 "$sha256" --reviewed "$review"
```

Both restore and prune reject stale approvals if the current file, release revision, target store or proposed change differs. They validate a staged copy before replacing the database atomically. For an existing file the tool saves the previous version under `<store>/<project-id>/database-recovery/` first. Record the returned `recovery` path and `before.sha256` to reverse the change with another reviewed restore. A missing database can be restored without a previous copy.

Check `result.rows` and `result.sha256`, restart the gateway and verify expected batch IDs. If interrupted, inspect the current state before retrying. Preserve any damaged files and SQLite journals together for recovery. The CLI refuses outstanding journals, linked files and invalid databases. Do not discard journals to bypass the check. Monitor free space and manage archives and recovery copies separately. They persist until the owner removes them.
