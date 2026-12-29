"""Package the offline Vite demos and their separate gateway runtimes."""

import base64
import hashlib
import re
import subprocess
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / "apps/runtime-web/build/automated-cell-1"
PUBLIC = ROOT / "apps/website/public"
PLAY = PUBLIC / "play"
ENTRY = ROOT / "apps/website/.demo/index.html"
STATION = ROOT / "examples/projects/cell1"
BENCH_SHA256 = "86e54a935813c673e7a9fb8f8317198774c5dcc85b19384c48064bb89f20f2a5"
MODULE_PACKAGE = b'{"private":true,"type":"module"}\n'

# Keep TwinCAT's generated boot projects, routes and user-specific files out of the ZIP.
PACKML_PROJECT_FILES = (
    "README.md", "project.toml", "views/overview.json", "alarms/alarms.json",
    "AGENTS.md", "packml_ads.ts", "serve.ts", "TwinCAT/LICENSE", "TwinCAT/CartonCell.sln",
    "TwinCAT/CartonCell.tsproj",
) + tuple("TwinCAT/CartonPLC/" + name for name in (
    "CartonPLC.plcproj", "E_ConsoleCommand.TcDUT", "FB_CartonCell.TcPOU",
    "FB_CellDevices.TcPOU", "FB_ContinuousLine.TcPOU", "FB_LineClamp.TcPOU",
    "FB_LineEvents.TcPOU", "FB_SealInspection.TcPOU", "FB_SimAxis.TcPOU",
    "FB_StrokeStation.TcPOU", "FB_VirtualCylinder.TcPOU", "GVL_HMI.TcGVL",
    "I_LineClamp.TcIO", "MAIN.TcPOU", "PlcTask.TcTTO",
))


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
    elif project == "luma-batch":
        guide = (source / "README.md").read_text(encoding="utf-8")
        names = ("luma-overview", "luma-process", "luma-phone")
    elif project == "rio-claro":
        guide = (source / "README.md").read_text(encoding="utf-8")
        names = ("rio-overview", "rio-process", "rio-phone", "rio-pressure", "rio-history")
    elif project == "arroyo-link":
        guide = (source / "README.md").read_text(encoding="utf-8")
        names = ("arroyo-overview", "arroyo-receipt", "arroyo-phone")
    elif project == "mesa-compute":
        guide = (source / "README.md").read_text(encoding="utf-8")
        names = ("mesa-overview", "mesa-cooling", "mesa-events", "mesa-phone")
    elif project == "cooling-plant":
        guide = (source / "README.md").read_text(encoding="utf-8")
        names = ("cooling-plant-overview", "cooling-plant-trends", "cooling-plant-bench")
    elif project == "packml-ads":
        guide = (source / "README.md").read_text(encoding="utf-8")
        names = ("packml-overview", "packml-sequence", "packml-bench")
    elif project == "cnc-opcua":
        guide = (source / "README.md").read_text(encoding="utf-8")
        names = ("cnc-orbit", "cnc-mdi", "cnc-codesys")
    else:
        raise ValueError("Unknown demo project")
    guide = guide.replace("https://openwebhmi.com/screenshots/", "screenshots/")
    files = {"DEPLOY.md": guide.encode()}
    for name in names:
        path = f"screenshots/{name}.png"
        files[path] = (PUBLIC / path).read_bytes()
    return files


def runtime_bundle(runtime, name):
    entry = name + ".html"
    connected_build = runtime / "build" / (name + "-connected")
    files = offline_files(runtime / "build" / name, entry)
    # These single-entry builds have no lazy chunks. Never package unrelated files
    # left in assets/ by another build or a local debugging session.
    page = (connected_build / entry).read_bytes()
    connected = {"index.html": page}
    for extension in ("js", "css"):
        pattern = rf'(?:href|src)="\./(assets/{re.escape(name)}-[\w-]+\.{extension})"'
        paths = re.findall(pattern, page.decode())
        if len(paths) != 1:
            raise ValueError(f"Expected one connected {name} {extension} asset")
        connected[paths[0]] = (connected_build / paths[0]).read_bytes()
    for path, data in files.items():
        if path.startswith("legal/"):
            if (connected_build / path).read_bytes() != data:
                raise ValueError(f"Inconsistent runtime notices for {name}")
            connected[path] = data
    for path, data in files.items():
        target = ENTRY.parent / entry if path == "index.html" else PUBLIC / name / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    files.update({"runtime/" + key: data for key, data in connected.items()})
    files["package.json"] = MODULE_PACKAGE
    return files


def write_kit(project, files):
    files.update(deployment_guide(project))
    if "SOURCE.md" in files:
        for project_name, _ in TRAINING_PROJECTS.values():
            for name, data in deployment_guide(project_name).items():
                if name.startswith("screenshots/"):
                    files["source/apps/website/public/" + name] = data
    if project == "packml-ads":
        files["README.md"] = files["DEPLOY.md"]
    downloads = PUBLIC / "downloads"
    downloads.mkdir(exist_ok=True)
    with ZipFile(downloads / (project + ".zip"), "w", compression=ZIP_DEFLATED) as archive:
        for name, data in with_checksums(files).items():
            archive.writestr(name, data)


def packml_files():
    source = ROOT / "examples/projects/packml-ads"
    return {name: (source / name).read_bytes() for name in PACKML_PROJECT_FILES}


# The connected Runtime imports multiple projects. Package the exact local inputs,
# including the unpublished changes, without sweeping up local controllers or PKI.
TRAINING_PROJECTS = {
    "mesa": ("mesa-compute", ("Mesa_Compute_Points.json", "MesaCompute.L5X", "Sim.toml", "bench-s01.json")),
    "arroyo": ("arroyo-link", ("Arroyo_Link_Points.json", "arroyo_replay.py", "ArroyoReplay.st", "ArroyoLink.L5X",
                               "declarations.csv", "Sim.toml", "bench-s01.json")),
    "rio": ("rio-claro", ("Rio_Claro_Points.json", "Rio_Claro_Register_Map.csv",
                          "rio_claro_sim.py", "loopback.py", "traces.json")),
    "luma": ("luma-batch", ("Luma_Batch.json", "Luma_Nodes.csv", "Luma_Example_EBR.json",
                            "luma_sim.py", "loopback.py", "mes_client.py", "requirements.txt",
                            "traces.json", "serve.ts", "test_bridge.ts")),
}


def project_sources(slug):
    return ("project.toml", "views/overview.json", "alarms/alarms.json", "gateway.ts",
            "points.csv", "bindings.json", "generate.py" if slug in ("rio", "luma") else "generate.ts",
            "STATUS.md", *TRAINING_PROJECTS[slug][1])


def component_sources(runtime, module):
    return [path for path in sorted((runtime / "src" / module).iterdir())
            if path.suffix in (".ts", ".tsx", ".css") and not path.is_symlink()]


def training_overlay(runtime):
    paths = [runtime / "src/App.tsx", runtime / "src/__tests__/theme-load.test.tsx",
             runtime / "package.json", ROOT / "apps/website/package.json",
             ROOT / "examples/sim-rockwell/src/tag_config.rs"]
    for slug, (project, _) in TRAINING_PROJECTS.items():
        paths.extend([runtime / (slug + ".html"), runtime / ("vite." + slug + ".config.ts")])
        paths.extend(ROOT / "examples/projects" / project / name
                     for name in (*project_sources(slug), "README.md"))
    for module in (*TRAINING_PROJECTS, "kits", "cnc"):
        paths.extend(component_sources(runtime, module))
    paths.extend(ROOT / "scripts" / name for name in (
        "package_cell.py", "kit_gateway.ts", "check_mesa.ts", "check_arroyo.ts",
        "check_station_preview.ts", "check_kit_viewer.ts", "test_mesa.py", "test_rio.py"))
    files = {"source/" + path.relative_to(ROOT).as_posix(): path.read_bytes() for path in paths}
    try:
        base = subprocess.check_output(["git", "rev-parse", "--verify", "HEAD"],
                                       cwd=ROOT, text=True, stderr=subprocess.DEVNULL).strip()
    except (FileNotFoundError, subprocess.CalledProcessError):
        base = "unversioned local checkout"
    files["SOURCE.md"] = (
        "# Runtime and simulation source\n\n"
        f"Base revision `{base}`. Use the matching local OpenWebHMI checkout. "
        "Overlay the contents of source/ on a clean copy, preserving relative paths. "
        "This includes local changes and all four training projects used by the shared Runtime build. "
        "Install the pinned workspace dependencies with pnpm install --frozen-lockfile. "
        "From the checkout root run pnpm --dir apps/website run demo to build and package. "
        "The packaging step also requires the website screenshots under apps/website/public/screenshots/. "
        "See DEPLOY.md for the simulator and verification commands.\n"
    ).encode()
    return files


def training_files(runtime, slug):
    project, _ = TRAINING_PROJECTS[slug]
    source = ROOT / "examples/projects" / project
    files = offline_files(runtime / "build" / slug, slug + ".html")
    for name, data in files.items():
        target = ENTRY.parent / (slug + ".html") if name == "index.html" else PUBLIC / slug / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    for name in project_sources(slug):
        files[name] = (source / name).read_bytes()
    files["package.json"] = MODULE_PACKAGE
    host = source if slug == "luma" else source.parent / "cooling-plant"
    files["serve.ts"] = (host / "serve.ts").read_bytes()
    files["kit_gateway.ts"] = (ROOT / "scripts/kit_gateway.ts").read_bytes()
    files["gateway.ts"] = files["gateway.ts"].replace(b"../../../scripts/", b"./")
    for name, data in connected_files(runtime / "dist", "index.html").items():
        files["runtime/" + name] = data
    for name in ("LICENSE", "LICENSE-POLICY.md", "MPL-2.0.txt", "THIRD_PARTY_NOTICES.md"):
        files["runtime/legal/" + name] = (runtime / "dist/legal" / name).read_bytes()
    files.update(training_overlay(runtime))
    return files


def mesa_files(runtime):
    return training_files(runtime, "mesa")


def arroyo_files(runtime):
    return training_files(runtime, "arroyo")


def rio_files(runtime):
    return training_files(runtime, "rio")


def luma_files(runtime):
    return training_files(runtime, "luma")


def deployments():
    runtime = ROOT / "apps/runtime-web"
    project = ROOT / "examples/projects/cooling-plant"
    files = runtime_bundle(runtime, "cooling")
    for name in ("project.toml", "views/overview.json", "alarms/alarms.json", "prepare.py", "serve.ts"):
        files[name] = (project / name).read_bytes()
    files["NorthLoop.ACD"] = (project / "NorthLoop.ACD").read_bytes()
    if hashlib.sha256(files["NorthLoop.ACD"]).hexdigest() != "68c78e53ef952ac39fc37e821fb0bbf01346c618ce208370997613ff2bc86802":
        raise ValueError("Review the North Loop controller build before packaging.")
    files["NorthLoop.L5X"] = (project / "NorthLoop.L5X").read_bytes()
    files["cooling_plant.ts"] = (ROOT / "scripts/cooling_plant.ts").read_bytes()
    write_kit("cooling-plant", files)
    write_kit("mesa-compute", mesa_files(runtime))
    write_kit("arroyo-link", arroyo_files(runtime))
    write_kit("rio-claro", rio_files(runtime))
    write_kit("luma-batch", luma_files(runtime))

    write_kit("packml-ads", runtime_bundle(runtime, "packml") | packml_files())
    orbit = runtime_bundle(runtime, "cnc")
    source = ROOT / "examples/projects/cnc-opcua"
    for name in ("PLC_PRG.st", "project.toml", "views/overview.json", "build_project.py", "README.md"):
        orbit[name] = (source / name).read_bytes()
    for path in [runtime / "cnc.html", runtime / "vite.cnc.config.ts", *component_sources(runtime, "cnc"),
                 runtime / "src/kits/DemoHome.tsx", runtime / "src/kits/demo-home.css"]:
        orbit["source/" + path.relative_to(ROOT).as_posix()] = path.read_bytes()
    write_kit("cnc-opcua", orbit)

    station = connected_files(runtime / "dist", "index.html")
    additions = {"apps/runtime-web/dist/" + name: data for name, data in station.items()}
    for name in ("LICENSE", "LICENSE-POLICY.md", "MPL-2.0.txt", "THIRD_PARTY_NOTICES.md"):
        additions["apps/runtime-web/dist/legal/" + name] = (runtime / "dist/legal" / name).read_bytes()
    for name in ("apps/runtime-web/serveStation.ts", "apps/runtime-web/stationReports.ts",
                 "scripts/station_production.py"):
        additions[name] = (ROOT / name).read_bytes()
    additions["package.json"] = MODULE_PACKAGE
    additions.update(deployment_guide("cell1-station"))
    with ZipFile(PUBLIC / "OpenWebHMI-demo.zip", "a", compression=ZIP_DEFLATED) as archive:
        for name, data in additions.items():
            archive.writestr(name, data)
        manifest = with_checksums({name: archive.read(name) for name in archive.namelist()})
        archive.writestr("SHA256SUMS", manifest["SHA256SUMS"])


if __name__ == "__main__":
    package()
    deployments()
