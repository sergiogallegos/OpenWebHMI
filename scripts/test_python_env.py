"""Controlled local wheel and release lifecycle tests. No registry or public packages."""
import contextlib
import hashlib
import json
import os
import platform
import re
import selectors
import signal
import sqlite3
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

import python_env as manager


class EnvironmentTests(unittest.TestCase):
    def schedule(self, timeout=5000):
        registration = {"id": "flow", "path": "scripts/flow.py", "enabled": True,
                        "handler_timeout_ms": timeout, "triggers": [{
                            "kind": "scheduled_job", "schema_version": 1, "identity": "line_metrics",
                            "every_seconds": 1, "reads": ["mb/flow"]}]}
        self.script.write_bytes(Path("crates/scripting/examples/flow_job.py").read_bytes())
        self.script.with_name("scripts.json").write_text(json.dumps([registration]))
        return registration

    def test_job_fixture(self):
        self.schedule()
        release = self.prepare()
        samples = self.store / "samples.json"
        samples.write_text(json.dumps({"mb/flow": {"path": "mb/flow", "ts_ms": 10, "quality": "good",
                                                 "value": {"type": "real", "value": 125.5}}}))
        command = [sys.executable, "-I", manager.__file__, "job", release["release"], "flow", "--samples", samples]
        result = subprocess.run(command, capture_output=True, timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["logs"], ["Flow rate 7530 L/h"])
        samples.write_text('{"other":null}')
        rejected = subprocess.run(command, capture_output=True, timeout=15)
        self.assertIn("declared", json.loads(rejected.stdout)["error"])

    def test_job_plan(self):
        job = self.schedule()
        trigger = job["triggers"][0]
        manager.plan(self.source, self.wheels)
        for field, invalid in [("identity", ""), ("every_seconds", 0), ("every_seconds", True),
                               ("schema_version", 2), ("reads", ["mb/flow"] * 2), ("writes", ["mb/flow"])]:
            wrong = {**job, "triggers": [{**trigger, field: invalid}]}
            self.script.with_name("scripts.json").write_text(json.dumps([wrong]))
            with self.assertRaisesRegex(ValueError, "job"):
                manager.plan(self.source, self.wheels)
        for wrong in [{**job, "handler_timeout_ms": 60001},
                      {**job, "triggers": [trigger, {"kind": "on_tag_change", "path": "mb/flow"}]}]:
            self.script.with_name("scripts.json").write_text(json.dumps([wrong]))
            with self.assertRaisesRegex(ValueError, "job"):
                manager.plan(self.source, self.wheels)

    @unittest.skipUnless(os.getenv("OWHMI_TEST_GATEWAY") == "1", "requires gateway and sim-modbus")
    def test_scheduled_job(self):
        self.schedule()
        self.script.write_text(self.script.read_text() + """
    for denied in [lambda: system.tag.read("other"), lambda: system.tag.write("mb/flow", 2)]:
        try:
            denied()
        except RuntimeError as error:
            assert "denied" in str(error)
        else:
            raise AssertionError("unexpected job grant")
    system.util.log("Checked job permissions")
""")
        database_enabled = os.getenv("OWHMI_TEST_DATABASE") == "1"
        if database_enabled:
            self.manifest.write_text(self.base + """
[database]
schema_version = 1
[database.connections.metrics]
readers = []
writers = ["flow"]
tables = { rates = ["id", "lph"] }
""")
            self.script.write_text(self.script.read_text() + """
    system.db.insert("metrics", "rates", [{"id": str(system.util.now()), "lph": value["value"] * 60}])
""")
        _, gateway, _, initial = self.simulated_gateway()

        def wait_log(marker, output=b""):
            with selectors.DefaultSelector() as selector:
                selector.register(gateway.stdout, selectors.EVENT_READ)
                while marker not in output:
                    self.assertTrue(selector.select(15), "missing scheduled job output " + str(marker))
                    chunk = os.read(gateway.stdout.fileno(), 8192)
                    self.assertTrue(chunk, "gateway exited")
                    output += chunk
                return output

        first = wait_log(b"scheduled job completed", initial)
        self.assertIn(b"74040 L/h", first)
        self.assertIn(b"Checked job permissions", first)
        self.assertIn(b"line_metrics", first)
        wait_log(b"scheduled job completed")
        if database_enabled:
            database_path = self.store / "station/databases/metrics.sqlite3"
            with contextlib.closing(sqlite3.connect(f"file:{database_path}?mode=ro", uri=True)) as database:
                rates = database.execute("SELECT payload FROM records ORDER BY rowid LIMIT 2").fetchall()
                self.assertEqual([json.loads(rate[0])["lph"] for rate in rates], [74040, 74040])
        current = self.live("status")
        invalid = self.schedule()
        invalid["triggers"][0]["reads"] = ["mb/missing"]
        self.script.with_name("scripts.json").write_text(json.dumps([invalid]))
        self.live("publish", current, self.prepare(), success=False)
        self.schedule()
        self.script.write_text("def other(): pass")
        self.live("publish", current, self.prepare(), success=False)
        self.assertEqual(current, self.live("status"))
        self.schedule(60000)
        self.script.write_text('import system, threading\ndef job():\n    system.util.log("Waiting for cancel")\n    threading.Event().wait()\n')
        running = self.live("publish", current, self.prepare())
        wait_log(b"Waiting for cancel")
        self.live("cancel-job", current, "flow", success=False)
        self.live("cancel-job", running, "unknown", success=False)
        self.live("cancel-job", running, "flow")
        wait_log(b"scheduled job cancelled")
        self.schedule(150)
        self.script.write_text("import threading\ndef job(): threading.Event().wait()")
        self.live("publish", running, self.prepare())
        wait_log(b"timed out after 150 ms")
        wait_log(b"timed out after 150 ms")

    def test_database_plan(self):
        declaration = Path("crates/scripting/examples/batches.toml").read_text()
        self.script.with_name("batch_report.py").write_bytes(Path("crates/scripting/examples/batch_report.py").read_bytes())
        for wrong in ['path = "auth.sqlite"', 'password = "fixture-secret"', 'secret_ref = "production"',
                      'sql = "select * from users"']:
            self.manifest.write_text(self.base + declaration.replace("tables =", wrong + "\ntables ="))
            with self.assertRaisesRegex(ValueError, "database") as denied:
                manager.plan(self.source, self.wheels)
            self.assertNotIn("fixture-secret", str(denied.exception))
        for old, new in [('production', '"../auth"'), ('batch_id', 'batch id'), ('flow', 'missing'), (', "@report"', '')]:
            self.manifest.write_text(self.base + declaration.replace(old, new, 1))
            with self.assertRaisesRegex(ValueError, "database"):
                manager.plan(self.source, self.wheels)
        self.manifest.write_text(self.base + declaration)
        plan = manager.plan(self.source, self.wheels)
        self.assertEqual(plan["database"]["connections"]["production"]["writers"], ["flow"])
        self.assertFalse(self.store.exists())
        self.manifest.write_text(self.manifest.read_text().replace('writers = ["flow"]', 'writers = ["@report"]'))
        with self.assertRaisesRegex(ValueError, "database writers"):
            manager.plan(self.source, self.wheels)

    @unittest.skipUnless(os.getenv("OWHMI_TEST_DATABASE") == "1", "requires the project-db gateway feature")
    def test_project_database(self):
        self.manifest.write_text(self.base.split("requirements =")[0] + "requirements = []\nwheels = []\n"
                                 + Path("crates/scripting/examples/batches.toml").read_text())
        self.script.with_name("batch_report.py").write_bytes(Path("crates/scripting/examples/batch_report.py").read_bytes())
        source = Path("crates/scripting/examples/batches.py").read_text()
        self.script.write_text(source)
        release, gateway, variables, initial = self.simulated_gateway()

        def wait_log(marker, output=b""):
            with selectors.DefaultSelector() as selector:
                selector.register(gateway.stdout, selectors.EVENT_READ)
                while marker not in output:
                    self.assertTrue(selector.select(15), "missing database worker acknowledgement")
                    chunk = os.read(gateway.stdout.fileno(), 8192)
                    self.assertTrue(chunk, "gateway exited")
                    output += chunk
                return output

        wait_log(b" L/min", initial)
        path = self.store / "station/databases/production.sqlite3"
        self.assertFalse(path.is_relative_to(Path(release["release"])))
        with contextlib.closing(sqlite3.connect(f"file:{path}?mode=ro", uri=True)) as database:
            row = database.execute("SELECT payload FROM records").fetchone()
            self.assertEqual(json.loads(row[0])["flow_lpm"], 1234)
        self.script.write_text(source.replace('    batch_id = f"run-', '''    assert system.db.query("production", "batches", limit=1)
    system.util.log("Prior batch available")
    batch_id = f"next-'''))
        next_release = self.prepare()
        self.live("publish", self.live("status"), next_release)
        updated = wait_log(b"Prior batch available")
        wait_log(b" L/min", updated)
        self.live("rollback", self.live("status"), release)
        wait_log(b" L/min")
        with contextlib.closing(sqlite3.connect(f"file:{path}?mode=ro", uri=True)) as database:
            self.assertEqual(database.execute("SELECT count(*) FROM records").fetchone()[0], 3)

        def cli(*args):
            return json.loads(subprocess.check_output(["node", "--no-warnings", "scripts/reports.ts",
                                                       "station", *args], env=variables, timeout=35))
        cli("start")
        for _ in range(10):
            job = cli("list")["jobs"][0]
            if job["state"] not in ("queued", "running"):
                break
        self.assertEqual(job["state"], "complete", job)
        for extension in ("csv", "pdf"):
            destination = self.store / ("history." + extension)
            cli("download", job["id"], extension, destination)
            self.assertIn(json.loads(row[0])["batch_id"].encode(), destination.read_bytes())
        if os.getenv("STATION_CHROME"):
            subprocess.run(["node", "--no-warnings", "scripts/test_reports.ts", self.source.parent, "--database"],
                           env=variables, timeout=60, check=True)

        def maintain(*args, error=None):
            result = subprocess.run([sys.executable, "-I", "scripts/project_db.py", release["release"],
                                     "production", *args], capture_output=True, text=True, timeout=15)
            self.assertEqual(result.returncode, 2 if error else 0, result.stderr + result.stdout)
            response = json.loads(result.stdout)
            if error:
                self.assertIn(error, response["error"])
            return response

        backup = self.store.parent / "saved.sqlite3"
        maintain("backup", backup, error="busy")
        self.assertFalse(backup.exists())
        gateway.send_signal(signal.SIGINT)
        self.assertEqual(gateway.wait(timeout=15), 0)
        saved = maintain("backup", backup)
        self.assertEqual(saved["rows"], {"batches": 3})
        self.assertEqual(backup.stat().st_mode & 0o777, 0o600)
        self.assertEqual(backup.read_bytes(), path.read_bytes())
        maintain("backup", backup, error="exists")
        prune = ["prune", "batches", "--keep", "1"]
        plan = maintain(*prune)
        self.assertEqual(plan["remove"], 2)
        self.assertEqual(backup.read_bytes(), path.read_bytes())
        maintain(*prune, "--reviewed", "stale", error="stale")
        maintain("prune", "batches", "--keep", "0", error="positive")
        maintain("prune", "other", "--keep", "1", error="table")
        with contextlib.closing(sqlite3.connect(path)) as database:
            newest = database.execute("SELECT record_key FROM records ORDER BY rowid DESC LIMIT 1").fetchone()
        recovery = path.parent.parent / "database-recovery"
        recovery.symlink_to(self.wheels, target_is_directory=True)
        maintain(*prune, "--reviewed", plan["review"], error="database-recovery")
        self.assertEqual(backup.read_bytes(), path.read_bytes())
        self.assertFalse(any(self.wheels.glob("*/production.sqlite3")))
        recovery.unlink()
        applied = maintain(*prune, "--reviewed", plan["review"])
        self.assertEqual(Path(applied["recovery"]).read_bytes(), backup.read_bytes())
        with contextlib.closing(sqlite3.connect(path)) as database:
            self.assertEqual(database.execute("SELECT record_key FROM records").fetchall(), [newest])
        maintain(*prune, "--reviewed", plan["review"], error="stale")
        remaining = path.read_bytes()
        no_change = maintain(*prune)
        self.assertEqual(no_change["remove"], 0)
        self.assertFalse(maintain(*prune, "--reviewed", no_change["review"])["applied"])
        restore = ["restore", backup, "--sha256", saved["sha256"]]
        restore_plan = maintain(*restore)
        self.assertEqual(restore_plan["after"], saved["rows"])
        maintain("restore", backup, "--sha256", "wrong", error="checksum")
        foreign = backup.with_name("foreign.sqlite3")
        foreign.write_bytes(backup.read_bytes())
        with contextlib.closing(sqlite3.connect(foreign)) as database:
            database.execute("UPDATE project_identity SET definition='[]'")
            database.commit()
        maintain("restore", foreign, "--sha256", manager.file_hash(foreign), error="identity")
        foreign.write_bytes(b"broken")
        maintain("restore", foreign, "--sha256", manager.file_hash(foreign), error="SQLite")
        journal = Path(str(path) + "-journal")
        journal.touch()
        maintain(*restore, "--reviewed", restore_plan["review"], error="sidecar")
        journal.unlink()
        self.assertEqual(remaining, path.read_bytes())
        restored = maintain(*restore, "--reviewed", restore_plan["review"])
        self.assertEqual(Path(restored["recovery"]).read_bytes(), remaining)
        self.assertEqual(path.read_bytes(), backup.read_bytes())
        path.unlink()
        maintain(*restore, "--reviewed", restore_plan["review"], error="stale")
        journal.touch()
        maintain(*restore, error="sidecar")
        journal.unlink()
        path.parent.rmdir()
        fresh = maintain(*restore)
        self.assertFalse(path.parent.exists())
        maintain(*restore, "--reviewed", fresh["review"])
        self.assertEqual(path.read_bytes(), backup.read_bytes())

        binary = Path("target/debug/openwebhmi-gateway").resolve()
        with subprocess.Popen([binary, "--bind", "127.0.0.1:0", "--dev-insecure",
                               "--python-release", release["release"]], cwd=self.source.parent,
                              env=variables, stdout=subprocess.PIPE) as gateway:
            try:
                wait_log(b" L/min")
                maintain("backup", backup, error="busy")
            finally:
                gateway.send_signal(signal.SIGINT)
                self.assertEqual(gateway.wait(timeout=15), 0)
        with contextlib.closing(sqlite3.connect(path)) as database:
            self.assertEqual(database.execute("SELECT count(*) FROM records").fetchone()[0], 4)
            self.assertEqual(database.execute("SELECT payload FROM records ORDER BY rowid LIMIT 1").fetchone(), row)

    def simulated_gateway(self, live_mode=True):
        binaries = Path("target/debug").resolve()
        variables = {**os.environ, "NO_COLOR": "1", "RUST_LOG": "info", "OPENWEBHMI_PYTHON": sys.executable}
        cwd = self.source.parent
        views = self.source / "views"
        views.mkdir()
        (views / "home.json").write_text(json.dumps({
            "id": "home", "schema_version": 1, "title": "Flow",
            "root": {"id": "root", "kind": "Container", "props": {}, "bindings": [], "children": []}
        }))

        def address(process, marker):
            with selectors.DefaultSelector() as selector:
                selector.register(process.stdout, selectors.EVENT_READ)
                output = b""
                while marker not in output:
                    self.assertTrue(selector.select(15), "startup timed out")
                    chunk = os.read(process.stdout.fileno(), 8192)
                    self.assertTrue(chunk, "startup failed")
                    output += chunk
                return re.search(rb"127[.]0[.]0[.]1:(\d+)", output.split(marker)[1])[1].decode(), output

        def start(binary, *args):
            process = subprocess.Popen([binaries / binary, "--bind", "127.0.0.1:0", *args],
                                       cwd=cwd, env=variables, stdout=subprocess.PIPE)
            def stop():
                if process.poll() is None:
                    process.send_signal(signal.SIGTERM if binary == "sim-modbus" else signal.SIGINT)
                    process.wait(timeout=15)
                process.stdout.close()
            self.addCleanup(stop)
            return process

        port, _ = address(start("sim-modbus"), b"listening")
        self.manifest.write_text(self.manifest.read_text().replace("port = 0", "port = " + port)
                                 .replace("1/input/0", "1/input/10"))
        release = self.prepare()
        gateway = start("openwebhmi-gateway", "--dev-insecure", "--python-release", release["release"],
                        *(["--python-live"] if live_mode else []))
        port, output = address(gateway, b"gateway listening")
        variables.update(OWHMI_GATEWAY="ws://127.0.0.1:" + port, OWHMI_USER="admin",
                         OWHMI_PASSWORD=re.search(rb"password=(\S+)", output)[1].decode())

        def restart():
            process = start("openwebhmi-gateway", "--dev-insecure", "--python-release", release["release"], "--python-live")
            port, _ = address(process, b"gateway listening")
            variables["OWHMI_GATEWAY"] = "ws://127.0.0.1:" + port
            return process

        self.restart_gateway = restart
        return release, gateway, variables, output

    @unittest.skipUnless(os.getenv("OWHMI_TEST_GATEWAY") == "1", "requires local gateway and sim-modbus")
    def test_pinned_catalog(self):
        self.application_project()
        self.add_quality_job()
        self.manifest.write_text(self.manifest.read_text().replace("[application_job]", "[application_jobs.rate]"))
        directory = self.store / "station/job-history"
        directory.mkdir(parents=True, mode=0o700)
        path = directory / "runs.sqlite3"
        with contextlib.closing(sqlite3.connect(path)) as database:
            database.executescript("""
                PRAGMA application_id=1331111985;
                CREATE TABLE project_identity(project TEXT NOT NULL) STRICT;
                INSERT INTO project_identity VALUES('station');
                CREATE TABLE runs(id TEXT UNIQUE NOT NULL, owner TEXT NOT NULL, name TEXT NOT NULL,
                    revision TEXT NOT NULL, payload TEXT NOT NULL, finished INTEGER NOT NULL) STRICT;
            """)
            old = {"id": "legacy", "scheduled": False, "queued_at": 1, "log": "", "state": "queued", "error": None}
            database.execute("INSERT INTO runs VALUES('legacy','previous','Old job','old',?,0)", [json.dumps(old)])
            database.commit()
        release, _, variables, _ = self.simulated_gateway(live_mode=False)
        with contextlib.closing(sqlite3.connect(f"file:{path}?mode=ro", uri=True)) as database:
            key, finished, payload = database.execute("SELECT job_id,finished,payload FROM runs WHERE id='legacy'").fetchone()
            self.assertEqual((key, finished), ("default", 1))
            self.assertEqual(json.loads(payload)["origin"]["revision"], "old")
        command = ["node", "--no-warnings", "scripts/reports.ts", "station"]
        catalog = json.loads(subprocess.check_output([*command, "job-list"], env=variables, timeout=35))
        self.assertEqual([item["id"] for item in catalog["catalog"]], ["quality", "rate"])
        start = [*command, "job-start", release["revision"]]
        denied = subprocess.run(start, env=variables, capture_output=True, timeout=35)
        self.assertNotEqual(denied.returncode, 0)
        self.assertIn("Job access denied", json.loads(denied.stderr)["error"])
        for key in ["quality", "rate"]:
            result = json.loads(subprocess.check_output([*start, "--job", key], env=variables, timeout=35))
            self.assertEqual(result["job_id"], key)
            self.assertEqual(len(result["jobs"]), 1)

    @unittest.skipUnless(os.getenv("OWHMI_TEST_GATEWAY") == "1", "requires local gateway and sim-modbus")
    def test_live_reports(self):
        self.application_project()
        self.add_batch_job()
        self.add_quality_job()
        release, gateway, variables, _ = self.simulated_gateway()
        cwd = self.source.parent

        def cli(*args):
            return json.loads(subprocess.check_output(["node", "--no-warnings",
                               "scripts/reports.ts", "station", *args], env=variables, timeout=35))

        self.assertEqual(cli("list")["jobs"], [])
        catalog = cli("job-list")
        self.assertEqual(catalog["jobs"], [])
        self.assertEqual([item["id"] for item in catalog["catalog"]], ["default", "batch", "quality"])
        self.assertEqual(catalog["job_id"], "default")
        started = cli("job-start", release["revision"])["jobs"][0]
        for _ in range(10):
            completed = cli("job-list")["jobs"][0]
            if completed["state"] not in ("queued", "running"):
                break
        self.assertEqual(completed["id"], started["id"])
        self.assertEqual(completed["state"], "complete", completed)
        self.assertEqual(completed["result"], "Hourly equivalent 74040 L/h")
        self.assertEqual(completed["progress"], 100)
        self.assertIn("Flow quality accepted", completed["log"])
        saved = cli("job-history", "QUALITY accepted")["jobs"][0]
        self.assertEqual(saved["id"], completed["id"])
        self.assertEqual(saved["origin"]["revision"], release["revision"])
        self.assertEqual(saved["origin"]["name"], "Check flow")
        self.assertGreaterEqual(saved["origin"]["finished_at"], saved["queued_at"])
        self.assertEqual(cli("job-history", "missing diagnostic")["jobs"], [])
        self.assertEqual(cli("job-history", "--job", "quality")["jobs"], [])
        quality = cli("job-start", release["revision"], "--job", "quality")["jobs"][0]
        for _ in range(10):
            outcome = cli("job-list", "--job", "quality")["jobs"][0]
            if outcome["state"] not in ("queued", "running"):
                break
        self.assertEqual(outcome["result"], "Flow quality good")
        self.assertEqual(cli("job-history", quality["id"])["jobs"], [])
        inputs = dict(minutes=2.5, batch_id="CLI", unit="L", include_quality=False)
        batch = cli("job-start", release["revision"], "--parameters", json.dumps(inputs), "--job", "batch")
        self.assertNotIn("parameters", batch["jobs"][0])
        for _ in range(10):
            outcome = cli("job-list", "--job", "batch")["jobs"][0]
            if outcome["state"] not in ("queued", "running"):
                break
        self.assertEqual(outcome["result"], "CLI: 3085 L")
        job = cli("start")["jobs"][0]
        for _ in range(10):
            job = cli("list")["jobs"][0]
            if job["state"] != "running" and job["state"] != "queued":
                break
        self.assertEqual(job["state"], "complete", job)
        self.assertIn("measurement accepted", job["log"])
        for extension in ("csv", "pdf"):
            cli("download", job["id"], extension, cwd / ("flow." + extension))
        self.assertIn("Hourly equivalent,74040.0,L/h", (cwd / "flow.csv").read_text())
        self.assertIn(b"74040.0", (cwd / "flow.pdf").read_bytes())
        current = self.live("status")
        source = self.script.read_text()
        self.script.write_text("def other(samples): return []\n")
        broken = self.prepare()
        self.assertFalse(self.live("publish", current, broken, False)["ok"])
        self.assertEqual(cli("list")["revision"], release["revision"])
        self.script.write_text(source.replace("measurement accepted", "new release"))
        self.manifest.write_text(self.manifest.read_text().replace("Flow summary", "Flow candidate"))
        replacement = self.prepare()
        if os.getenv("STATION_CHROME"):
            subprocess.run(["node", "--no-warnings", "scripts/test_reports.ts", cwd, replacement["revision"]],
                           env=variables, timeout=60, check=True)
            current = self.live("status")
            self.assertEqual(current["active"], release["revision"])
            self.assertEqual(current["generation"], 4)
        updated = self.live("publish", current, replacement)
        self.assertEqual(cli("list")["revision"], replacement["revision"])
        self.assertEqual(cli("list")["jobs"], [])
        cli("start")
        for _ in range(10):
            job = cli("list")["jobs"][0]
            if job["state"] not in ("queued", "running"):
                break
        self.assertIn("new release", job["log"])
        self.live("rollback", updated, release)
        self.assertEqual(cli("list")["revision"], release["revision"])
        self.script.with_name("flow_check.py").write_text(
            "import threading\ndef run(samples, progress):\n    progress(42)\n    threading.Event().wait()\n")
        blocked = self.prepare()
        active = self.live("publish", self.live("status"), blocked)
        pending = cli("job-start", blocked["revision"])["jobs"][0]
        for _ in range(10):
            status = cli("job-list")["jobs"][0]
            if status["progress"] == 42:
                break
        self.assertEqual(status["progress"], 42)
        self.assertEqual(status["state"], "running")
        denied = subprocess.run(["node", "--no-warnings", "scripts/reports.ts", "station", "job-cancel",
                                 pending["id"], "--job", "quality"], env=variables, capture_output=True, timeout=35)
        self.assertNotEqual(denied.returncode, 0)
        self.assertEqual(json.loads(denied.stderr)["error"], "Job unavailable")
        cli("job-start", blocked["revision"], "--job", "quality")
        for _ in range(10):
            independent = cli("job-list", "--job", "quality")["jobs"][0]
            if independent["state"] not in ("running", "queued"):
                break
        self.assertEqual(independent["result"], "Flow quality good")
        self.assertEqual(cli("job-list")["jobs"][0]["state"], "running")
        self.live("rollback", active, release, False)
        cli("job-cancel", pending["id"])
        for _ in range(10):
            status = cli("job-list")["jobs"][0]
            if status["state"] == "cancelled":
                break
        self.assertEqual(status["state"], "cancelled")
        self.assertNotIn("result", status)
        self.live("rollback", active, release)
        self.assertEqual(cli("job-list")["jobs"], [])
        cancelled = cli("job-history", pending["id"])["jobs"][0]
        self.assertEqual(cancelled["state"], "cancelled")
        self.assertEqual(cancelled["origin"]["revision"], blocked["revision"])
        self.live("publish", self.live("status"), blocked)
        interrupted = cli("job-start", blocked["revision"])["jobs"][0]
        gateway.send_signal(signal.SIGINT)
        self.assertEqual(gateway.wait(timeout=15), 0)
        self.restart_gateway()
        recovered = cli("job-history", "interrupted")["jobs"]
        self.assertEqual([job["id"] for job in recovered], [interrupted["id"]])
        self.assertEqual(recovered[0]["state"], "failed")
        self.assertEqual(cli("job-list")["jobs"], [])
        self.assertEqual(cli("job-history", completed["id"])["jobs"], [saved])
        self.assertEqual(cli("job-history", pending["id"])["jobs"], [cancelled])
        archived = cli("job-history", quality["id"], "--job", "quality")
        self.assertEqual(archived["jobs"][0]["result"], "Flow quality good")
        self.assertEqual(cli("job-history", completed["id"], "--job", "quality")["jobs"], [])

    def live(self, action, current=None, target=None, success=True):
        command = [sys.executable, "-I", Path(manager.__file__), "live", self.store / "station", action]
        if current:
            command.extend(["--active", current["active"], "--generation", str(current["generation"]),
                            *(["--job", target] if action == "cancel-job" else ["--reviewed", target["revision"]])])
        result = subprocess.run(command, capture_output=True, timeout=55)
        self.assertEqual(result.returncode == 0, success, result.stdout or result.stderr)
        return json.loads(result.stdout)

    def report_project(self):
        self.manifest.write_text(self.base.split("requirements =")[0] + """requirements = []
wheels = []
[report]
schema_version = 1
name = "Flow summary"
path = "scripts/flow.py"
tags = ["mb/flow"]
roles = ["Administrator", "Operator"]
timeout_seconds = 5
""")
        self.script.with_name("scripts.json").write_text("[]")
        self.script.write_bytes(Path("crates/scripting/examples/flow_report.py").read_bytes())

    def application_project(self):
        self.report_project()
        self.manifest.write_text(self.manifest.read_text() + """
[application_job]
schema_version = 1
name = "Check flow"
path = "scripts/flow_check.py"
tags = ["mb/flow"]
roles = ["Administrator", "Operator"]
timeout_seconds = 30
""")
        self.script.with_name("flow_check.py").write_bytes(Path("crates/scripting/examples/flow_check.py").read_bytes())

    def add_quality_job(self):
        self.manifest.write_text(self.manifest.read_text() + """
[application_jobs.quality]
schema_version = 1
name = "Check quality"
path = "scripts/flow_quality.py"
tags = ["mb/flow"]
roles = ["Administrator"]
timeout_seconds = 5
""")
        self.script.with_name("flow_quality.py").write_bytes(Path("crates/scripting/examples/flow_quality.py").read_bytes())

    def add_batch_job(self):
        self.manifest.write_text(self.manifest.read_text() + """
[application_jobs.batch]
schema_version = 1
name = "Estimate batch"
path = "scripts/batch.py"
tags = ["mb/flow"]
roles = ["Administrator"]
timeout_seconds = 5

[application_jobs.batch.parameters]
minutes = { type = "number", min = 1, max = 60 }
batch_id = { type = "text", max_length = 16 }
unit = { type = "choice", options = ["L", "m3"] }
include_quality = { type = "boolean" }
""")
        self.script.with_name("batch.py").write_bytes(Path("crates/scripting/examples/batch.py").read_bytes())

    def test_job_parameters(self):
        self.application_project()
        self.add_batch_job()
        source = self.manifest.read_text()
        for invalid in [source.replace("max = 60", "max = 0"), source.replace("max_length = 16", "max_length = 0"),
                        source.replace('"L", "m3"', '"L", "L"'), source.replace('"boolean"', '"script"')]:
            self.manifest.write_text(invalid)
            with self.assertRaisesRegex(ValueError, "parameter"):
                manager.plan(self.source, self.wheels)
        self.manifest.write_text(source)
        release = self.prepare()["release"]
        samples = self.store / "samples.json"
        samples.write_text('{"mb/flow":{"quality":"good","value":{"type":"real","value":100}}}')
        inputs = dict(minutes=2.5, batch_id="A1", unit="m3", include_quality=True)
        for invalid in [{}, dict(inputs, extra=True), dict(inputs, minutes=True), dict(inputs, minutes=61),
                        dict(inputs, minutes=float("nan")), dict(inputs, unit="kg"), dict(inputs, include_quality=1),
                        dict(inputs, batch_id="x"*17), dict(inputs, batch_id=" ")]:
            with self.assertRaisesRegex(ValueError, "parameter"):
                manager.application_test(Path(release), samples, "batch", invalid)
        command = [sys.executable, "-I", manager.__file__, "application", release, "--job", "batch",
                   "--samples", samples, "--parameters", json.dumps(inputs)]
        self.assertEqual(json.loads(subprocess.check_output(command))["result"], "A1: 0.25 m3 (good)")

    def test_job_catalog(self):
        self.application_project()
        self.add_quality_job()
        config = self.manifest.read_text()
        plan = manager.plan(self.source, self.wheels)
        self.assertIn("application_jobs", plan)
        self.assertEqual(plan["application_jobs"]["quality"]["name"], "Check quality")
        for invalid in [config.replace(".quality]", ".default]"), config.replace(".quality]", ".Bad-ID]"),
                        config.replace("flow_quality.py", "flow_check.py"),
                        config.replace('["Administrator"]', '["Viewer"]'),
                        config + "".join(f"\n[application_jobs.extra{index}]" for index in range(7))]:
            self.manifest.write_text(invalid)
            with self.assertRaisesRegex(ValueError, "job"):
                manager.plan(self.source, self.wheels)
        self.manifest.write_text(config.replace("[application_job]", "[application_jobs.rate]"))
        release = self.prepare()
        samples = self.store / "quality.json"
        samples.write_text('{"mb/flow":{"quality":"stale"}}')
        command = [sys.executable, "-I", manager.__file__, "application", release["release"],
                   "--job", "quality", "--samples", samples]
        self.assertEqual(json.loads(subprocess.check_output(command))["result"], "Flow quality stale")
        with self.assertRaisesRegex(ValueError, "job"):
            manager.application_test(Path(release["release"]), samples)

    def test_application_job(self):
        self.application_project()
        source = self.manifest.read_text()
        prefix, declaration = source.split("[application_job]")
        for invalid in [source.replace("flow_check.py", "flow.py"),
                        prefix + "[application_job]" + declaration.replace("Operator", "Viewer"),
                        source + "writes = ['mb/flow']", source + 'schedule = {}']:
            self.manifest.write_text(invalid)
            with self.assertRaises(ValueError):
                manager.plan(self.source, self.wheels)
        self.manifest.write_text(prefix.split("[report]")[0] + "[application_job]" + declaration.replace('["mb/flow"]', '[]'))
        plan = manager.plan(self.source, self.wheels)
        self.assertNotIn("report", plan)
        self.assertEqual(plan["application_job"]["tags"], [])
        self.manifest.write_text(source)
        samples = self.store.parent / "mock.json"
        samples.write_text('{"mb/flow":{"quality":"good","value":{"type":"real","value":12.5}}}')
        result = manager.application_test(Path(self.prepare()["release"]), samples)
        self.assertEqual(result["result"], "Hourly equivalent 750 L/h")
        self.assertEqual(result["progress"], [10, 75, 100])
        self.script.with_name("flow_check.py").write_text("def run(samples, progress): progress(101)")
        with self.assertRaisesRegex(ValueError, "progress"):
            manager.application_test(Path(self.prepare()["release"]), samples)

    def test_report_release(self):
        self.report_project()
        config = self.manifest.read_text()
        for old, new in [('Operator', 'Viewer'), ('scripts/flow.py', '../flow.py'), ('seconds = 5', 'seconds = 0')]:
            self.manifest.write_text(config.replace(old, new))
            with self.assertRaisesRegex(ValueError, "report"):
                self.prepare()
        self.manifest.write_text(config)
        release = Path(self.prepare()["release"])
        samples = self.store / "samples.json"
        samples.write_text('{"mb/flow":{"quality":"good","path":"mb/flow","ts_ms":0,"value":{"type":"real","value":12.5}}}')
        output = self.store / "result"
        self.assertIn("measurement accepted", manager.report(release, samples, output)["log"])
        self.assertEqual((output / "report.csv").read_text(),
                         "Measurement,Value,Unit\nFlow,12.5,L/min\nHourly equivalent,750.0,L/h\n")
        document = (output / "report.pdf").read_bytes()
        self.assertIn(b"296 590 Td (750.0)", document)
        self.assertTrue(document[int(document.split(b"startxref\n")[1].splitlines()[0]):].startswith(b"xref"))
        self.script.write_text('def report(samples): return [("=1", 1, "unit")]')
        with self.assertRaisesRegex(ValueError, "flow.py: ValueError"):
            manager.report(Path(self.prepare()["release"]), samples, self.store / "unsafe")

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        self.store = root / "store"
        self.source = root / "station"
        self.wheels = root / "wheels"
        self.wheels.mkdir()
        scripts = self.source / "scripts"
        scripts.mkdir(parents=True)
        self.script = scripts / "flow.py"
        self.script.write_text("import benchmath\nassert benchmath.double(4) == 8\n")
        (scripts / "scripts.json").write_text(json.dumps([
            {"id": "flow", "path": "scripts/flow.py", "enabled": True,
             "triggers": [{"kind": "on_tag_change", "path": "mb/flow"}]}
        ]))
        self.wheel = self.wheels / "benchmath-1.0-py3-none-any.whl"
        with zipfile.ZipFile(self.wheel, "w") as archive:
            prefix = "benchmath-1.0.dist-info/"
            archive.writestr("benchmath.py", "def double(value): return value * 2\n")
            archive.writestr(prefix + "METADATA", "Metadata-Version: 2.1\nName: benchmath\nVersion: 1.0\n")
            archive.writestr(prefix + "WHEEL", "Wheel-Version: 1.0\nGenerator: fixture\nRoot-Is-Purelib: true\nTag: py3-none-any\n")
            archive.writestr(prefix + "RECORD", "".join(name + ",,\n" for name in archive.namelist() + [prefix + "RECORD"]))
        self.manifest = self.source / "project.toml"
        self.base = f'''schema_version = 1
name = "station"
[[drivers]]
id = "mb"
type = "modbus"
[drivers.config]
transport = "tcp"
host = "127.0.0.1"
port = 0
[[tags]]
driver = "mb"
path = "mb/flow"
address = "1/input/0"
[python]
schema_version = 1
version = "{platform.python_version()}"
platform = "{sys.platform}"
machine = "{platform.machine()}"
requirements = ["benchmath"]
wheels = [{{name="benchmath",version="1.0",file="{self.wheel.name}",sha256="{hashlib.sha256(self.wheel.read_bytes()).hexdigest()}"}}]
'''
        self.manifest.write_text(self.base)

    def prepare(self):
        plan = manager.plan(self.source, self.wheels)
        return manager.prepare(self.source, self.wheels, self.store, plan["revision"])

    def test_offline_release_reuse_and_rollback(self):
        first = self.prepare()
        self.assertEqual(first, self.prepare())
        self.assertEqual(first, manager.verify(Path(first["release"])))
        subprocess.run([first["interpreter"], "-I", "-B", first["project"] + "/scripts/flow.py"], check=True)
        self.script.write_text("raise RuntimeError('never run while preparing')\n")
        second = self.prepare()
        self.assertNotEqual(first["revision"], second["revision"])
        self.assertEqual(first["interpreter"], second["interpreter"])
        self.assertEqual(first, manager.verify(Path(first["release"])))
        (Path(second["project"]) / "scripts/flow.py").write_text("pass")
        with self.assertRaisesRegex(ValueError, "revision"):
            manager.verify(Path(second["release"]))
        self.assertEqual(first, manager.verify(Path(first["release"])))
        package = next(Path(first["interpreter"]).parents[1].rglob("benchmath.py"))
        package.write_text("pass")
        with self.assertRaisesRegex(ValueError, "environment"):
            manager.verify(Path(first["release"]))

    def test_smoke_is_explicit_and_catches_missing_imports(self):
        self.script.write_text("import missing_bench_dependency\n")
        pending = self.prepare()
        with self.assertRaisesRegex(ValueError, "missing_bench_dependency"):
            manager.smoke(Path(pending["release"]))
        self.script.write_text("import benchmath, system\n")
        ready = self.prepare()
        self.assertEqual(manager.smoke(Path(ready["release"]))["loaded"], ["flow"])

    def test_no_packages_requires_no_installer(self):
        self.manifest.write_text(self.base.split("requirements =")[0] + "requirements = []\nwheels = []\n")
        self.script.write_text("import system\n")
        ready = self.prepare()
        self.assertEqual(manager.verify(Path(ready["release"])), ready)
        self.assertFalse(any(Path(ready["interpreter"]).parents[1].rglob("pip")))

    def test_preflight_failures_do_not_install(self):
        for current, replacement in [(platform.python_version(), "0.0.0"), (platform.machine(), "other"),
                                     ('sha256="', 'sha256="0'), ('file="', 'file="../')]:
            self.manifest.write_text(self.base.replace(current, replacement))
            with self.assertRaises(ValueError):
                self.prepare()
        self.manifest.write_text(self.base)
        reviewed = manager.plan(self.source, self.wheels)["revision"]
        with self.assertRaisesRegex(ValueError, "capacity"):
            manager.prepare(self.source, self.wheels, self.store, reviewed, capacity=1)
        self.script.write_text("if\n")
        with self.assertRaises(SyntaxError):
            self.prepare()
        self.script.write_text("pass\n")
        with self.assertRaisesRegex(ValueError, "review"):
            manager.prepare(self.source, self.wheels, self.store, reviewed)
        self.wheel.write_bytes(b"corrupt")
        with self.assertRaisesRegex(ValueError, "hash"):
            self.prepare()
        self.wheel.unlink()
        with self.assertRaisesRegex(ValueError, "missing"):
            self.prepare()
        self.assertFalse(self.store.exists())

    @unittest.skipUnless(os.getenv("OWHMI_TEST_GATEWAY") == "1", "set OWHMI_TEST_GATEWAY=1 after building the gateway and sim-modbus")
    def test_live_worker_upgrade_and_rollback(self):
        binaries = Path(__file__).resolve().parents[1] / "target/debug"
        gateway = binaries / "openwebhmi-gateway"
        variables = {**os.environ, "NO_COLOR": "1", "RUST_LOG": "info", "OPENWEBHMI_PYTHON": sys.executable}
        arguments = [gateway, "--bind", "127.0.0.1:0", "--dev-insecure"]
        cwd = self.source.parent

        def line(process, stream):
            with selectors.DefaultSelector() as selector:
                selector.register(stream, selectors.EVENT_READ)
                self.assertTrue(selector.select(15), "no worker or simulator response")
            response = stream.readline()
            self.assertTrue(response, f"unexpected exit {process.poll()}")
            return response

        def exercise(release, expected):
            with subprocess.Popen([*arguments, "--python-release", release["release"]],
                                  env=variables, cwd=cwd, stdout=subprocess.DEVNULL,
                                  stderr=subprocess.PIPE, text=True) as process:
                try:
                    self.assertEqual(json.loads(line(process, process.stderr)),
                                     [expected, release["interpreter"], True])
                finally:
                    if process.poll() is None:
                        process.send_signal(signal.SIGINT)
                        process.wait(timeout=15)
                self.assertEqual(process.returncode, 0)

        with subprocess.Popen([binaries / "sim-modbus", "--bind", "127.0.0.1:0"],
                              cwd=cwd, env=variables, stdout=subprocess.PIPE, text=True) as simulator:
            try:
                port = re.search(r"127[.]0[.]0[.]1:(\d+)", line(simulator, simulator.stdout))[1]
                manifest = self.base.replace("port = 0", "port = " + port).replace("1/input/0", "1/input/10")
                self.manifest.write_text(manifest)
                self.script.write_text("""import json, sys, system, benchmath
@system.on_tag_change("mb/flow")
def on_flow(sample):
    if sample["quality"] == "good":
        value = benchmath.double(sample["value"]["value"])
        print(json.dumps([value, sys.executable, bool(sys.flags.isolated)]), file=sys.stderr, flush=True)
""")
                registrations = self.script.parent / "scripts.json"
                enabled = registrations.read_text()
                registrations.write_text(enabled.replace("true", "false"))
                with subprocess.Popen([*arguments, "--project", self.manifest], cwd=cwd,
                                      env={**variables, "OPENWEBHMI_PYTHON": str(cwd / "missing")},
                                      stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as disabled:
                    try:
                        with selectors.DefaultSelector() as selector:
                            selector.register(disabled.stdout, selectors.EVENT_READ)
                            output = b""
                            while b"gateway listening" not in output:
                                self.assertTrue(selector.select(15), "disabled project did not start")
                                data = os.read(disabled.stdout.fileno(), 8192)
                                self.assertTrue(data, "disabled project failed to start")
                                output += data
                    finally:
                        if disabled.poll() is None:
                            disabled.send_signal(signal.SIGINT)
                            disabled.wait(timeout=15)
                registrations.write_text(enabled)
                direct = subprocess.run([*arguments, "--project", self.manifest], env=variables,
                                        cwd=cwd, capture_output=True, timeout=15)
                self.assertNotEqual(direct.returncode, 0)
                self.assertIn(b"--python-release", direct.stderr)
                original = self.prepare()
                exercise(original, 2468)
                old_hash = hashlib.sha256(self.wheel.read_bytes()).hexdigest()
                with zipfile.ZipFile(self.wheel) as archive:
                    contents = {name: archive.read(name) for name in archive.namelist()}
                contents["benchmath.py"] = b"def double(value): return value * 2 + 1\n"
                with zipfile.ZipFile(self.wheel, "w") as archive:
                    for name, body in contents.items():
                        archive.writestr(name, body)
                self.manifest.write_text(manifest.replace(old_hash, hashlib.sha256(self.wheel.read_bytes()).hexdigest()))
                revised = self.prepare()
                self.assertNotEqual(revised["environment"], original["environment"])
                exercise(revised, 2469)
                exercise(original, 2468)
                missing = subprocess.run([*arguments, "--python-release", original["release"]],
                                         env={**variables, "OPENWEBHMI_PYTHON": str(cwd / "missing")},
                                         cwd=cwd, capture_output=True, timeout=15)
                self.assertIn(b"cannot run CPython", missing.stderr)
                self.script.write_text("import unavailable_upgrade_module\n")
                invalid = self.prepare()
                self.script.write_text("import system\n")
                missing_handler = self.prepare()
                self.manifest.write_text(self.manifest.read_text().replace("1/input/10", "1/input/11"))
                incompatible = self.prepare()

                def cycle(restarted):
                    with subprocess.Popen([*arguments, "--python-release", original["release"], "--python-live"],
                                          env=variables, cwd=cwd, stdout=subprocess.DEVNULL,
                                          stderr=subprocess.PIPE, text=True) as process:
                        try:
                            def reading(expected, release):
                                for _ in range(100):
                                    raw = line(process, process.stderr)
                                    if raw.startswith("[") and json.loads(raw) == [expected, release["interpreter"], True]:
                                        return
                                self.fail("new worker did not produce expected sample")

                            reading(2469 if restarted else 2468, revised if restarted else original)
                            current = self.live("status")
                            if not restarted:
                                self.assertEqual(current["active"], original["revision"])
                                self.assertEqual(current["runtime"], original["runtime"])
                                self.assertNotEqual(current["runtime"], incompatible["runtime"])
                                self.assertIn("incompatible", self.live("publish", current, incompatible, False)["error"])
                                self.assertFalse(self.live("publish", current, invalid, False)["ok"])
                                self.assertFalse(self.live("publish", current, missing_handler, False)["ok"])
                                self.assertEqual(self.live("status"), current)
                                reading(2468, original)
                                updated = self.live("publish", current, revised)
                                self.assertEqual(updated["environment"], revised["environment"])
                                self.assertEqual(updated["previous"], original["revision"])
                                reading(2469, revised)
                                self.assertFalse(self.live("publish", current, revised, False)["ok"])
                            else:
                                self.assertEqual(current["active"], revised["revision"])
                                restored = self.live("rollback", current, original)
                                self.assertEqual(restored["generation"], 2)
                                stale = {**restored, "generation": 0}
                                self.assertIn("stale", self.live("publish", stale, revised, False)["error"])
                                reading(2468, original)
                        finally:
                            if process.poll() is None:
                                process.send_signal(signal.SIGINT)
                                process.wait(timeout=15)
                        self.assertEqual(process.returncode, 0)

                cycle(False)
                cycle(True)
                (Path(revised["project"]) / "scripts/flow.py").write_text("pass")
                changed = subprocess.run([*arguments, "--python-release", revised["release"]],
                                         env=variables, cwd=cwd, capture_output=True, timeout=15)
                self.assertNotEqual(changed.returncode, 0)
                self.assertIn(b"revision mismatch", changed.stderr)
            finally:
                simulator.terminate()

    def test_install_failure_keeps_previous_release(self):
        first = self.prepare()
        self.manifest.write_text(self.base.replace("benchmath", "wrongname"))
        self.wheel.rename(self.wheels / self.wheel.name.replace("benchmath", "wrongname"))
        with self.assertRaises(ValueError):
            self.prepare()
        self.assertEqual(first, manager.verify(Path(first["release"])))
        self.assertEqual(len(list(Path(first["release"]).parent.iterdir())), 1)


if __name__ == "__main__":
    unittest.main()
