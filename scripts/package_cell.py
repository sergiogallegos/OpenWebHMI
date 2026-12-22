"""Package the Vite simulation as a self-contained page and downloadable archive."""

import base64
import hashlib
import re
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / "apps/runtime-web/build/automated-cell-1"
PUBLIC = ROOT / "apps/website/public"
PLAY = PUBLIC / "play"
ENTRY = ROOT / "apps/website/.demo/index.html"
STATION = ROOT / "examples/projects/cell1"
BENCH_SHA256 = "86e54a935813c673e7a9fb8f8317198774c5dcc85b19384c48064bb89f20f2a5"


def station_files():
    # Studio adds backups and workstation metadata beside the project while editing.
    names = ("Cell1.ACD", "Cell1.L5X", "project.toml", "commands.json", "Sim.toml",
             "views/machine.json", "README.md", "AGENTS.md", "start.ts", "assembly-preview.png")
    files = {name: (STATION / name).read_bytes() for name in names}
    source = "https://github.com/sergiogallegos/OpenWebHMI/blob/main/"
    guide = files["README.md"].decode().replace("](../../../docs/", f"]({source}docs/")
    guide = guide.replace("](bench-", f"]({source}examples/projects/cell1/bench-")
    files["README.md"] = guide.encode()
    if hashlib.sha256(files["Cell1.ACD"]).hexdigest() != BENCH_SHA256:
        raise ValueError("Cell1.ACD differs from the bench-tested file. Review before packaging.")
    return with_checksums(files)


def station_tools_files():
    station = STATION.parent / "cell1-station"
    names = ("project.toml", "commands.json", "Sim.toml", "views/machine.json", "README.md",
             "AGENTS.md", "alarms/alarms.json")
    files = {name: (station / name).read_bytes() for name in names}
    files["station_production.py"] = (ROOT / "scripts/station_production.py").read_bytes()
    files["station-production.md"] = (ROOT / "docs/station-production.md").read_bytes()
    for name in ("Cell1_Station.ACD", "Cell1_Station.L5X"):
        files[name] = (STATION / "controller" / name).read_bytes()
    digest = "a090839ae133ac68619043323bcdcf7c21e57aacae39a780fab67db0c2f84fb5"
    if hashlib.sha256(files["Cell1_Station.ACD"]).hexdigest() != digest:
        raise ValueError("Review the changed Station 01 controller file before packaging.")
    return with_checksums(files)


def opcua_files():
    station = STATION.parent / "cell1-opcua"
    names = ("Cell1_OPCUA.ACD", "Cell1_OPCUA.L5X", "project.toml",
             "views/machine.json", "README.md", "AGENTS.md", "prepare.py")
    files = {name: (station / name).read_bytes() for name in names}
    digest = "1719f51c233ea8b6b5a6ed6c5d0e4155aa72e7b661884adabc82e76322ae30f5"
    if hashlib.sha256(files["Cell1_OPCUA.ACD"]).hexdigest() != digest:
        raise ValueError("Review the changed OPC UA controller file before packaging.")
    return with_checksums(files)


def with_checksums(files):
    files["SHA256SUMS"] = "".join(
        f"{hashlib.sha256(data).hexdigest()}  {name}\n" for name, data in files.items()
    ).encode()
    return files


def asset(build, extension):
    files = list((build / "assets").glob(f"*.{extension}"))
    if len(files) != 1:
        raise ValueError(f"Expected one self-contained {extension} asset, got {files}")
    return files[0].read_text(encoding="utf-8")


def offline_files(build, entry):
    script = asset(build, "js")
    style = asset(build, "css")
    if re.search(r"</script|\bimport\s*\(|new WebSocket\(", script, re.I) or "</style" in style.lower():
        raise ValueError("Review embedded assets before distributing the offline demo")
    digest = base64.b64encode(hashlib.sha256(script.encode()).digest()).decode()
    policy = (f"default-src 'none'; script-src 'sha256-{digest}'; style-src 'unsafe-inline'; "
              "img-src data:; connect-src 'none'; base-uri 'none'; form-action 'none'")
    page = (build / entry).read_text(encoding="utf-8")
    page, scripts = re.subn(r'<script [^>]*src="[^"]+\.js"[^>]*></script>', "",
                            page)
    page, styles = re.subn(r'<link [^>]*href="[^"]+\.css"[^>]*>', "", page)
    if (scripts, styles) != (1, 1):
        raise ValueError("Unexpected entry point in the cell build")
    page = page.replace("<head>", f'<head>\n<meta http-equiv="Content-Security-Policy" content="{policy}">')
    page = page.replace("</head>", f"<style>{style}</style></head>")
    page = page.replace("</body>", f'<script type="module">{script}</script></body>')
    files = {"index.html": page.encode()}
    for name in ("LICENSE", "LICENSE-POLICY.md", "MPL-2.0.txt", "THIRD_PARTY_NOTICES.md"):
        files[f"legal/{name}"] = (build / "legal" / name).read_bytes()
    return files


def connected_files(build, entry):
    files = {"index.html": (build / entry).read_bytes()}
    for extension in ("js", "css"):
        for path in (build / "assets").glob("*." + extension):
            files["assets/" + path.name] = path.read_bytes()
    return files


def package():
    files = offline_files(BUILD, "automated-cell-1.html")
    station = station_files()
    tools = station_tools_files()
    opcua = opcua_files()
    with ZipFile(PUBLIC / "OpenWebHMI-demo.zip", "w", compression=ZIP_DEFLATED) as archive:
        for name, data in files.items():
            target = ENTRY if name == "index.html" else PLAY / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
            archive.writestr(name, data)
        for name, data in station.items():
            archive.writestr(f"rockwell/{name}", data)
        for name, data in tools.items():
            archive.writestr(f"cell1-station/{name}", data)
        for name, data in opcua.items():
            archive.writestr(f"opcua/{name}", data)
        archive.writestr("README.txt", """OpenWebHMI | Start here

For deployment, tests and the agent prompt open cell1-station/AGENTS.md.
Report bugs or ideas with Give feedback. Omit private machine data.

1. Offline inspection simulation. Extract everything and open index.html in a modern browser.
Keep legal/ beside it. Try Stop > Manual > Manual tools. Move the robot, close the clamp,
index the servo and trigger an inspection. Try Single cycle. Then Auto > Start > Simulate jam >
Alarms > Acknowledge > Clear jam > Reset. Review history. Start separately.
Open Performance for session KPIs, CSV and Print / Save PDF. Try Log out to switch roles. This page never connects to equipment.

2. Cell 1 Assembly | EtherNet/IP | Hardware tested on 5069-L330ERM/A 37.11.
Read rockwell/README.md. The included start.ts launcher
needs a source checkout and local build. It defaults to a static loopback simulator.
Studio 5000 v37 and an authorized, isolated 5069-L330ERM bench are required for Cell1.ACD.
Never download to production. A download replaces the controller program.

One prompt for an agent working in this extracted folder:
Read rockwell/AGENTS.md. Prepare and verify the Cell 1 demo on loopback, start Viewer,
and give me the URL and local sign-in instructions. Do not connect to hardware, write tags
or download logic. Explain the separate bench handoff.

3. Cell 1 Assembly | OPC UA | Hardware tested on 5069-L330ERM/A 37.11.
Read opcua/README.md. Cell1_OPCUA.ACD replaces the program on an isolated bench.
The controller cycles automatically. The gateway monitors 53 signals read-only.
Server setup and certificate verification are separate. A local source build is required.

One prompt for OPC UA:
Read opcua/AGENTS.md. Stage the OPC UA demo offline in a fresh folder, verify the
53 mappings and give me the bench handoff. Do not connect, trust certificates,
change controller settings, download logic or write tags.

4. Cell 1 Station 01 | EtherNet/IP | Isolated CompactLogix bench, simulated devices.
Read cell1-station/README.md. Use the 67-tag fixture for connection checks.
Cell1_Station.ACD is a separate simulated machine program for an isolated lab.

Guide and source: https://openwebhmi.com/demo/ | https://github.com/sergiogallegos/OpenWebHMI
""")


def deployment_guide(project):
    source = ROOT / "examples/projects" / project
    if project == "cell1-station":
        guide = (source / "DEPLOY.md").read_text(encoding="utf-8")
        guide += """

## Reference screens

![Browser inspection simulation](screenshots/automated-cell-1-overview.png)

The offline inspection preview cycles in the browser. Use the station launcher above to open the separate seven-page assembly project.

![Station 01 gateway overview](screenshots/station-compact.png)

The loopback gateway holds step 04. The isolated controller runs the six-step sequence. See cell1-station/README.md for the control sequence and cell1-station/AGENTS.md for acceptance tests.

[Report a bug or suggest an improvement](https://github.com/sergiogallegos/OpenWebHMI/issues/new?template=cell-feedback.yml). Omit private project data and sign-in details.
"""
        names = ("automated-cell-1-overview", "station-compact")
    elif project == "cooling-plant":
        guide = (source / "README.md").read_text(encoding="utf-8")
        names = ("cooling-plant-overview", "cooling-plant-trends", "cooling-plant-bench")
    else:
        raise ValueError("Unknown demo project")
    guide = guide.replace("https://openwebhmi.com/screenshots/", "screenshots/")
    files = {"DEPLOY.md": guide.encode()}
    for name in names:
        path = f"screenshots/{name}.png"
        files[path] = (PUBLIC / path).read_bytes()
    return files


def deployments():
    runtime = ROOT / "apps/runtime-web"
    project = ROOT / "examples/projects/cooling-plant"
    files = offline_files(runtime / "build/cooling", "cooling.html")
    for name, data in files.items():
        target = ENTRY.parent / "cooling.html" if name == "index.html" else PUBLIC / "cooling" / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        if name.startswith("legal/"):
            files_to_copy = runtime / "build/cooling-connected" / name
            if files_to_copy.read_bytes() != data:
                raise ValueError("Inconsistent runtime notices")
    connected = connected_files(runtime / "build/cooling-connected", "cooling.html")
    files.update({"runtime/" + key: data for key, data in connected.items()})
    files.update({"runtime/" + key: data for key, data in files.items() if key.startswith("legal/")})
    for name in ("project.toml", "views/overview.json", "alarms/alarms.json", "prepare.py", "serve.ts"):
        files[name] = (project / name).read_bytes()
    files["NorthLoop.ACD"] = (project / "NorthLoop.ACD").read_bytes()
    if hashlib.sha256(files["NorthLoop.ACD"]).hexdigest() != "68c78e53ef952ac39fc37e821fb0bbf01346c618ce208370997613ff2bc86802":
        raise ValueError("Review the North Loop controller build before packaging.")
    files["NorthLoop.L5X"] = (project / "NorthLoop.L5X").read_bytes()
    files.update(deployment_guide("cooling-plant"))
    files["package.json"] = b'{"private":true,"type":"module"}\n'
    files["cooling_plant.ts"] = (ROOT / "scripts/cooling_plant.ts").read_bytes()
    downloads = PUBLIC / "downloads"
    downloads.mkdir(exist_ok=True)
    with ZipFile(downloads / "cooling-plant.zip", "w", compression=ZIP_DEFLATED) as archive:
        for name, data in with_checksums(files).items():
            archive.writestr(name, data)

    station = connected_files(runtime / "dist", "index.html")
    additions = {"apps/runtime-web/dist/" + name: data for name, data in station.items()}
    for name in ("LICENSE", "LICENSE-POLICY.md", "MPL-2.0.txt", "THIRD_PARTY_NOTICES.md"):
        additions["apps/runtime-web/dist/legal/" + name] = (runtime / "dist/legal" / name).read_bytes()
    for name in ("apps/runtime-web/serveStation.ts", "apps/runtime-web/stationReports.ts",
                 "scripts/station_production.py"):
        additions[name] = (ROOT / name).read_bytes()
    additions["package.json"] = files["package.json"]
    additions.update(deployment_guide("cell1-station"))
    with ZipFile(PUBLIC / "OpenWebHMI-demo.zip", "a", compression=ZIP_DEFLATED) as archive:
        for name, data in additions.items():
            archive.writestr(name, data)
        manifest = with_checksums({name: archive.read(name) for name in archive.namelist()})
        archive.writestr("SHA256SUMS", manifest["SHA256SUMS"])


if __name__ == "__main__":
    package()
    deployments()
