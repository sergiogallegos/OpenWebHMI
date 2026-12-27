"""Build a review candidate from a pump specification and run offline acceptance checks."""
import argparse
import base64
import csv
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import sys

from package_cell import ROOT, offline_files, with_checksums


def daily_report(trace, revision, destination):
    """Aggregate observed one-minute intervals, refusing incomplete or mixed revisions."""
    samples = trace["samples"]
    if trace["revision"] != revision or [row["minute"] for row in samples] != list(range(1, 1441)):
        raise ValueError("Expected 1,440 ordered intervals from this revision")
    for row in samples:
        active = row["active"]
        if active is not None and (type(active) is not int or active not in range(3)):
            raise ValueError("Invalid duty pump")
        if type(row["alarm"]) is not bool:
            raise ValueError("Invalid alarm state")
        for key in ("litres", "pressure_kpa"):
            value = row[key]
            if type(value) not in (float, int) or not math.isfinite(value) or value < 0:
                raise ValueError(f"Invalid {key} at minute {row['minute']}")
    with destination.open("x", newline="", encoding="utf-8") as stream:
        writer = csv.writer(stream)
        writer.writerow(["simulation_revision", "day", "litres", "peak_kpa", "alarm_minutes",
                         "pump_1_minutes", "pump_2_minutes", "pump_3_minutes"])
        writer.writerow([revision, 1, sum(row["litres"] for row in samples),
                         max(row["pressure_kpa"] for row in samples),
                         sum(row["alarm"] for row in samples),
                         *(sum(row["active"] == index for row in samples) for index in range(3))])


def cli(*args):
    binary = ROOT / "target/debug" / ("owhmi.exe" if os.name == "nt" else "owhmi")
    result = subprocess.run([binary, *args], stdout=subprocess.PIPE, check=False)
    if result.returncode:
        sys.stdout.buffer.write(result.stdout)
        raise SystemExit(result.returncode)
    return json.loads(result.stdout)


def generate(source, folder):
    plan = cli("project", "plan", "--pump", source)
    folder.mkdir()
    project = folder / "project"
    if cli("project", "init", project, "--pump", source) != plan:
        raise ValueError("Source changed after planning")
    snapshot = cli("project", "preview", project)
    revision = plan["revision"]
    if snapshot["revision"] != revision or cli("project", "validate", project)["revision"] != revision:
        raise ValueError("Candidate changed after generation")
    return snapshot


def build(source, folder, target):
    if target:
        snapshot = cli("target", "preview", source)
        if "pump" not in snapshot:
            raise ValueError("The selected revision is not a pump simulation")
        folder.mkdir()
    else:
        snapshot = generate(source, folder)
    revision = snapshot["revision"]
    preview = json.dumps(snapshot).encode()
    (folder / "preview.json").write_bytes(preview)
    files = offline_files(ROOT / "apps/runtime-web/build/pump", "pump.html")
    meta = b'<meta name="pump-preview" content="' + base64.b64encode(preview) + b'">'
    files["index.html"] = files["index.html"].replace(b"</head>", meta + b"</head>")
    for name, content in files.items():
        path = folder / name
        path.parent.mkdir(exist_ok=True)
        path.write_bytes(content)
    environment = os.environ.copy()
    if shutil.which("chromium"):
        environment.setdefault("STATION_CHROME", "chromium")
    evidence = json.loads(subprocess.check_output(
        ["node", ROOT / "scripts/check_pump.ts", folder], env=environment))
    if evidence["revision"] != revision:
        raise ValueError("Rendered revision mismatch")
    daily_report(json.loads((folder / "day.json").read_bytes()), revision, folder / "daily.csv")
    if target:
        selected = cli("target", "verify", source, "--revision", revision)
        if selected["generation"] != snapshot["target"]["generation"] or selected["target_id"] != snapshot["target"]["target_id"]:
            raise ValueError("Target changed during verification")
        evidence["target"] = selected
    else:
        package = folder / "candidate.owhmi"
        if cli("package", "export", folder / "project", "--out", package)["revision"] != revision:
            raise ValueError("Package changed after verification")
    evidence.update(schema_version=1, simulation=True, outcome="passed",
                    screenshots=["overview.png", "alarm.png", "stale.png"], report="daily.csv")
    (folder / "evidence.json").write_text(json.dumps(evidence, indent=2) + "\n", encoding="utf-8")
    artifacts = {path.name: path.read_bytes() for path in sorted(folder.iterdir()) if path.is_file()}
    (folder / "SHA256SUMS").write_bytes(with_checksums(artifacts)["SHA256SUMS"])
    return evidence


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", action="store_true", help="Check an existing local simulation target")
    parser.add_argument("source", type=Path, help="Pump JSON or local target directory")
    parser.add_argument("output", type=Path, help="New directory for project and evidence")
    arguments = parser.parse_args()
    try:
        print(json.dumps(build(arguments.source, arguments.output, arguments.target)))
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        print(json.dumps({"outcome": "failed", "error": str(error)}))
        sys.exit(1)
