"""Offline Linux maintenance for one managed project SQLite connection."""
import argparse
import contextlib
import hashlib
import json
import os
import shutil
import sqlite3
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

if sys.platform == "linux":
    import fcntl


def require(condition, message):
    if not condition:
        raise ValueError(message)


def checksum(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


@contextlib.contextmanager
def exclusive(directory):
    descriptor = os.open(directory, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        metadata = os.fstat(descriptor)
        require(metadata.st_uid == os.geteuid() and not metadata.st_mode & 0o077,
                "expected a private directory owned by this user")
        try:
            fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise ValueError("store busy, stop the gateway before maintenance") from None
        yield
    finally:
        os.close(descriptor)


def reject_sidecars(path):
    for suffix in ("-journal", "-wal", "-shm"):
        require(not os.path.lexists(str(path) + suffix), "SQLite sidecar present, recover and close cleanly first")


def inspect(path, identity, expected=None):
    reject_sidecars(path)
    metadata = path.lstat()
    require(stat.S_ISREG(metadata.st_mode) and metadata.st_nlink == 1 and metadata.st_size <= 64 * 1024**2,
            "expected a single regular SQLite file up to 64 MiB")
    fingerprint = checksum(path)
    require(expected is None or fingerprint == expected, "backup checksum mismatch")
    with contextlib.closing(sqlite3.connect(path.as_uri() + "?immutable=1&mode=ro", uri=True)) as database:
        database.execute("PRAGMA trusted_schema=OFF")
        require(database.execute("PRAGMA integrity_check").fetchone() == ("ok",), "SQLite integrity check failed")
        # Only accept the adapter's schema, including the uniqueness constraint.
        objects = database.execute("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY name").fetchall()
        require(objects == [
            ("CREATE TABLE project_identity (definition TEXT NOT NULL) STRICT",),
            ("CREATE TABLE records (stream TEXT NOT NULL, record_key TEXT NOT NULL, "
             "payload TEXT NOT NULL, UNIQUE(stream,record_key)) STRICT",),
        ], "unexpected SQLite schema")
        stored = database.execute("SELECT definition FROM project_identity LIMIT 2").fetchall()
        require(stored == [(identity,)], "project, connection or table identity mismatch")
        counts = dict.fromkeys(json.loads(identity)[2], 0)
        for table, count in database.execute("SELECT stream,count(*) FROM records GROUP BY stream"):
            require(table in counts, "undeclared table")
            counts[table] = count
    return {"sha256": fingerprint, "rows": counts, "bytes": metadata.st_size}


def copy_file(source, destination, expected):
    with source.open("rb") as reader, destination.open("wb") as writer:
        shutil.copyfileobj(reader, writer)
        writer.flush()
        os.fsync(writer.fileno())
    require(checksum(destination) == expected, "copy checksum mismatch")


def save(source, destination, expected):
    require(not os.path.lexists(destination), "backup already exists")
    with tempfile.TemporaryDirectory(dir=destination.parent) as temporary:
        staged = Path(temporary) / "backup"
        copy_file(source, staged, expected)
        # Publishing by link refuses to replace even a concurrently created backup.
        os.link(staged, destination)
    sync_directory(destination.parent)


def sync_directory(directory):
    descriptor = os.open(directory, os.O_DIRECTORY)
    try:
        os.fsync(descriptor)
    finally:
        os.close(descriptor)


def recovery_copy(current, expected):
    root = current.parent.parent / "database-recovery"
    root.mkdir(mode=0o700, exist_ok=True)
    with exclusive(root):
        recovery = Path(tempfile.mkdtemp(dir=root)) / current.name
        save(current, recovery, expected)
        sync_directory(root)
        sync_directory(root.parent)
    return str(recovery)


def prune(staged, table, keep):
    with contextlib.closing(sqlite3.connect(staged)) as database:
        database.execute("PRAGMA trusted_schema=OFF")
        database.execute(
            "DELETE FROM records WHERE stream=? AND rowid IN "
            "(SELECT rowid FROM records WHERE stream=? ORDER BY rowid DESC LIMIT -1 OFFSET ?)",
            (table, table, keep))
        database.commit()


def maintain(args):
    require(sys.platform == "linux", "Linux required")
    verifier = Path(__file__).with_name("python_env.py")
    result = subprocess.run([sys.executable, "-I", verifier, "verify", args.release],
                            capture_output=True, timeout=60)
    require(result.returncode == 0, "release verification failed")
    release = json.loads(result.stdout)
    definition = release.get("database", {}).get("connections", {}).get(args.connection)
    require(definition, "unknown database connection")
    base = Path(release["release"]).parent.parent
    directory = base / "databases"
    current = directory / (args.connection + ".sqlite3")
    identity = json.dumps([base.name, args.connection, definition["tables"]], sort_keys=True, separators=(",", ":"))
    with contextlib.ExitStack() as locks:
        locks.enter_context(exclusive(base))
        directory_exists = os.path.lexists(directory)
        if directory_exists:
            locks.enter_context(exclusive(directory))
        else:
            require(args.action == "restore", "missing database directory")
        reject_sidecars(current)
        before = inspect(current, identity) if os.path.lexists(current) else None

        plan = {"action": args.action, "project": base.name, "connection": args.connection,
                "release": release["revision"], "before": before}
        if args.action == "backup":
            if before is None:
                raise ValueError("missing database")
            require(not args.output.resolve().is_relative_to(base), "save backups outside the project store")
            save(current, args.output, before["sha256"])
            return {**plan, **before, "output": str(args.output)}
        if args.action == "restore":
            source = args.backup.absolute()
            expected = args.sha256
            restored = inspect(source, identity, args.sha256)
            plan.update(after=restored["rows"], sha256=restored["sha256"])
        else:
            if before is None:
                raise ValueError("missing database")
            require(args.keep > 0 and args.keep <= 2**63 - 1, "keep must be a positive signed integer")
            require(args.table in before["rows"], "unknown table")
            source = current
            expected = before["sha256"]
            after = before["rows"].copy()
            removed = max(0, after[args.table] - args.keep)
            after[args.table] -= removed
            plan.update(after=after, table=args.table, keep=args.keep, remove=removed)
        review = hashlib.sha256(json.dumps([str(base), plan], sort_keys=True).encode()).hexdigest()
        if args.reviewed is None:
            return {**plan, "review": review, "applied": False}
        require(args.reviewed == review, "stale review, preview again")
        if args.action == "prune" and not plan["remove"]:
            return {**plan, "applied": False}
        if not directory_exists:
            directory.mkdir(mode=0o700)
            locks.enter_context(exclusive(directory))
            sync_directory(base)
        with tempfile.TemporaryDirectory(dir=directory) as temporary:
            staged = Path(temporary) / "staged.sqlite3"
            copy_file(source, staged, expected)
            if args.action == "prune":
                prune(staged, args.table, args.keep)
            checked = inspect(staged, identity)
            require(checked["rows"] == plan["after"], "unexpected staged row counts")
            reject_sidecars(current)
            require(bool(before) == os.path.lexists(current), "database changed during maintenance")
            recovery = recovery_copy(current, before["sha256"]) if before else None
            os.replace(staged, current)
            sync_directory(directory)
        return {**plan, "applied": True, "result": checked, "recovery": recovery}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("release", type=Path)
    parser.add_argument("connection")
    commands = parser.add_subparsers(dest="action", required=True)
    commands.add_parser("backup").add_argument("output", type=Path)
    restore = commands.add_parser("restore")
    restore.add_argument("backup", type=Path)
    restore.add_argument("--sha256", required=True)
    prune_command = commands.add_parser("prune")
    prune_command.add_argument("table")
    prune_command.add_argument("--keep", type=int, required=True)
    for command in (restore, prune_command):
        command.add_argument("--reviewed")
    os.umask(0o077)
    return maintain(parser.parse_args())


if __name__ == "__main__":
    try:
        print(json.dumps({"ok": True, **main()}))
    except (ValueError, OSError, sqlite3.Error, subprocess.TimeoutExpired) as error:
        message = "invalid SQLite database" if isinstance(error, sqlite3.Error) else str(error)
        print(json.dumps({"ok": False, "error": message}))
        sys.exit(2)
