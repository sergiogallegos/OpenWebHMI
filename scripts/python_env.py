"""Prepare and check offline CPython releases for trusted file-based projects."""
import argparse
import contextlib
import hashlib
import json
import importlib.metadata
import os
import platform
import re
import shutil
import socket
import sqlite3
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

MIB = 1 << 20
MAX_FILES = 4096


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def file_hash(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def target():
    require(sys.implementation.name == "cpython" and sys.version_info >= (3, 11), "CPython 3.11+ required")
    return {"version": platform.python_version(), "platform": sys.platform, "machine": platform.machine()}


def lock_for(source):
    manifest = source / "project.toml"
    require(manifest.is_file() and not manifest.is_symlink() and manifest.stat().st_size <= MIB, "invalid project.toml")
    lock = tomllib.loads(manifest.read_text("utf-8")).get("python")
    require(isinstance(lock, dict) and set(lock) == {"schema_version", "requirements", "wheels", *target()}
            and lock["schema_version"] == 1, "expected a schema 1 [python] lock")
    for key, value in target().items():
        require(lock[key] == value, f"incompatible {key}, expected {value}")
    wheels = lock["wheels"]
    require(isinstance(wheels, list) and len(wheels) <= 64, "expected at most 64 wheels")
    names = set()
    for item in wheels:
        require(isinstance(item, dict) and set(item) == {"name", "version", "file", "sha256"}
                and all(isinstance(field, str) for field in item.values()), "invalid wheel record")
        name, version = item["name"], item["version"]
        require(re.fullmatch("[a-z0-9]+(?:-[a-z0-9]+)*", name) and name not in names
                and re.fullmatch("[0-9]+(?:[.][0-9]+)*", version), "invalid or duplicate package")
        require(item["file"] == f"{name.replace('-', '_')}-{version}-py3-none-any.whl"
                and re.fullmatch("[0-9a-f]{64}", item["sha256"]), "expected a locked py3-none-any wheel")
        names.add(name)
    direct = lock["requirements"]
    require(isinstance(direct, list) and all(isinstance(name, str) and name in names for name in direct)
            and len(set(direct)) == len(direct), "direct requirement missing from lock")
    return lock


def inventory(root, project=False):
    files = {}
    size = 0
    for path in root.rglob("*"):
        relative = path.relative_to(root)
        if project and relative.parts[0] not in {"project.toml", "scripts", "views", "tags", "alarms", "theme"}:
            continue
        if not project and str(relative) == "lib64" and path.is_symlink() and os.readlink(path) == "lib":
            files["lib64"] = "link:lib"
            continue
        require(not path.is_symlink(), f"unexpected link: {relative}")
        if path.is_dir():
            continue
        require(path.is_file() and len(files) < MAX_FILES, "invalid or oversized file set")
        size += path.stat().st_size
        require(size <= (16 if project else 512) * MIB, "file size budget exceeded")
        if project:
            require(relative.name == "project.toml" or path.suffix == ".json" or
                    (relative.parts[0] == "scripts" and path.suffix == ".py"), f"unsupported artifact: {relative}")
            if path.suffix == ".py":
                compile(path.read_bytes(), str(relative), "exec")
            if path.suffix == ".json":
                json.loads(path.read_bytes())
        files[relative.as_posix()] = file_hash(path)
    return files


def parameter_number(value):
    return type(value) in (int, float) and abs(value) <= 9007199254740991


def parameter_schema(fields):
    require(isinstance(fields, dict) and 1 <= len(fields) <= 12, "expected 1 to 12 job parameters")
    for key, field in fields.items():
        require(re.fullmatch("[a-z][a-z0-9_]{0,31}", key) and isinstance(field, dict), "invalid job parameter")
        kind = field.get("type")
        options = field.get("options")
        valid = (
            (kind == "boolean" and set(field) == {"type"})
            or (kind == "number" and set(field) == {"type", "min", "max"}
                and parameter_number(field["min"]) and parameter_number(field["max"]) and field["min"] <= field["max"])
            or (kind == "text" and set(field) == {"type", "max_length"}
                and type(field["max_length"]) is int and 1 <= field["max_length"] <= 256)
            or (kind == "choice" and set(field) == {"type", "options"} and isinstance(options, list)
                and 2 <= len(options) <= 16 and all(isinstance(item, str) and item.isprintable()
                and item.strip() and len(item) <= 48 for item in options) and len(set(options)) == len(options))
        )
        require(valid, f"invalid job parameter definition: {key}")


def validate_parameters(fields, values):
    require(isinstance(values, dict) and values.keys() == fields.keys(), "expected declared job parameters")
    for key, field in fields.items():
        value = values[key]
        kind = field["type"]
        valid = (
            (kind == "boolean" and type(value) is bool)
            or (kind == "number" and parameter_number(value) and field["min"] <= value <= field["max"])
            or (kind == "text" and isinstance(value, str) and value.strip() and len(value) <= field["max_length"]
                and all(ord(character) >= 32 and not 127 <= ord(character) <= 159 for character in value))
            or (kind == "choice" and value in field["options"])
        )
        require(valid, f"invalid job parameter: {key}")


def calculation_config(config, files, scripts, section):
    label = section.replace("_", " ")
    required = {"schema_version", "path", "name", "tags", "roles", "timeout_seconds"}
    optional = {"schedule", "records"} if section == "report" else {"parameters"}
    require(sys.platform == "linux" and isinstance(config, dict) and set(config) - optional == required
            and type(config["schema_version"]) is int and config["schema_version"] == 1, f"expected Linux {label} schema 1")
    path = config["path"]
    require(isinstance(path, str) and re.fullmatch(r"scripts/[A-Za-z0-9_-]+\.py", path) and path in files
            and all(item["path"] != path for item in scripts), f"invalid or shared {label} entry point")
    name = config["name"]
    require(isinstance(name, str) and name.isascii() and name.isprintable() and 1 <= len(name) <= 42
            and name.strip() and not name.lstrip().startswith(("=", "+", "-", "@")), f"invalid {label} title")
    for key, limit in [("tags", 32), ("roles", 3)]:
        values = config[key]
        minimum = 0 if key == "tags" and ("records" in config or section == "application_job") else 1
        require(isinstance(values, list) and minimum <= len(values) <= limit
                and all(isinstance(value, str) and value.strip() for value in values)
                and len(set(values)) == len(values), f"invalid {label} {key}")
    require(set(config["roles"]) <= {"Administrator", "Designer", "Operator"}, f"invalid {label} role")
    timeout = config["timeout_seconds"]
    require(type(timeout) is int and 1 <= timeout <= 60, f"invalid {label} timeout")
    if "schedule" in config:
        schedule = config["schedule"]
        require(isinstance(schedule, dict) and set(schedule) == {"identity", "every_seconds"}
                and isinstance(schedule["identity"], str) and re.fullmatch("[A-Za-z0-9_-]{1,64}", schedule["identity"])
                and type(schedule["every_seconds"]) is int and 5 <= schedule["every_seconds"] <= 86400,
                "invalid report schedule")
    if section == "application_job":
        if "parameters" in config:
            parameter_schema(config["parameters"])
        config["application"] = True
    return config


def worker_limits(verified):
    limits = verified["calculation_limits"]
    return [str(limits["memory_mib"]), str(limits["cpu_seconds"])]


def application_test(release, samples, job_id="default", parameters=None):
    verified = verify(release)
    config = (verified.get("application_job") if job_id == "default"
              else verified.get("application_jobs", {}).get(job_id))
    require(config, "unknown application job, use --job ID for a named job")
    require(samples.stat().st_size <= 65536, "oversized job input")
    payload = samples.read_bytes()
    data = json.loads(payload)
    require(isinstance(data, dict) and data.keys() == set(config["tags"]), "expected declared job inputs")
    values = {} if parameters is None else parameters
    validate_parameters(config.get("parameters", {}), values)
    if values:
        payload = json.dumps([data, values], ensure_ascii=False, separators=(",", ":")).encode()
        require(len(payload) <= 65536, "oversized job input")
    worker = Path(__file__).resolve().parents[1] / "crates/scripting/python/_report.py"
    with tempfile.TemporaryFile() as result:
        process = subprocess.run([verified["interpreter"], "-I", "-B", worker,
                                  Path(verified["project"]) / config["path"], config["name"], *worker_limits(verified),
                                  "--application",
                                  *(["--parameters"] if values else [])],
                                 input=payload, stdout=result, stderr=subprocess.DEVNULL, env={"PATH": os.defpath},
                                 timeout=config["timeout_seconds"])
        result.seek(0)
        output = result.read(65537)
    require(process.returncode == 0 and 0 < len(output) <= 65536, "application worker failed")
    *steps, response = [json.loads(line) for line in output.splitlines()]
    require("error" not in response, response.get("error"))
    return {"revision": verified["revision"], "job_id": job_id, **response, "progress": [step["progress"] for step in steps] + [100]}


def test_job(release, identifier, samples):
    verified = verify(release)
    project = Path(verified["project"])
    scripts = json.loads((project / "scripts/scripts.json").read_bytes())
    script = next((item for item in scripts if item["id"] == identifier), None)
    require(script and scheduled_job(script), "unknown scheduled job")
    require(samples.stat().st_size <= 65536, "oversized job input")
    payload = samples.read_bytes()
    data = json.loads(payload)
    require(isinstance(data, dict) and data.keys() == set(script["triggers"][0]["reads"]),
            "expected exactly the declared job inputs")
    worker = Path(__file__).resolve().parents[1] / "crates/scripting/python/_runner.py"
    with tempfile.TemporaryFile() as result:
        process = subprocess.run([verified["interpreter"], "-I", "-B", worker, "--script-id", identifier,
                                  "--require-job", "--job-limits", *worker_limits(verified), "--job-fixture", project / script["path"]],
                                 input=payload, stdout=result, stderr=subprocess.DEVNULL, env={"PATH": os.defpath},
                                 timeout=script["handler_timeout_ms"] / 1000 + 5)
        result.seek(0)
        response = json.loads(result.read(65537))
    require(process.returncode == 0 and "logs" in response,
            f"{script['path']}: {response.get('traceback', 'job fixture failed')}")
    return {"script": identifier, "revision": verified["revision"], "logs": response["logs"]}


def report(release, samples, output):
    verified = verify(release)
    require("report" in verified, "no configured report")
    config = verified["report"]
    require(samples.stat().st_size <= 65536, "oversized report input")
    payload = samples.read_bytes()
    data = json.loads(payload)
    keys = set(config["tags"])
    if "records" in config:
        keys.add("$records")
        require(isinstance(data, dict) and isinstance(data.get("$records"), list)
                and len(data["$records"]) <= config["records"]["limit"], "invalid mock database rows")
    require(isinstance(data, dict) and data.keys() == keys, "expected declared report inputs")
    worker = Path(__file__).resolve().parents[1] / "crates/scripting/python/_report.py"
    with tempfile.TemporaryFile() as result:
        process = subprocess.run([verified["interpreter"], "-I", "-B", worker,
                                  Path(verified["project"]) / config["path"], config["name"], *worker_limits(verified)],
                                 input=payload, stdout=result, env={"PATH": "/usr/bin:/bin"},
                                 timeout=config["timeout_seconds"])
        result.seek(0)
        require(process.returncode == 0, "report worker failed")
        files = json.loads(result.read(65537))
    require("error" not in files, files.get("error"))
    output.mkdir(mode=0o700)
    for extension in ("csv", "pdf"):
        (output / f"report.{extension}").write_bytes(files[extension].encode("ascii"))
    return {"revision": verified["revision"], "output": str(output), "log": files["log"]}


def database_config(source, scripts, report):
    config = tomllib.loads((source / "project.toml").read_text("utf-8")).get("database")
    if config is None:
        require("records" not in report, "missing report database")
        return {}
    require(sys.platform == "linux" and isinstance(config, dict)
            and set(config) == {"schema_version", "connections"}
            and type(config["schema_version"]) is int and config["schema_version"] == 1,
            "expected Linux database schema 1")
    connections = config["connections"]
    require(isinstance(connections, dict) and 1 <= len(connections) <= 8,
            "expected 1 to 8 database connections")
    def identifier(name):
        return isinstance(name, str) and re.fullmatch("[a-z][a-z0-9_]{0,31}", name)
    for name, connection in connections.items():
        require(identifier(name) and isinstance(connection, dict)
                and set(connection) == {"readers", "writers", "tables"},
                "invalid database connection, expected readers, writers and tables only")
        for key in ("readers", "writers"):
            grants = connection[key]
            require(isinstance(grants, list) and len(grants) <= 32
                    and all(isinstance(item, str) and (item in scripts or (item == "@report" and key == "readers")) for item in grants)
                    and len(grants) == len(set(grants)), f"invalid database {key}")
        tables = connection["tables"]
        require(isinstance(tables, dict) and 1 <= len(tables) <= 16, "expected 1 to 16 database tables")
        for table, columns in tables.items():
            require(identifier(table) and isinstance(columns, list) and 1 <= len(columns) <= 16
                    and all(identifier(column) for column in columns) and len(columns) == len(set(columns)),
                    "invalid database table or columns")
    if "records" in report:
        records = report["records"]
        require(isinstance(records, dict) and set(records) == {"connection", "table", "limit"}
                and identifier(records["connection"]) and identifier(records["table"])
                and type(records["limit"]) is int and 1 <= records["limit"] <= 100
                and "$records" not in report["tags"], "invalid database report selection")
        connection = connections.get(records["connection"])
        require(connection and "@report" in connection["readers"] and records["table"] in connection["tables"],
                "missing database read grant or table for report")
    return {"database": config}


def scheduled_job(script):
    triggers = script.get("triggers", [])
    require(isinstance(triggers, list) and all(isinstance(item, dict) for item in triggers),
            "invalid script triggers")
    if not any(item.get("kind") == "scheduled_job" for item in triggers):
        return False
    job = triggers[0]
    require(sys.platform == "linux" and len(triggers) == 1
            and set(job) - {"retry", "missed"} == {"kind", "schema_version", "identity", "every_seconds", "reads"}
            and type(job["schema_version"]) is int and job["schema_version"] == 1,
            "expected one Linux scheduled job schema 1")
    require(job.get("missed", "skip") in ("skip", "run_once"), "invalid scheduled job missed policy")
    if "retry" in job:
        retry = job["retry"]
        require(isinstance(retry, dict) and set(retry) == {"max_retries", "delay_seconds"}
                and type(retry["max_retries"]) is int and 1 <= retry["max_retries"] <= 3
                and type(retry["delay_seconds"]) is int and 1 <= retry["delay_seconds"] <= 300,
                "invalid scheduled job retry policy")
    reads = job["reads"]
    timeout = script.get("handler_timeout_ms")
    require(isinstance(job["identity"], str) and re.fullmatch("[A-Za-z0-9_-]{1,64}", job["identity"])
            and type(job["every_seconds"]) is int and 1 <= job["every_seconds"] <= 86400
            and type(timeout) is int and 100 <= timeout <= 60000
            and isinstance(reads, list) and len(reads) <= 32
            and all(isinstance(path, str) and path.strip() for path in reads)
            and len(reads) == len(set(reads)), "invalid scheduled job identity, interval, timeout or reads")
    return True


def calculation_limits(manifest, definitions):
    ranges = {"max_workers": (1, 17), "queue_depth": (1, 4), "memory_mib": (64, 256), "cpu_seconds": (1, 10)}
    limits = {key: upper for key, (_, upper) in ranges.items()}
    limits["max_workers"] = max(1, definitions)
    if "calculation_limits" in manifest:
        requested = manifest["calculation_limits"]
        require(definitions and isinstance(requested, dict) and requested and requested.keys() <= ranges.keys(),
                "expected calculation limits for a declared job or report")
        for key, value in requested.items():
            lower, upper = ranges[key]
            require(type(value) is int and lower <= value <= upper,
                    f"invalid calculation limits: {key} must be {lower} to {upper}")
        limits.update(requested)
    return limits


def describe(source):
    require(re.fullmatch("[A-Za-z0-9_-]{1,128}", source.name), "invalid project id")
    lock = lock_for(source)
    files = inventory(source, project=True)
    registrations = source / "scripts/scripts.json"
    require("scripts/scripts.json" in files, "expected scripts/scripts.json")
    scripts = json.loads(registrations.read_bytes())
    require(isinstance(scripts, list), "expected script registrations")
    require(all(not name.startswith("scripts/") or not name.endswith(".json") or name == "scripts/scripts.json"
                for name in files), "use only scripts/scripts.json for registrations")
    ids = set()
    for script in scripts:
        path = script.get("path") if isinstance(script, dict) else None
        require(isinstance(path, str) and path.startswith("scripts/") and path.endswith(".py") and path in files,
                "registered script missing from snapshot")
        identifier = script.get("id")
        require(isinstance(identifier, str) and identifier and identifier not in ids and identifier != "@report", "missing or duplicate script id")
        ids.add(identifier)
    scheduled = sum(scheduled_job(script) for script in scripts)
    require(scheduled <= 8, "at most eight scheduled jobs")
    manifest = tomllib.loads((source / "project.toml").read_text("utf-8"))
    metadata = {}
    paths = set()
    for section in ("report", "application_job"):
        if section in manifest:
            entry = calculation_config(manifest[section], files, scripts, section)
            require(entry["path"] not in paths, "shared application job path")
            paths.add(entry["path"])
            metadata[section] = entry
    if "application_jobs" in manifest:
        catalog = manifest["application_jobs"]
        require(isinstance(catalog, dict) and catalog and len(catalog) + ("application_job" in manifest) <= 8,
                "expected 1 to 8 application jobs including the default job")
        named = {}
        for job_id, config in sorted(catalog.items()):
            require(re.fullmatch("[a-z][a-z0-9_]{0,31}", job_id) and job_id != "default",
                    "invalid or reserved application job ID")
            entry = calculation_config(config, files, scripts, "application_job")
            require(entry["path"] not in paths, "shared application job path")
            paths.add(entry["path"])
            named[job_id] = {**entry, "job_id": job_id}
        metadata["application_jobs"] = named
    require(scripts or metadata, "expected script registrations, a report or an application job")
    metadata["scheduled_count"] = scheduled
    metadata["calculation_limits"] = calculation_limits(manifest, len(paths) + scheduled)
    metadata.update(database_config(source, ids, metadata.get("report", {})))
    environment = digest({"lock": lock, "executable": file_hash(Path(sys.executable)), "abi": sys.implementation.cache_tag})
    revision = digest({"project": source.name, "files": files, "environment": environment})
    return {**metadata, "project_id": source.name, "revision": revision, "environment": environment}, files, lock


def inspect_wheels(lock, folder):
    size = count = 0
    for item in lock["wheels"]:
        path = folder / item["file"]
        require(path.is_file() and not path.is_symlink(), f"missing wheel: {path.name}")
        size += path.stat().st_size
        require(size <= 128 * MIB, "wheel size budget exceeded")
        require(file_hash(path) == item["sha256"], f"wheel hash mismatch: {path.name}")
        with zipfile.ZipFile(path) as archive:
            for member in archive.infolist():
                name = member.filename
                count += 1
                size += member.file_size
                require(count <= 3000 and size <= 128 * MIB, "expanded wheel budget exceeded")
                require(not name.startswith("/") and ".." not in name.split("/") and "\\" not in name
                        and not name.endswith((".pth", ".so", ".pyd", ".pyc"))
                        and name not in {"sitecustomize.py", "usercustomize.py"}, "unsupported wheel entry")
    return size


def plan(source, wheels):
    identity, _, lock = describe(source)
    size = inspect_wheels(lock, wheels)
    return {**identity, "lock": lock, "required_bytes": 64 * MIB + 3 * size}


def tool(args, workspace, environment):
    # Use only local wheel paths. Avoid user pip settings and index resolution.
    variables = {"PATH": os.defpath, "HOME": str(workspace), "TMPDIR": str(workspace),
                 "PIP_CONFIG_FILE": os.devnull}
    result = subprocess.run([sys.executable, "-I", "-B", *args], cwd=workspace, env=variables,
                            capture_output=True, text=True, timeout=90)
    require(result.returncode == 0, f"{environment}: {result.stderr[-500:] or result.stdout[-500:]}")


def environment_python(venv):
    return venv / ("Scripts/python.exe" if os.name == "nt" else "bin/python")


def environment_check(directory):
    python = environment_python(directory / "venv")
    require(directory.is_dir() and not directory.is_symlink() and not (directory / "venv").is_symlink()
            and python.is_file() and os.access(python, os.X_OK), "missing prepared interpreter")
    require((directory / "ready").is_file() and (directory / "ready").read_text() ==
            digest(inventory(directory / "venv")), "environment integrity check failed")
    return python


def installed_packages(venv):
    pattern = "Lib/site-packages" if os.name == "nt" else "lib/python*/site-packages"
    paths = list(venv.glob(pattern))
    require(len(paths) == 1 and paths[0].is_dir(), "expected one site-packages directory")
    return sorted((re.sub(r"[-_.]+", "-", package.name.lower()), package.version)
                  for package in importlib.metadata.distributions(path=paths))


def build_environment(directory, wheels, lock):
    if directory.exists():
        return environment_check(directory)
    directory.mkdir(parents=True, mode=0o700)
    try:
        with tempfile.TemporaryDirectory(dir=directory) as scratch:
            workspace = Path(scratch)
            venv = directory / "venv"
            tool(["-m", "venv", "--copies", "--without-pip", str(venv)], workspace, "venv creation failed")
            if lock["wheels"]:
                for item in lock["wheels"]:
                    shutil.copyfile(wheels / item["file"], workspace / item["file"])
                inspect_wheels(lock, workspace)
                pip = ["-m", "pip", "--python", str(environment_python(venv)), "--isolated",
                       "--disable-pip-version-check", "--no-cache-dir", "--no-input"]
                tool([*pip, "install", "--no-index", "--no-deps", "--no-compile", "--only-binary=:all:",
                      *[str(workspace / item["file"]) for item in lock["wheels"]]], workspace, "offline installation failed")
                tool([*pip, "check"], workspace, "dependency check failed")
        expected = sorted((item["name"], item["version"]) for item in lock["wheels"])
        require(installed_packages(venv) == expected, "installed packages differ from lock")
        (directory / "ready").write_text(digest(inventory(venv)))
        return environment_check(directory)
    except BaseException:
        shutil.rmtree(directory)
        raise


def verify(release):
    require(not release.is_symlink(), "expected a concrete release directory")
    release = release.resolve()
    base = release.parent.parent
    source = release / "projects" / base.name
    require(release.parent.name == "releases" and not source.is_symlink() and not source.parent.is_symlink(),
            "invalid release path")
    identity, files, _ = describe(source)
    manifest = tomllib.loads((source / "project.toml").read_text("utf-8"))
    runtime = digest({
        "project": source.name,
        "manifest": {key: value for key, value in manifest.items() if key not in {"python", "report", "application_job", "application_jobs", "calculation_limits"}},
        "files": {key: value for key, value in files.items()
                  if key != "project.toml" and not key.startswith("scripts/")},
    })
    require(identity["revision"] == release.name, "release revision mismatch")
    interpreter = environment_check(base / "environments" / identity["environment"])
    return {**identity, "runtime": runtime, "release": str(release), "project": str(source), "interpreter": str(interpreter)}


def prepare(source, wheels, store, reviewed, capacity=None):
    source, wheels, store = source.resolve(), wheels.resolve(), store.resolve()
    require(not store.is_relative_to(source), "keep the environment store outside project source")
    report = plan(source, wheels)
    require(report["revision"] == reviewed, "review the current revision before preparation")
    parent = next(path for path in [store, *store.parents] if path.exists())
    free = shutil.disk_usage(parent).free
    require(report["required_bytes"] <= min(free, capacity if capacity is not None else free),
            "insufficient disk capacity")
    base = store / source.name
    release = base / "releases" / reviewed
    if release.exists():
        return verify(release)
    base.mkdir(mode=0o700, parents=True, exist_ok=True)
    (base / "releases").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=base) as scratch:
        candidate = Path(scratch) / "release"
        project = candidate / "projects" / source.name
        for name in inventory(source, project=True):
            destination = project / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source / name, destination)
        identity, _, lock = describe(project)
        require(identity["revision"] == reviewed, "source changed after review")
        build_environment(base / "environments" / identity["environment"], wheels, lock)
        candidate.rename(release)
    return verify(release)


def smoke(release):
    """Explicitly execute trusted module initialization through the real bridge."""
    verified = verify(release)
    source = Path(verified["project"])
    runner = Path(__file__).resolve().parents[1] / "crates/scripting/python/_runner.py"
    loaded = []
    for script in json.loads((source / "scripts/scripts.json").read_bytes()):
        if not script.get("enabled", True):
            continue
        identifier = script["id"]
        result = subprocess.run([verified["interpreter"], "-I", "-B", "-u", runner,
                                 *(["--require-job", "--job-limits", *worker_limits(verified)] if scheduled_job(script) else []),
                                 "--script-id", identifier, source / script["path"]],
                                input='{"kind":"shutdown"}\n', text=True, capture_output=True,
                                timeout=5, env={"PATH": os.defpath})
        require(result.returncode == 0, f"{identifier}: {result.stdout[-1000:] or result.stderr[-1000:]}")
        require(json.loads(result.stdout) == {"kind": "ready", "script_id": identifier},
                f"{identifier}: expected a worker ready frame")
        loaded.append(identifier)
    require(loaded, "no enabled scripts")
    return {**verified, "loaded": loaded}


def schedules(base, job, limit):
    require(sys.platform == "linux" and 1 <= limit <= 100, "expected Linux and a limit of 1 to 100")
    directory = base / "schedule-history"
    path = directory / "runs.sqlite3"
    require(directory.is_dir() and not directory.is_symlink() and directory.stat().st_uid == os.getuid()
            and directory.stat().st_mode & 0o077 == 0 and path.is_file() and not path.is_symlink()
            and path.stat().st_nlink == 1 and path.stat().st_uid == os.getuid(), "expected private schedule history")
    with contextlib.closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)) as database:
        database.row_factory = sqlite3.Row
        database.execute("PRAGMA trusted_schema=OFF")
        database.execute("BEGIN")
        require(database.execute("PRAGMA application_id").fetchone()[0] == 1331112001
                and database.execute("SELECT project FROM project_identity").fetchone()[0] == base.resolve().name,
                "unexpected schedule database")
        current = database.execute("SELECT * FROM schedules WHERE (? IS NULL OR script=?) ORDER BY script", (job, job))
        definitions = [dict(row) for row in current]
        history = database.execute("SELECT * FROM runs WHERE (? IS NULL OR script=?) ORDER BY id DESC LIMIT ?",
                                   (job, job, limit))
        return {"schedules": definitions, "runs": [dict(row) for row in history]}


def live(base, action, active, generation, reviewed, job=None):
    require(sys.platform == "linux", "live changes require Linux")
    request = {"action": action}
    require(job is None or action == "cancel-job", "--job requires cancel-job")
    if action == "cancel-job":
        require(active and generation is not None and job and reviewed is None,
                "cancel-job requires --active, --generation and --job")
        request.update(active=active, generation=generation, job=job)
    elif action == "status":
        require(active is generation is reviewed is None, "status takes no revision arguments")
    else:
        require(active and generation is not None and reviewed,
                "review status and specify --active, --generation and --reviewed")
        request.update(active=active, generation=generation, reviewed=reviewed)
    with socket.socket(socket.AF_UNIX) as channel:
        channel.settimeout(55)
        channel.connect(str(base.resolve() / "live.sock"))
        channel.sendall(json.dumps(request).encode() + b"\n")
        with channel.makefile("rb") as reader:
            response = json.loads(reader.readline(8192))
    require("error" not in response, response.get("error"))
    return response


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    commands.add_parser("target")
    for action in ["plan", "prepare"]:
        command = commands.add_parser(action)
        command.add_argument("source", type=Path)
        command.add_argument("--wheels", type=Path, required=True)
    command.add_argument("--store", type=Path, required=True)
    command.add_argument("--reviewed", required=True)
    command.add_argument("--capacity-bytes", type=int)
    for action in ["verify", "smoke"]:
        commands.add_parser(action).add_argument("release", type=Path)
    command = commands.add_parser("application")
    command.add_argument("--job", default="default")
    command.add_argument("--parameters", default="{}")
    command.add_argument("release", type=Path)
    command.add_argument("--samples", required=True, type=Path)
    command = commands.add_parser("job")
    command.add_argument("release", type=Path)
    command.add_argument("identifier")
    command.add_argument("--samples", required=True, type=Path)
    command = commands.add_parser("report")
    command.add_argument("release", type=Path)
    command.add_argument("--samples", required=True, type=Path)
    command.add_argument("--out", required=True, type=Path)
    command = commands.add_parser("schedules")
    command.add_argument("base", type=Path)
    command.add_argument("--job")
    command.add_argument("--limit", type=int, default=25)
    command = commands.add_parser("live")
    command.add_argument("base", type=Path)
    command.add_argument("operation", choices=["status", "publish", "rollback", "cancel-job"])
    command.add_argument("--generation", type=int)
    command.add_argument("--active")
    command.add_argument("--job")
    command.add_argument("--reviewed")
    args = parser.parse_args()
    if args.action == "schedules":
        return schedules(args.base, args.job, args.limit)
    if args.action == "live":
        return live(args.base, args.operation, args.active, args.generation, args.reviewed, args.job)
    if args.action == "application":
        values = json.loads(args.parameters)
        require(isinstance(values, dict), "expected job parameters object")
        return application_test(args.release, args.samples, args.job, values)
    if args.action == "job":
        return test_job(args.release, args.identifier, args.samples)
    if args.action == "report":
        return report(args.release, args.samples, args.out)
    if args.action == "target":
        return target()
    if args.action == "smoke":
        return smoke(args.release)
    if args.action == "verify":
        return verify(args.release)
    if args.action == "plan":
        return plan(args.source.resolve(), args.wheels)
    return prepare(args.source, args.wheels, args.store, args.reviewed, args.capacity_bytes)


if __name__ == "__main__":
    try:
        print(json.dumps({"ok": True, **main()}))
    except (OSError, ValueError, sqlite3.Error, SyntaxError, zipfile.BadZipFile, subprocess.TimeoutExpired) as error:
        print(json.dumps({"ok": False, "error": str(error)}))
        sys.exit(2)
