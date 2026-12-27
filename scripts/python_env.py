"""Prepare and check offline CPython releases for trusted file-based projects."""
import argparse
import hashlib
import json
import importlib.metadata
import os
import platform
import re
import shutil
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


def describe(source):
    require(re.fullmatch("[A-Za-z0-9_-]{1,128}", source.name), "invalid project id")
    lock = lock_for(source)
    files = inventory(source, project=True)
    registrations = source / "scripts/scripts.json"
    require("scripts/scripts.json" in files, "expected scripts/scripts.json")
    scripts = json.loads(registrations.read_bytes())
    require(isinstance(scripts, list) and scripts, "expected script registrations")
    require(all(not name.startswith("scripts/") or not name.endswith(".json") or name == "scripts/scripts.json"
                for name in files), "use only scripts/scripts.json for registrations")
    ids = set()
    for script in scripts:
        path = script.get("path") if isinstance(script, dict) else None
        require(isinstance(path, str) and path.startswith("scripts/") and path.endswith(".py") and path in files,
                "registered script missing from snapshot")
        identifier = script.get("id")
        require(isinstance(identifier, str) and identifier and identifier not in ids, "missing or duplicate script id")
        ids.add(identifier)
    environment = digest({"lock": lock, "executable": file_hash(Path(sys.executable)), "abi": sys.implementation.cache_tag})
    revision = digest({"project": source.name, "files": files, "environment": environment})
    return {"project_id": source.name, "revision": revision, "environment": environment}, files, lock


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


def environment_check(directory):
    python = directory / "venv/bin/python"
    require(directory.is_dir() and not directory.is_symlink() and not (directory / "venv").is_symlink()
            and python.is_file() and os.access(python, os.X_OK), "missing prepared interpreter")
    require((directory / "ready").is_file() and (directory / "ready").read_text() ==
            digest(inventory(directory / "venv")), "environment integrity check failed")
    return python


def installed_packages(venv):
    paths = list((venv / "lib").glob("python*/site-packages"))
    require(len(paths) == 1, "expected one Linux site-packages directory")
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
                pip = ["-m", "pip", "--python", str(venv / "bin/python"), "--isolated",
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
    identity, _, _ = describe(source)
    require(identity["revision"] == release.name, "release revision mismatch")
    interpreter = environment_check(base / "environments" / identity["environment"])
    return {**identity, "release": str(release), "project": str(source), "interpreter": str(interpreter)}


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
                                 "--script-id", identifier, source / script["path"]],
                                input='{"kind":"shutdown"}\n', text=True, capture_output=True,
                                timeout=5, env={"PATH": os.defpath})
        require(result.returncode == 0, f"{identifier}: {result.stdout[-1000:] or result.stderr[-1000:]}")
        require(json.loads(result.stdout) == {"kind": "ready", "script_id": identifier},
                f"{identifier}: expected a worker ready frame")
        loaded.append(identifier)
    require(loaded, "no enabled scripts")
    return {**verified, "loaded": loaded}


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
    args = parser.parse_args()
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
    except (OSError, ValueError, SyntaxError, zipfile.BadZipFile, subprocess.TimeoutExpired) as error:
        print(json.dumps({"ok": False, "error": str(error)}))
        sys.exit(2)
