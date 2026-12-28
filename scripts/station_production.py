"""Read the authenticated Cell 1 Station sample locally and report observed parts."""
import argparse
from contextlib import closing, contextmanager
import csv
from datetime import datetime, timezone
import getpass
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import tomllib

HERE = Path(__file__).resolve().parent
SAMPLE = HERE if (HERE / "project.toml").exists() else HERE.parent / "examples/projects/cell1-station"
BIN_DIR = Path(os.getenv("CARGO_TARGET_DIR", HERE.parent / "target")) / "debug"
FIELDS = ("total", "passed", "failed", "part", "result")


class Recorder:
    def __init__(self, connection, run):
        self.connection = connection
        self.run = run
        self.pending = {}
        self.previous = None
        connection.execute("""CREATE TABLE IF NOT EXISTS cycles(
            run TEXT, cycle INTEGER, passed INTEGER, failed INTEGER, part TEXT,
            result TEXT, observed_utc TEXT, PRIMARY KEY(run,cycle))""")

    def update(self, message):
        if message["kind"] != "tag.update":
            return False
        path = message["path"].removeprefix("cell/")
        if path not in FIELDS:
            return False
        if message["quality"] != "good":
            self.pending.clear()
            self.previous = None
            return False
        self.pending[path] = message["value"]["value"]
        if len(self.pending) != len(FIELDS):
            return False
        # The gateway streams independent tags. Require two matching complete reads.
        current = self.pending
        self.pending = {}
        previous, self.previous = self.previous, current
        if current != previous:
            return False
        cycle, passed, failed, part, result = (current[key] for key in FIELDS)
        if any(type(value) is not int or value < 0 for value in (cycle, passed, failed)):
            return False
        last = self.connection.execute(
            "SELECT cycle, passed, failed FROM cycles WHERE run=? ORDER BY cycle DESC LIMIT 1",
            (self.run,)).fetchone()
        if last and (cycle < last[0] or passed < last[1] or failed < last[2]):
            raise ValueError("Counters reset. Start a new --run.")
        if (not cycle or passed + failed != cycle or part != f"AC-{cycle % 1000000:06}"
                or result not in ("Pass", "Reject")):
            return False
        if last and cycle == last[0]:
            return True
        last_passed, last_failed = last[1:] if last else (0, 0)
        if ((result == "Pass" and passed <= last_passed)
                or (result == "Reject" and failed <= last_failed)):
            return False
        observed = datetime.now(timezone.utc).isoformat(timespec="milliseconds")
        with self.connection:
            self.connection.execute(
                "INSERT INTO cycles VALUES(?,?,?,?,?,?,?) ON CONFLICT(run,cycle) DO NOTHING",
                (self.run, cycle, passed, failed, part, result, observed))
        print(observed, self.run, part, result, flush=True)
        return True


def receive(socket):
    raw = socket.recv()
    if not raw:
        raise ConnectionError("Gateway closed")
    message = json.loads(raw)
    if message["kind"] == "error":
        raise ValueError("Gateway error: " + message["code"])
    return message


@contextmanager
def login(port, username, password):
    import websocket
    with closing(websocket.create_connection(
            f"ws://127.0.0.1:{int(port)}", suppress_origin=True, timeout=10,
            http_no_proxy=["127.0.0.1"], redirect_limit=0)) as socket:
        if socket.status != 101:
            raise ValueError("Expected a loopback WebSocket")
        socket.send(json.dumps(dict(kind="auth.login", username=username, password=password)))
        if not receive(socket).get("session_token"):
            raise ValueError("Station login failed")
        yield socket


def collect(db, run, port, user, password, once):
    import websocket
    with closing(sqlite3.connect(db)) as connection:
        while True:
            try:
                recorder = Recorder(connection, run)
                with login(port, user, password) as socket:
                    socket.send(json.dumps(dict(kind="view.open", project_id="cell1-station",
                                                view_id="machine")))
                    deadline = time.monotonic() + 20
                    while True:
                        message = receive(socket)
                        if message["kind"] == "view.definition":
                            socket.send(json.dumps(dict(kind="tag.subscribe",
                                                        paths=["cell/"+key for key in FIELDS])))
                        if recorder.update(message) and once:
                            return
                        if once and time.monotonic() > deadline:
                            raise TimeoutError("No stable completed part")
            except (ConnectionError, TimeoutError, websocket.WebSocketException):
                if once:
                    raise
                print("Gateway disconnected. Retrying in 2 seconds.", file=sys.stderr)
                threading.Event().wait(2)


def write_pdf(path, run, count, passes, missing, recent):
    """One-page summary using the PDF standard Helvetica fonts."""
    commands = ["0.06 0.14 0.22 rg 0 664 612 128 re f"]
    def label(x, y, size, text, bold=False, color="0.06 0.14 0.22"):
        safe = str(text).replace(chr(92), chr(92)*2).replace("(", r"\(").replace(")", r"\)")
        font = "Bold" if bold else "Body"
        commands.append(f"{color} rg BT /{font} {size} Tf {x} {y} Td ({safe}) Tj ET")

    label(40, 752, 11, "OPENWEBHMI    /    CELL 1    /    STATION 01", True, "0.5 0.85 0.92")
    label(40, 713, 26, "Production summary", True, "1 1 1")
    label(40, 687, 12, f"Run   {run}", False, "1 1 1")
    for x, title, value in zip((40, 175, 310, 445), ("Observed", "Passed", "Rejected", "Yield"),
                                (count, passes, count-passes, f"{passes/count:.1%}")):
        label(x, 625, 12, title)
        label(x, 592, 24, value, True)
    label(40, 550, 12, f"Missing between observations: {missing}", True)
    label(40, 526, 11, "Counts and yield cover recorded parts only. See cycles.csv for all observations.")
    label(40, 476, 16, "Latest observations", True)
    columns = (40, 225, 340, 420, 500)
    for x, title in zip(columns, ("Observed UTC", "Part ID", "Result", "PLC pass", "PLC reject")):
        label(x, 448, 10, title, True)
    for index, row in enumerate(recent):
        y = 420 - index * 28
        commands.append(f"0.84 0.89 0.92 rg 40 {y+18} 532 1 re f")
        for x, value in zip(columns, (row[6][:23].replace("T"," "), row[4], row[5], row[2], row[3])):
            label(x, y, 11, value, value == "Reject")
    label(40, 60, 10, "PLC counters are cumulative. Observation time is the recorder clock.")
    stream = ("\n".join(commands)+"\n").encode("ascii")
    objects = [b"<< /Type /Catalog /Pages 2 0 R >>",
               b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
               b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] "
               b"/Resources << /Font << /Body 4 0 R /Bold 5 0 R >> >> /Contents 6 0 R >>",
               b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
               b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>",
               f"<< /Length {len(stream)} >>\nstream\n".encode()+stream+b"endstream"]
    with path.open("wb") as output:
        output.write(b"%PDF-1.4\n")
        offsets = []
        for number, content in enumerate(objects, 1):
            offsets.append(output.tell())
            output.write(f"{number} 0 obj\n".encode()+content+b"\nendobj\n")
        start = output.tell()
        output.write(b"xref\n0 7\n0000000000 65535 f \n")
        for offset in offsets:
            output.write(f"{offset:010} 00000 n \n".encode())
        output.write(f"trailer\n<< /Root 1 0 R /Size 7 >>\nstartxref\n{start}\n%%EOF\n".encode())


def archive(db, run):
    """Return a consistent summary and the newest records for the local HMI."""
    with closing(sqlite3.connect(db.resolve().as_uri()+"?mode=ro", uri=True)) as connection:
        connection.row_factory = sqlite3.Row
        connection.execute("BEGIN")
        count, passes, span = connection.execute(
            "SELECT COUNT(*), SUM(result='Pass'), MAX(cycle)-MIN(cycle)+1 FROM cycles WHERE run=?",
            (run,)).fetchone()
        rows = connection.execute(
            "SELECT * FROM cycles WHERE run=? ORDER BY cycle DESC LIMIT 100", (run,))
        return dict(count=count, passes=passes or 0, missing=(span or 0)-count,
                    rows=[dict(row) for row in rows])


def alarm_history(db):
    """Read only this demo's transitions. Insertion order breaks timestamp ties."""
    with closing(sqlite3.connect(db.resolve().as_uri()+"?mode=ro", uri=True)) as connection:
        connection.row_factory = sqlite3.Row
        records = connection.execute(
            """SELECT alarm_id, ts_ms, from_state, to_state, who, note
               FROM alarm_journal
               WHERE alarm_id IN ('station01-jam', 'station01-low-air')
               ORDER BY ts_ms DESC, rowid DESC LIMIT 100""")
        return dict(rows=[dict(row) for row in records])


def report(db, out, run):
    out.mkdir(parents=True, exist_ok=True)
    for destination in (out/"cycles.csv", out/"production.pdf"):
        if destination.exists() and destination.samefile(db):
            raise ValueError("Report would overwrite the database")
    with closing(sqlite3.connect(db.resolve().as_uri()+"?mode=ro", uri=True)) as connection:
        connection.execute("BEGIN")
        count, passes, span = connection.execute(
            "SELECT COUNT(*), SUM(result='Pass'), MAX(cycle)-MIN(cycle)+1 FROM cycles WHERE run=?",
            (run,)).fetchone()
        if not count:
            raise ValueError("No observations for this run")
        query = "SELECT * FROM cycles WHERE run=? ORDER BY cycle"
        records = connection.execute(query, (run,))
        with (out/"cycles.csv").open("w", newline="", encoding="utf-8") as output:
            writer = csv.writer(output)
            writer.writerow([column[0] for column in records.description])
            writer.writerows(records)
        write_pdf(out/"production.pdf", run, count, passes, span-count,
                  connection.execute(query+" DESC LIMIT 12", (run,)))
    print(f"{count} observed, {passes} passed, {count-passes} rejected, {span-count} missed. {out}", file=sys.stderr)


@contextmanager
def listening(binary, arguments, folder, marker):
    env = dict(os.environ, RUST_LOG="info", OPENWEBHMI_JWT_SECRET=secrets.token_hex(32))
    env.pop("OPENWEBHMI_STATION_PASSWORD", None)
    if binary.stem == "openwebhmi-gateway":
        env["OPENWEBHMI_AUDIT_HMAC_KEY"] = secrets.token_hex(32)
    with subprocess.Popen([binary, *arguments], cwd=folder, env=env,
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                          creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)) as child:
        watchdog = threading.Timer(90, child.kill)
        watchdog.start()
        try:
            for line in child.stdout:
                address = re.search(r"127\.0\.0\.1:(\d+)", line)
                if marker in line and address:
                    yield int(address[1])
                    return
            raise RuntimeError(f"{binary.name} failed to start")
        finally:
            watchdog.cancel()
            child.terminate()


def demo(out, binaries):
    db = out/"station.sqlite"
    if any((out/name).exists() for name in ("station.sqlite", "cycles.csv", "production.pdf")):
        raise ValueError("Use a fresh output folder for demo")
    out.mkdir(parents=True, exist_ok=True)
    extension = ".exe" if os.name == "nt" else ""
    simulator = (binaries/("sim-rockwell"+extension)).resolve()
    gateway = (binaries/("openwebhmi-gateway"+extension)).resolve()
    source = (SAMPLE/"project.toml").read_text(encoding="utf-8")
    fixture = (SAMPLE/"Sim.toml").read_text(encoding="utf-8")
    for total, accepted, result in ((9, 9, "Pass"), (10, 9, "Reject"), (11, 10, "Pass")):
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            project = work/"projects/cell1-station"
            (project/"views").mkdir(parents=True)
            shutil.copyfile(SAMPLE/"views/machine.json", project/"views/machine.json")
            values = dict(HMI_Inspected=total, HMI_Accepted=accepted, HMI_Rejected=total-accepted,
                          HMI_YieldPct=100.0*accepted/total, HMI_PartID=f"AC-{total:06}",
                          HMI_Result=result)
            snapshot = fixture
            for tag, value in values.items():
                pattern = rf'(name = "{tag}"\ntype = "\w+"\nbehavior = .*?value = ).*? }}'
                snapshot, changes = re.subn(pattern, rf'\g<1>{json.dumps(value)} }}', snapshot)
                if changes != 1:
                    raise ValueError(f"Unexpected fixture entry for {tag}")
            (work/"Sim.toml").write_text(snapshot, encoding="utf-8")
            with listening(simulator, ["--bind", "127.0.0.1", "--port", "0", "--config", "Sim.toml"],
                           work, "sim-rockwell listening") as port:
                host = f"127.0.0.1:{port}"
                config = source.replace('host = "127.0.0.1"', f'host = "{host}"')
                driver, = tomllib.loads(config)["drivers"]
                if driver["type"] != "rockwell" or driver["config"]["host"] != host:
                    raise ValueError("Expected loopback Rockwell project")
                (project/"project.toml").write_text(config, encoding="utf-8")
                admin, password = secrets.token_hex(24), secrets.token_hex(24)
                with listening(gateway, ["--bind", "127.0.0.1:0", "--admin-password", admin,
                                         "--data-dir", ".", "--project", str(project/"project.toml")],
                               work, "gateway listening") as ws_port:
                    with login(ws_port, "admin", admin) as socket:
                        socket.send(json.dumps(dict(kind="user.upsert", username="recorder",
                                                    password=password, roles=["Viewer"])))
                        if receive(socket)["kind"] != "user.list":
                            raise ValueError("Could not provision temporary Viewer")
                    collect(db, "demo", ws_port, "recorder", password, once=True)
                    if total == 10:
                        collect(db, "demo", ws_port, "recorder", password, once=True)
    report(db, out, "demo")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    bench = commands.add_parser("demo")
    bench.add_argument("--bin-dir", type=Path, default=BIN_DIR)
    record = commands.add_parser("collect")
    record.add_argument("--port", type=int, required=True)
    record.add_argument("--user", required=True)
    record.add_argument("--once", action="store_true")
    web = commands.add_parser("web")
    web.add_argument("--format", choices=("json", "csv", "pdf", "alarms"), required=True)
    export = commands.add_parser("report")
    for command in (bench, export):
        command.add_argument("--out", type=Path, required=True)
    for command in (record, export, web):
        command.add_argument("--run", required=True)
        command.add_argument("--db", type=Path, required=True)
    args = parser.parse_args()
    if args.command == "demo":
        demo(args.out, args.bin_dir)
    elif not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.-]{0,47}", args.run):
        parser.error("Use a short run ID starting with a letter or digit")
    elif args.command == "web":
        if args.format == "alarms":
            print(json.dumps(alarm_history(args.db)))
        elif args.format == "json":
            print(json.dumps(archive(args.db, args.run)))
        else:
            with tempfile.TemporaryDirectory() as folder:
                report(args.db, Path(folder), args.run)
                name = "cycles.csv" if args.format == "csv" else "production.pdf"
                with (Path(folder)/name).open("rb") as source:
                    shutil.copyfileobj(source, sys.stdout.buffer)
    elif args.command == "report":
        report(args.db, args.out, args.run)
    else:
        password = os.environ.get("OPENWEBHMI_STATION_PASSWORD") or getpass.getpass("Password: ")
        collect(args.db, args.run, args.port, args.user, password, args.once)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        pass
    except (ValueError, RuntimeError, OSError, sqlite3.Error, ImportError) as error:
        sys.exit(str(error))
