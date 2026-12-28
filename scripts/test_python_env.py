"""Controlled local wheel and release lifecycle tests. No registry or public packages."""
import contextlib
import csv
import hashlib
import json
import math
import os
import platform
import queue
import re
import runpy
import secrets
import selectors
import signal
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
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

    def test_schedule_policy(self):
        script = self.schedule()
        trigger = script["triggers"][0]
        trigger.update(missed="run_once", retry={"max_retries": 2, "delay_seconds": 5})
        registrations = self.script.with_name("scripts.json")
        registrations.write_text(json.dumps([script]))
        manager.plan(self.source, self.wheels)
        for invalid in [{"missed": "all"}, {"retry": {}}, {"retry": {"max_retries": 4, "delay_seconds": 1}},
                        {"retry": {"max_retries": True, "delay_seconds": 1}},
                        {"retry": {"max_retries": 1, "delay_seconds": 0}}]:
            registrations.write_text(json.dumps([{**script, "triggers": [{**trigger, **invalid}]}]))
            with self.assertRaisesRegex(ValueError, "scheduled job"):
                manager.plan(self.source, self.wheels)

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
        history = manager.schedules(self.store / "station", "flow", 100)
        states = [item["state"] for item in history["runs"]]
        self.assertIn("cancelled", states)
        self.assertIn("complete", states)
        self.assertGreaterEqual(states.count("timeout"), 2)

    @unittest.skipUnless(os.getenv("OWHMI_TEST_GATEWAY") == "1", "requires Linux gateway and sim-modbus")
    def test_schedule_recovery(self):
        self.application_project()
        script = self.schedule(60000)
        script["triggers"][0].update(missed="run_once", retry={"max_retries": 1, "delay_seconds": 1})
        self.script.with_name("scripts.json").write_text(json.dumps([script]))
        self.manifest.write_text(self.manifest.read_text().replace('path = "scripts/flow.py"', 'path = "scripts/summary.py"')
                                 + "\n[calculation_limits]\nmax_workers=1\nmemory_mib=128\ncpu_seconds=3\n")
        self.script.with_name("summary.py").write_bytes(Path("crates/scripting/examples/flow_report.py").read_bytes())
        marker = self.source.parent / "attempt"
        self.script.write_text(f"""import resource, signal, system, threading
from pathlib import Path
def job():
    assert resource.getrlimit(resource.RLIMIT_AS) == (128 << 20, 128 << 20)
    assert 0 < signal.getitimer(signal.ITIMER_PROF)[0] <= 3.1
    marker = Path({str(marker)!r})
    if not marker.exists():
        marker.touch()
        raise ValueError("first attempt")
    system.util.log("Retry entered")
    threading.Event().wait()
""")
        release, gateway, variables, _ = self.simulated_gateway()
        base = self.store / "station"

        def status():
            output = subprocess.check_output([sys.executable, "-I", manager.__file__, "schedules", base,
                                              "--job", "flow", "--limit", "4"], timeout=10)
            return json.loads(output)

        with selectors.DefaultSelector() as selector:
            selector.register(gateway.stdout, selectors.EVENT_READ)
            output = b""
            while b"Retry entered" not in output:
                self.assertTrue(selector.select(15), "missing retry")
                chunk = os.read(gateway.stdout.fileno(), 8192)
                self.assertTrue(chunk, "gateway stopped")
                output += chunk
        runs = status()["runs"]
        self.assertEqual([(run["attempt"], run["state"]) for run in runs], [(2, "running"), (1, "failed")])
        self.assertEqual(runs[0]["due_ms"], runs[1]["finished_ms"] + 1000)
        queued = json.loads(subprocess.check_output(["node", "--no-warnings", "scripts/reports.ts", "station",
                                                     "job-start", release["revision"]], env=variables, timeout=35))
        self.assertEqual(queued["resources"]["active"], 1)
        self.assertEqual(queued["jobs"][0]["state"], "queued")
        gateway.send_signal(signal.SIGINT)
        self.assertEqual(gateway.wait(timeout=15), 0)
        self.assertEqual(status()["runs"][0]["state"], "interrupted")
        self.restart_gateway()
        restored = status()
        self.assertEqual(restored["schedules"][0]["attempt"], 1)
        self.assertEqual(restored["runs"][0]["state"], "interrupted")
        self.assertEqual(manager.schedules(base, "other", 1)["runs"], [])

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
        with subprocess.Popen([binary, "--bind", "127.0.0.1:0", "--dev-insecure", "--data-dir", ".",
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
        variables = {**os.environ, "NO_COLOR": "1", "RUST_LOG": "info", "OPENWEBHMI_PYTHON": sys.executable,
                     "OPENWEBHMI_AUDIT_HMAC_KEY": secrets.token_hex(32)}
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
        gateway = start("openwebhmi-gateway", "--dev-insecure", "--data-dir", ".", "--python-release", release["release"],
                        *(["--python-live"] if live_mode else []))
        port, output = address(gateway, b"gateway listening")
        variables.update(OWHMI_GATEWAY="ws://127.0.0.1:" + port, OWHMI_USER="admin",
                         OWHMI_PASSWORD=re.search(rb"password=(\S+)", output)[1].decode())

        def restart():
            process = start("openwebhmi-gateway", "--dev-insecure", "--data-dir", ".",
                            "--python-release", release["release"], "--python-live")
            port, _ = address(process, b"gateway listening")
            variables["OWHMI_GATEWAY"] = "ws://127.0.0.1:" + port
            return process

        self.restart_gateway = restart
        return release, gateway, variables, output

    @unittest.skipUnless(os.getenv("OWHMI_TEST_GATEWAY") == "1", "requires Linux gateway and sim-modbus")
    def test_shared_worker_limit(self):
        self.application_project()
        self.add_quality_job()
        self.script.with_name("flow_check.py").write_text("""
import resource, threading
def run(samples, progress):
    assert resource.getrlimit(resource.RLIMIT_CPU) == (3, 3)
    assert resource.getrlimit(resource.RLIMIT_AS) == (128 << 20, 128 << 20)
    progress(42)
    threading.Event().wait()
""")
        original, _, variables, _ = self.simulated_gateway()
        self.manifest.write_text(self.manifest.read_text() + """
[calculation_limits]
max_workers = 1
queue_depth = 1
cpu_seconds = 3
memory_mib = 128
""")
        limited = self.prepare()
        active = self.live("publish", self.live("status"), limited)
        command = ["node", "--no-warnings", "scripts/reports.ts", "station"]

        def cli(*args):
            return json.loads(subprocess.check_output([*command, *args], env=variables, timeout=35))

        def until_state(action, state):
            for _ in range(10):
                job = cli(action)["jobs"][0]
                if job["state"] == state:
                    return job
            self.fail(f"expected {state}, got {job}")

        running = cli("job-start", limited["revision"])["jobs"][0]
        for _ in range(10):
            if cli("job-list")["jobs"][0]["progress"] == 42:
                break
        else:
            self.fail("worker did not confirm resource limits")
        workload = ["job-start", limited["revision"], "--job", "quality"]
        waiting = cli(*workload)["jobs"][0]
        self.assertEqual(waiting["state"], "queued")
        denied = subprocess.run([*command, *workload], env=variables, capture_output=True, timeout=35)
        self.assertNotEqual(denied.returncode, 0)
        self.assertEqual(json.loads(denied.stderr)["error"], "Job queue full")
        report = cli("start")
        self.assertEqual(report["resources"], {"limits": {"max_workers": 1, "queue_depth": 1,
                         "cpu_seconds": 3, "memory_mib": 128}, "active": 1, "queued": 2, "rejected": 1})
        self.assertEqual(report["jobs"][0]["state"], "queued")
        cli("job-cancel", waiting["id"], "--job", "quality")
        self.assertEqual(cli("list")["resources"]["queued"], 1)
        cli("job-cancel", running["id"])
        until_state("job-list", "cancelled")
        until_state("list", "complete")
        self.assertEqual(cli("job-history", "--job", "quality")["jobs"][0]["state"], "cancelled")
        self.live("rollback", active, original)
        restored = cli("list")["resources"]
        self.assertEqual(restored["limits"]["max_workers"], 3)
        self.assertEqual(restored["rejected"], 0)

    @unittest.skipUnless(os.getenv("OWHMI_TEST_GATEWAY") == "1", "requires Linux gateway and sim-modbus")
    def test_python_capacity(self):
        self.report_project()
        root = self.source.parent
        stack = self.enterContext(contextlib.ExitStack())

        def listener(name):
            server = stack.enter_context(socket.socket(socket.AF_UNIX))
            server.bind(str(root / name))
            server.listen()
            server.settimeout(10)
            return server

        events = listener("events")
        workers = listener("workers")
        self.script.with_name("scripts.json").write_text(json.dumps([{
            "id": "watch", "path": "scripts/watch.py", "enabled": True,
            "triggers": [{"kind": "on_tag_change", "path": "mb/flow"}]
        }]))
        self.script.with_name("watch.py").write_text(f"""
import json, os, socket, system, time
channel = None

@system.on_tag_change("mb/flow")
def watch(sample):
    global channel
    if sample["quality"] == "good":
        if channel is None:
            channel = socket.socket(socket.AF_UNIX)
            channel.connect({str(root / 'events')!r})
        event = [os.getpid(), time.monotonic_ns(), time.time_ns() // 1000000,
                 sample["ts_ms"], sample["value"]["value"]]
        channel.sendall(json.dumps(event).encode() + b"\\n")
""")
        # Synchronize on worker readiness and actual handler callbacks. No
        # assumed startup delay or fixed-duration load generator.
        self.script.with_name("load_gate.py").write_text(f"""
import os, select, socket

def hold():
    with socket.socket(socket.AF_UNIX) as channel:
        channel.connect({str(root / 'workers')!r})
        channel.sendall(os.getpid().to_bytes(4))
        if channel.recv(1) != b"B":
            raise RuntimeError("expected burn")
        channel.sendall(b"B")
        while not select.select([channel], [], [], 0)[0]:
            sum(i * i for i in range(10000))
        if channel.recv(1) != b"P":
            raise RuntimeError("expected pause")
        channel.sendall(b"P")
        if channel.recv(1) == b"X":
            os._exit(17)
""")
        self.script.write_text("""from load_gate import hold
def report(samples):
    hold()
    return [("Flow", samples["mb/flow"]["value"]["value"], "L/min")]
""")
        manifest = self.manifest.read_text().replace("port = 0", "port = 0\npoll_rate_ms = 50").replace(
            "timeout_seconds = 5", "timeout_seconds = 60")
        jobs = [f"load{index}" for index in range(8)]
        for name in jobs:
            self.script.with_name(name + ".py").write_text("""from load_gate import hold
def run(samples, progress, parameters):
    progress(50)
    if parameters["slot"] == 0:
        hold()
    return str(parameters["slot"])
""")
            manifest += f"""
[application_jobs.{name}]
schema_version = 1
name = "{name}"
path = "scripts/{name}.py"
tags = []
roles = ["Administrator"]
timeout_seconds = 60
[application_jobs.{name}.parameters]
slot = {{ type = "number", min = 0, max = 5 }}
"""
        self.manifest.write_text(manifest)
        # Terminal events for forty runs exceed the captured stdout pipe.
        # Drain it through shutdown so logging cannot block gateway tasks.
        def drain(descriptor):
            with os.fdopen(descriptor, "rb") as logs:
                while logs.read(65536):
                    pass

        release, gateway, variables, _ = self.simulated_gateway()
        reader = threading.Thread(target=drain, args=(os.dup(gateway.stdout.fileno()),), daemon=True)
        reader.start()
        stack.callback(reader.join, 5)
        channel = stack.enter_context(events.accept()[0])
        channel.settimeout(8)
        stream = stack.enter_context(channel.makefile("rb"))
        handler = json.loads(stream.readline())[0]

        def readings():
            threshold = time.monotonic_ns()
            samples = []
            while len(samples) < 30:
                pid, observed, received, stamp, value = json.loads(stream.readline())
                self.assertEqual((pid, value), (handler, 1234))
                if observed >= threshold:
                    samples.append((observed, stamp, received - stamp))
            gaps = [(right[0] - left[0]) / 1e6 for left, right in zip(samples, samples[1:])]
            self.assertTrue(all(right[1] > left[1] for left, right in zip(samples, samples[1:])))
            return {"callbacks": len(samples), "max_gap_ms": round(max(gaps), 2),
                    "p95_gap_ms": round(sorted(gaps)[math.ceil(len(gaps) * 0.95) - 1], 2),
                    "max_sample_age_ms": max(item[2] for item in samples)}

        def rss(pid):
            return int(re.search(r"VmRSS:\s+(\d+)", Path(f"/proc/{pid}/status").read_text())[1])

        def cpu(pid):
            fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
            return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")

        client = subprocess.Popen(["node", "--no-warnings", "scripts/test_reports.ts", root, "--capacity"],
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=variables, text=True)

        def stop_client():
            client.stdin.close()
            client.wait(timeout=10)
            client.stdout.close()
        self.addCleanup(stop_client)

        def request(name, action, error=None, **args):
            message = {"job_id": name, "command": {"action": action, **args}}
            print(json.dumps(message), file=client.stdin, flush=True)
            line = client.stdout.readline()
            self.assertTrue(line, f"capacity client stopped during {action}")
            reply = json.loads(line)
            self.assertEqual(reply["error"], error)
            return reply["report"]

        def start(name, slot, error=None):
            return request(name, "job_start", error, revision=release["revision"], parameters={"slot": slot})

        baseline = readings()
        idle_rss = rss(gateway.pid) + rss(handler)
        gates = {}
        pids = {}
        running = {}
        for name in [*jobs, None]:
            result = start(name, 0) if name else request(None, "start")
            running[name] = result["jobs"][0]["id"]
            gate = stack.enter_context(workers.accept()[0])
            gate.settimeout(8)
            gates[name] = gate
            pids[name] = int.from_bytes(gate.recv(4, socket.MSG_WAITALL))
        self.assertEqual(len(set(pids.values()) | {handler}), 10)
        pending = {}
        for name in jobs:
            pending[name] = [start(name, slot)["jobs"][0]["id"] for slot in range(1, 5)]
            self.assertIsNone(start(name, 5, "Job queue full"))
            snapshot = request(name, "job_list")["jobs"]
            self.assertEqual([item["state"] for item in snapshot], ["queued"] * 4 + ["running"])

        resources = request(jobs[0], "job_list")["resources"]
        self.assertEqual((resources["active"], resources["queued"], resources["rejected"]), (9, 32, 8))
        self.assertEqual(resources["limits"]["max_workers"], 9)

        def synchronize(command):
            for gate in gates.values():
                gate.sendall(command)
            for gate in gates.values():
                self.assertEqual(gate.recv(1), command)

        synchronize(b"B")
        begin = time.monotonic()
        initial = {pid: cpu(pid) for pid in pids.values()}
        loaded = readings()
        ticks = [cpu(pid) - initial[pid] for pid in pids.values()]
        elapsed = time.monotonic() - begin
        memory = {"gateway": rss(gateway.pid), "handler": rss(handler), "report": rss(pids[None]),
                  "applications": sum(rss(pids[name]) for name in jobs)}
        self.assertGreater(min(ticks), 0)
        for name in jobs:
            self.assertIsNone(start(name, 5, "Job queue full"))
        request(jobs[0], "job_cancel", id=pending[jobs[0]][0])
        request(jobs[0], "job_cancel", id=running[jobs[0]])
        self.assertEqual(gates[jobs[0]].recv(1), b"")
        del gates[jobs[0]]
        synchronize(b"P")
        gates[jobs[1]].sendall(b"X")
        for name in [*jobs[2:], None]:
            gates[name].sendall(b"F")

        def terminal(name):
            while True:
                result = request(name, "job_list" if name else "list")
                if all(item["state"] not in ("queued", "running") for item in result["jobs"]):
                    return {item["id"]: item for item in result["jobs"]}

        for name in jobs:
            finished = terminal(name)
            self.assertEqual(set(finished), {running[name], *pending[name]})
            first = finished[running[name]]
            if name == jobs[0]:
                self.assertEqual(first["state"], "cancelled")
            elif name == jobs[1]:
                self.assertEqual((first["state"], first["error"]), ("failed", "Job worker failed"))
            else:
                self.assertEqual(first["result"], "0")
            for slot, identifier in enumerate(pending[name], 1):
                item = finished[identifier]
                if name == jobs[0] and slot == 1:
                    self.assertEqual(item["state"], "cancelled")
                else:
                    self.assertEqual((item["state"], item["result"]), ("complete", str(slot)))
        self.assertEqual(terminal(None)[running[None]]["state"], "complete")
        resources = request(None, "list")["resources"]
        self.assertEqual((resources["active"], resources["queued"], resources["rejected"]), (0, 0, 16))
        self.assertIn("1234", request(None, "download", id=running[None], format="csv")["data"])
        # A stopped gateway must close the child even while it is inside user code.
        start(jobs[1], 0)
        last = stack.enter_context(workers.accept()[0])
        last.settimeout(8)
        self.assertEqual(len(last.recv(4, socket.MSG_WAITALL)), 4)
        gateway.send_signal(signal.SIGINT)
        self.assertEqual(gateway.wait(timeout=15), 0)
        self.assertEqual(last.recv(1), b"")
        reader.join(5)
        self.assertFalse(reader.is_alive())
        print(json.dumps({"profile": "python-capacity-v1", "baseline": baseline, "loaded": loaded,
                          "idle_rss_kib": idle_rss, "loaded_rss_kib": memory, "total_rss_kib": sum(memory.values()),
                          "calculation_cpu_cores": round(sum(ticks) / elapsed, 2),
                          "logical_cpus": len(os.sched_getaffinity(0)), "python": platform.python_version()}))

    @unittest.skipUnless(os.getenv("OWHMI_TEST_GATEWAY") == "1", "requires local gateway and sim-modbus")
    def test_pinned_catalog(self):
        self.application_project()
        self.add_quality_job()
        self.manifest.write_text(self.manifest.read_text().replace("[application_job]", "[application_jobs.rate]"))
        self.manifest.write_text(self.manifest.read_text() + "\n[calculation_limits]\nmax_workers = 1\nqueue_depth = 2\n")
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
        self.assertEqual(catalog["resources"]["limits"]["max_workers"], 1)
        self.assertEqual(catalog["resources"]["limits"]["queue_depth"], 2)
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

    def test_calculation_limits(self):
        self.application_project()
        source = self.manifest.read_text() + "\n[calculation_limits]\n"
        for invalid in ["max_workers = 0", "max_workers = 18", "queue_depth = true", "queue_depth = 5",
                        "memory_mib = 257", "memory_mib = 1", "cpu_seconds = 11", "unknown = 1"]:
            self.manifest.write_text(source + invalid)
            with self.assertRaisesRegex(ValueError, "calculation limits"):
                manager.plan(self.source, self.wheels)
        self.manifest.write_text(source + "max_workers = 1\nqueue_depth = 2\nmemory_mib = 128\ncpu_seconds = 3\n")
        probe = """import resource
def limits():
    assert resource.getrlimit(resource.RLIMIT_CPU) == (3, 3)
    assert resource.getrlimit(resource.RLIMIT_AS) == (128 << 20, 128 << 20)
"""
        self.script.write_text(probe + 'def report(samples):\n    limits()\n    return [("Flow", 1, "L")]\n')
        self.script.with_name("flow_check.py").write_text(probe + 'def run(samples, progress):\n    limits()\n    return "ok"\n')
        release = Path(self.prepare()["release"])
        samples = self.store / "inputs.json"
        samples.write_text('{"mb/flow":null}')
        self.assertEqual(manager.application_test(release, samples)["result"], "ok")
        manager.report(release, samples, self.store / "files")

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

    def test_report_layout_and_csv(self):
        renderer = runpy.run_path("crates/scripting/python/_report.py")
        rows = [[f'Flow ({index}), "A" \\ line', index, "L/min"] for index in range(24)]
        self.script.write_text(f"def report(samples): return {rows!r}")
        original = sys.path.copy()
        try:
            files = renderer["calculate"](self.script, "Flow summary", {})
        finally:
            sys.path[:] = original
        self.assertEqual(list(csv.reader(files["csv"].splitlines())),
                         [["Measurement", "Value", "Unit"], *[[name, str(value), unit] for name, value, unit in rows]])
        document = files["pdf"].encode("ascii")
        self.assertIn(b"/MediaBox [0 0 612 792]", document)
        self.assertIn(b"40 704 Td (Flow summary)", document)
        for index in range(24):
            baseline = 614 - index * 24
            self.assertIn(fr'40 {baseline} Td (Flow \({index}\), "A" \\ line)'.encode(), document)
            self.assertIn(f"296 {baseline} Td ({index})".encode(), document)
            self.assertIn(f"480 {baseline} Td (L/min)".encode(), document)
        start = int(document.split(b"startxref\n")[1].splitlines()[0])
        table = document[start:].splitlines()
        self.assertEqual(table[:2], [b"xref", b"0 6"])
        for number, entry in enumerate(table[3:8], 1):
            offset = int(entry.split()[0])
            self.assertTrue(document[offset:].startswith(f"{number} 0 obj\n".encode()))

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
    def test_worker_upgrade_and_rollback(self):
        binaries = Path(__file__).resolve().parents[1] / "target/debug"
        suffix = ".exe" if os.name == "nt" else ""
        gateway = binaries / ("openwebhmi-gateway" + suffix)
        variables = {**os.environ, "NO_COLOR": "1", "RUST_LOG": "info", "OPENWEBHMI_PYTHON": sys.executable,
                     "OPENWEBHMI_AUDIT_HMAC_KEY": secrets.token_hex(32)}
        arguments = [gateway, "--bind", "127.0.0.1:0", "--dev-insecure", "--data-dir", "."]
        cwd = self.source.parent

        def line(process, stream):
            # Windows selectors only support sockets, not subprocess pipes.
            received = queue.Queue()
            threading.Thread(target=lambda: received.put(stream.readline()), daemon=True).start()
            try:
                response = received.get(timeout=15)
            except queue.Empty:
                self.fail("no worker or simulator response")
            self.assertTrue(response, f"unexpected exit {process.poll()}")
            return response

        def stop(process):
            if process.poll() is None:
                if os.name == "nt":
                    process.terminate()
                else:
                    process.send_signal(signal.SIGINT)
                process.wait(timeout=15)

        def exercise(release, expected):
            with subprocess.Popen([*arguments, "--python-release", release["release"]],
                                  env=variables, cwd=cwd, stdout=subprocess.DEVNULL,
                                  stderr=subprocess.PIPE, text=True) as process:
                try:
                    sample = line(process, process.stderr)
                    self.assertTrue(sample.startswith("["), sample)
                    self.assertEqual(json.loads(sample),
                                     [expected, release["interpreter"], True])
                finally:
                    stop(process)
                if os.name != "nt":
                    self.assertEqual(process.returncode, 0)

        with subprocess.Popen([binaries / ("sim-modbus" + suffix), "--bind", "127.0.0.1:0"],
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
                        for _ in range(100):
                            if b"gateway listening" in line(disabled, disabled.stdout):
                                break
                        else:
                            self.fail("disabled project did not start")
                    finally:
                        stop(disabled)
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

                if sys.platform == "linux":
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
