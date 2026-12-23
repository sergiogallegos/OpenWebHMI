"""Offline checks for the agent's Rockwell mapping and staging workflow."""

import csv
import hashlib
import json
import subprocess
import sys
import tempfile
import tomllib
import unittest
from zipfile import ZipFile
from unittest.mock import patch
import xml.etree.ElementTree as ET
from copy import deepcopy
from pathlib import Path

import logix_inventory as logix
import rockwell_cell as cell
import package_cell


class AssemblyStationTests(unittest.TestCase):
    def test_packml_build_includes_persistent_spt_events_and_pinned_types(self):
        project = package_cell.ROOT / "examples/projects/packml-ads/TwinCAT"
        events = ET.parse(project / "CartonCell.tsproj").findall("DataTypes/DataType")
        classes = {item.findtext("Name"): item for item in events
                   if item.find("Name").get("PersistentType") == "true"}
        self.assertTrue({"CartonLine", "Tracing", "PackMLBase_Alarms", "BaseAlarms",
                         "ComponentBase"}.issubset(classes))
        self.assertEqual(classes["Tracing"].findtext("EventId/Name"), "TraceEvent")
        plc = ET.parse(project / "CartonPLC/CartonPLC.plcproj")
        self.assertEqual(plc.findtext(".//{*}PlaceholderResolution[@Include='Tc3_PackML_V2']/{*}Resolution"),
                         "Tc3_PackML_V2, 3.4.2.0 (Beckhoff Automation GmbH)")

    def test_cell_station_manual_requests_are_simulated_and_gated(self):
        folder = cell.SOURCE.parent / "cell1/controller"
        source = ET.parse(folder / "Cell1_Station.L5X").find("Controller")
        self.assertEqual(len(source.findall("Modules/Module")), 1)
        task = source.find("Tasks/Task")
        self.assertEqual(task.get("DisableUpdateOutputs"), "true")
        self.assertEqual([program.get("Name") for program in task.findall(".//ScheduledProgram")],
                         ["CellMgr", "Station01", "CellHMI"])
        tags = {tag.get("Name"): tag for tag in source.findall("Tags/Tag")}
        base = tomllib.loads((folder.parent / "project.toml").read_text())
        expected = {tag["address"] for tag in base["tags"]}
        manual = {"Cmd_clampRequest", "Cmd_robotRequest", "Cmd_servoRequest", "Cmd_visionRequest"}
        sensors = {"Station01_clampClosed", "Station01_servoIndexed",
                   "Station01_robotAtPick", "Station01_visionPassed"}
        self.assertEqual({name for name, tag in tags.items() if tag.get("ExternalAccess") != "None"},
                         expected | manual | sensors)
        self.assertEqual({name for name, tag in tags.items() if tag.get("ExternalAccess") == "Read/Write"},
                         {name for name in expected if name.startswith("Cmd_")} | manual)
        lines = source.findall("Programs/Program[@Name='Station01']//Line")
        logic = "\n".join(line.text or "" for line in lines)
        self.assertIn("Cell_autoAllowed := Cell_stopped AND Cell_clear AND Cell_manual;", logic)
        gated = logic.split("IF Station01_manualPermit THEN", 1)[1].split("END_IF;", 1)[0]
        for request in manual:
            self.assertIn(request, gated)
            self.assertEqual(logic.count(request + " := 0;"), 1)
        self.assertIn("Station01_manualPermit := Cell_autoAllowed AND NOT Station01_blockDiagnostics;", logic)
        self.assertIn("Station01_visionTicks := 20;", logic)

    def test_station_simulator_matches_controller_and_manual_tools(self):
        station = cell.SOURCE.parent / "cell1-station"
        simulated = tomllib.loads((station / "Sim.toml").read_text())["tag"]
        self.assertEqual(len(simulated), 67)
        self.assertTrue(all(tag["behavior"]["kind"] == "static" for tag in simulated))
        values = {tag["name"]: tag["behavior"]["value"] for tag in simulated}
        self.assertEqual(values["Cell_step"], 4)
        self.assertEqual(values["Station01_clampClosed"], values["Cell_clamped"])
        self.assertTrue(values["Station01_servoIndexed"])
        self.assertFalse(values["Station01_robotAtPick"])
        self.assertEqual(values["Station01_visionPassed"], values["Cell_inspectionOK"])

        project = tomllib.loads((station / "project.toml").read_text())
        self.assertEqual(project["name"], "cell1-station")
        self.assertEqual(project["drivers"][0]["config"]["host"], "127.0.0.1")
        addresses = {row["path"]: row["address"] for row in project["tags"]}
        self.assertEqual(len(addresses), len(simulated))
        self.assertEqual(set(addresses.values()), set(values))
        controller = ET.parse(cell.SOURCE.parent / "cell1/controller/Cell1_Station.L5X")
        exposed = {tag.get("Name"): tag.get("DataType")
                   for tag in controller.findall("Controller/Tags/Tag")
                   if tag.get("ExternalAccess") != "None"}
        self.assertEqual({tag["name"]: tag["type"] for tag in simulated}, exposed)

        policy = json.loads((station / "commands.json").read_text())
        self.assertEqual(policy["project"], project["name"])
        requests = {addresses[cmd["request"]] for cmd in policy["commands"]}
        self.assertEqual(len(requests), 10)
        self.assertEqual(requests, {name for name in values if name.startswith("Cmd_")})
        for name in requests:
            self.assertIs(values[name], False)
        manual = {cmd["action"]: cmd for cmd in policy["commands"]
                  if cmd["action"].startswith("station01.")}
        for device, feedback in (("clamp", "clampClosed"), ("robot", "robotAtPick"),
                                 ("servo", "servoIndexed"), ("vision", "visionPassed")):
            command = manual["station01." + device]
            self.assertEqual(command["roles"], ["Operator"])
            self.assertEqual(addresses[command["request"]], "Cmd_" + device + "Request")
            self.assertEqual(addresses[command["feedback"]], "Station01_" + feedback)
            self.assertEqual(addresses[command["permissive"]], "Cell_autoAllowed")
            self.assertIs(values["Cell_autoAllowed"], False)

    def test_opcua_station_is_separate_and_read_only(self):
        station = cell.SOURCE.parent / "cell1-opcua"
        controller = ET.parse(station / "Cell1_OPCUA.L5X").find("Controller")
        self.assertEqual(controller.get("Name"), "Cell1_Assembly_UA")
        self.assertEqual(len(controller.findall("Modules/Module")), 1)
        self.assertEqual(controller.find("Tasks/Task").get("DisableUpdateOutputs"), "true")
        tags = controller.findall("Tags/Tag")
        self.assertTrue(all(t.get("OpcUaAccess", "None") in ("None", "Read Only")
                            and t.get("ExternalAccess") in ("None", "Read Only") for t in tags))
        exposed = {t.get("Name") for t in tags if t.get("OpcUaAccess") == "Read Only"}
        ethernet = tomllib.loads((cell.SOURCE.parent / "cell1/project.toml").read_text())
        expected = {t["path"]: t["address"] for t in ethernet["tags"] if not t["address"].startswith("Cmd_")}
        project = tomllib.loads((station / "project.toml").read_text())
        self.assertEqual(len(project["tags"]), 53)
        self.assertEqual({t["path"]: t["address"] for t in project["tags"]},
                         {path: "ns=6;s=" + name for path, name in expected.items()})
        config = project["drivers"][0]["config"]
        self.assertEqual(config["message_security_mode"], "SignAndEncrypt")
        self.assertFalse(config["trust_server_certs"])
        self.assertTrue(config["verify_server_certs"])
        self.assertEqual(len(exposed), 53)
        self.assertEqual(exposed, set(expected.values()))
        self.assertFalse(any(t.get("Name").startswith("Cmd_") for t in tags))
        self.assertFalse((station / "commands.json").exists())
        view = (station / "views/machine.json").read_text(encoding="utf-8")
        self.assertNotIn("MachineCommand", view)
        self.assertNotIn("ModeSelector", view)
        self.assertEqual(len(json.loads(view)["root"]["props"]["pages"]), 6)

    def test_opcua_preparation_is_offline_and_never_overwrites(self):
        script = cell.SOURCE.parent / "cell1-opcua/prepare.py"
        with tempfile.TemporaryDirectory() as temporary:
            work = Path(temporary) / "private"
            command = [sys.executable, str(script), str(work)]
            for option in (["--controller", "invalid"], ["--namespace", "65536"]):
                self.assertNotEqual(subprocess.run(command + option, capture_output=True).returncode, 0)
                self.assertFalse(work.exists())
            subprocess.run(command + ["--namespace", "7", "--controller", "192.0.2.1"], check=True)
            project = work / "projects/cell1-opcua"
            data = tomllib.loads((project / "project.toml").read_text())
            self.assertEqual(data["drivers"][0]["config"]["endpoint"], "opc.tcp://192.0.2.1:4840")
            self.assertEqual(len(data["tags"]), 53)
            self.assertTrue(all(t["address"].startswith("ns=7;s=") for t in data["tags"]))
            self.assertTrue((project / "views/machine.json").is_file())
            self.assertNotEqual(subprocess.run(command, capture_output=True).returncode, 0)

    def test_deployment_guide_includes_local_screens(self):
        for project, names in (
            ("cell1-station", ["station-compact", "automated-cell-1-overview"]),
            ("cooling-plant", ["cooling-plant-overview", "cooling-plant-trends", "cooling-plant-bench"]),
            ("packml-ads", ["packml-overview", "packml-sequence", "packml-bench"]),
            ("cnc-opcua", ["cnc-orbit", "cnc-mdi", "cnc-codesys"]),
        ):
            files = package_cell.deployment_guide(project)
            text = files["DEPLOY.md"].decode()
            for name in names:
                path = f"screenshots/{name}.png"
                self.assertIn(f"]({path})", text)
                self.assertTrue(files[path].startswith(b"\x89PNG"))
            self.assertIn("cell-feedback.yml", text)

    def test_orbit_symbols_are_read_only_and_match_the_view(self):
        source = package_cell.ROOT / "examples/projects/cnc-opcua"
        tags = tomllib.loads((source / "project.toml").read_text())["tags"]
        cards = json.loads((source / "views/overview.json").read_text())["root"]["children"]
        program = (source / "PLC_PRG.st").read_text()
        self.assertEqual(len(tags), 7)
        self.assertEqual(len(cards), 7)
        for tag, card in zip(tags, cards):
            name = tag["path"].split("/")[1]
            self.assertTrue(tag["address"].endswith(".PLC_PRG." + name))
            self.assertIn("{attribute 'symbol' := 'read'}\n    " + name + " :", program)
            self.assertEqual(card["bindings"][0]["source"]["path"], tag["path"])

    def test_connected_assets_exclude_unreviewed_files(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "assets").mkdir()
            for name in ("cooling.html", "assets/main.js", "assets/site.css",
                         "assets/secret.sqlite", "station-gateway.txt", "assets/debug.js.map"):
                (root / name).write_bytes(b"example")
            self.assertEqual(set(package_cell.connected_files(root, "cooling.html")),
                             {"index.html", "assets/main.js", "assets/site.css"})

    def test_packml_bundle_distributes_only_entry_assets_and_matching_notices(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            entry = root / ".demo/index.html"
            for name in ("packml", "packml-connected"):
                build = root / "build" / name
                (build / "assets").mkdir(parents=True)
                (build / "legal").mkdir()
                for notice in ("LICENSE", "LICENSE-POLICY.md", "MPL-2.0.txt", "THIRD_PARTY_NOTICES.md"):
                    (build / "legal" / notice).write_text(notice)
                (build / "packml.html").write_text(
                    '<head><link href="./assets/packml-test.css"></head>'
                    '<body><script src="./assets/packml-test.js"></script></body>')
                (build / "assets/packml-test.js").write_text("void 0")
                (build / "assets/packml-test.css").write_text("body{}")
            (build / "assets/debug.js").write_text("private")
            with patch.multiple(package_cell, ENTRY=entry, PUBLIC=root / "public"):
                bundle = package_cell.runtime_bundle(root, "packml")
                self.assertEqual(bundle["index.html"], (entry.parent / "packml.html").read_bytes())
                self.assertIn(b"connect-src 'none'", bundle["index.html"])
                self.assertEqual(set(name for name in bundle if name.startswith("runtime/assets/")),
                                 {"runtime/assets/packml-test.js", "runtime/assets/packml-test.css"})
                self.assertEqual(bundle["runtime/legal/LICENSE"], bundle["legal/LICENSE"])
                (build / "legal/LICENSE").write_text("changed")
                with self.assertRaisesRegex(ValueError, "notices"):
                    package_cell.runtime_bundle(root, "packml")

    def test_embedded_preview_rejects_gateway(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "assets").mkdir()
            (root / "assets/demo.js").write_text("new WebSocket(url)")
            (root / "assets/demo.css").write_text("body{}")
            with self.assertRaisesRegex(ValueError, "offline"):
                package_cell.offline_files(root, "cooling.html")

    def test_packml_kit_manifest_excludes_workstation_files(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "examples/projects/packml-ads"
            for name in (*package_cell.PACKML_PROJECT_FILES, "sign-in.txt", "TwinCAT/Boot/Port_851.app",
                         "TwinCAT/CartonPLC/Private.TcPOU", "TwinCAT/CartonCell.sln.user"):
                path = source / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(name)
            images = root / "public/screenshots"
            images.mkdir(parents=True)
            for image in ("packml-overview.png", "packml-sequence.png", "packml-bench.png"):
                (images / image).write_bytes(b"demo")
            with patch.multiple(package_cell, ROOT=root, PUBLIC=root / "public"):
                package_cell.write_kit("packml-ads", package_cell.packml_files())
            with ZipFile(root / "public/downloads/packml-ads.zip") as archive:
                files = set(archive.namelist())
                self.assertEqual(files, set(package_cell.PACKML_PROJECT_FILES) | {
                    "SHA256SUMS", "DEPLOY.md", "screenshots/packml-overview.png",
                    "screenshots/packml-sequence.png", "screenshots/packml-bench.png",
                })
                self.assertTrue({"TwinCAT/LICENSE", "TwinCAT/CartonPLC/MAIN.TcPOU",
                                 "TwinCAT/CartonCell.sln", "packml_ads.ts", "AGENTS.md"} <= files)
                manifest = archive.read("SHA256SUMS").decode().splitlines()
                self.assertEqual(set(manifest), {
                    f"{hashlib.sha256(archive.read(path)).hexdigest()}  {path}"
                    for path in files - {"SHA256SUMS"}
                })

    def test_offline_zip_includes_only_reviewed_station_files(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            build = root / "build"
            (build / "assets").mkdir(parents=True)
            (build / "assets/demo.js").write_text("void 0")
            (build / "assets/demo.css").write_text("body{}")
            (build / "automated-cell-1.html").write_text(
                '<head><link href="demo.css"></head><body><script src="demo.js"></script></body>')
            (build / "legal").mkdir()
            for name in ("LICENSE", "LICENSE-POLICY.md", "MPL-2.0.txt", "THIRD_PARTY_NOTICES.md"):
                (build / "legal" / name).write_text(name)
            with patch.multiple(package_cell, BUILD=build, PUBLIC=root, PLAY=root / "play", ENTRY=root / "index.html"):
                package_cell.package()
            with ZipFile(root / "OpenWebHMI-demo.zip") as archive:
                self.assertIn(b"connect-src 'none'", archive.read("index.html"))
                names = {"Cell1_Station.ACD", "Cell1_Station.L5X", "project.toml", "commands.json",
                         "Sim.toml", "views/machine.json", "README.md", "AGENTS.md",
                         "alarms/alarms.json", "station_production.py", "station-production.md"}
                self.assertEqual({n for n in archive.namelist() if n.startswith("cell1-station/")},
                                 {"cell1-station/" + name for name in names | {"SHA256SUMS"}})
                manifest = archive.read("cell1-station/SHA256SUMS").decode().splitlines()
                self.assertEqual(set(manifest), {
                    hashlib.sha256(archive.read("cell1-station/" + name)).hexdigest() + "  " + name
                    for name in names})
                self.assertEqual({n for n in archive.namelist() if n.startswith("rockwell/")}, {
                    "rockwell/" + name for name in ("Cell1.ACD", "Cell1.L5X",
                    "project.toml", "commands.json", "Sim.toml", "views/machine.json",
                    "README.md", "AGENTS.md", "start.ts", "assembly-preview.png", "SHA256SUMS")})
                self.assertEqual({n for n in archive.namelist() if n.startswith("opcua/")}, {
                    "opcua/" + name for name in ("Cell1_OPCUA.ACD", "Cell1_OPCUA.L5X", "project.toml",
                    "views/machine.json", "README.md", "AGENTS.md", "prepare.py", "SHA256SUMS")})
                for line in archive.read("opcua/SHA256SUMS").decode().splitlines():
                    digest, name = line.split("  ")
                    self.assertEqual(hashlib.sha256(archive.read("opcua/" + name)).hexdigest(), digest)
                self.assertIn(b"127.0.0.1", archive.read("opcua/project.toml"))
                self.assertIn(b"127.0.0.1", archive.read("rockwell/project.toml"))
                self.assertIn(b"start.ts", archive.read("README.txt"))
                self.assertFalse((root / "play/rockwell").exists())
                for line in archive.read("rockwell/SHA256SUMS").decode().splitlines():
                    digest, name = line.split("  ")
                    self.assertEqual(hashlib.sha256(archive.read("rockwell/" + name)).hexdigest(), digest)

    def test_controller_and_command_contract(self):
        folder = cell.SOURCE.parent / "cell1"
        controller = ET.parse(folder / "Cell1.L5X").find("Controller")
        self.assertEqual(controller.get("ProcessorType"), "5069-L330ERM")
        self.assertEqual(controller.get("MajorRev"), "37")
        self.assertEqual(len(controller.findall("Modules/Module")), 1)
        self.assertEqual(controller.find("Tasks/Task").get("DisableUpdateOutputs"), "true")
        self.assertEqual(hashlib.sha256((folder / "Cell1.ACD").read_bytes()).hexdigest(),
                         "86e54a935813c673e7a9fb8f8317198774c5dcc85b19384c48064bb89f20f2a5")
        tags = {tag.get("Name"): tag for tag in controller.findall("Tags/Tag")
                if tag.get("ExternalAccess") != "None"}
        project = tomllib.loads((folder / "project.toml").read_text())
        self.assertEqual(project["drivers"][0]["config"]["host"], "127.0.0.1")
        addresses = {row["path"]: row["address"] for row in project["tags"]}
        self.assertEqual(set(tags), set(addresses.values()))
        self.assertEqual(len(tags), len(addresses))
        self.assertEqual(len(tags), 59)
        fixture = tomllib.loads((folder / "Sim.toml").read_text())
        self.assertEqual({row["name"]: row["type"] for row in fixture["tag"]},
                         {name: tag.get("DataType") for name, tag in tags.items()})
        self.assertEqual(project["drivers"][0]["config"]["max_operations_per_packet"], 4)
        policy = json.loads((folder / "commands.json").read_text())
        self.assertEqual(policy["project"], project["name"])
        view = json.loads((folder / "views/machine.json").read_text())
        controls = {}
        paths = set()

        def visit(node):
            bindings = {b["prop"]: b["source"]["path"] for b in node["bindings"]}
            paths.update(bindings.values())
            paths.update(node["props"].get("tagPaths", []))
            if node["kind"] == "MachineCommand":
                controls[node["props"]["action"]] = bindings
            for child in node["children"]:
                visit(child)

        visit(view["root"])
        self.assertEqual(set(controls), {"machine." + key for key in
                         ("start", "stop", "auto", "manual", "single-cycle", "reset")})
        requests = set()
        for action in policy["commands"]:
            self.assertEqual(action["roles"], ["Operator"])
            self.assertEqual(controls[action["action"]], {
                "permitted": action["permissive"], "actual": action["feedback"]})
            for field in ("permissive", "feedback", "request"):
                self.assertEqual(tags[addresses[action[field]]].get("DataType"), "BOOL")
            requests.add(action["request"])
        self.assertEqual(len(requests), 6)
        self.assertEqual(len(policy["commands"]), len(controls))
        self.assertEqual(paths, set(addresses) - requests)
        for path, name in addresses.items():
            self.assertEqual(tags[name].get("ExternalAccess"),
                             "Read/Write" if path in requests else "Read Only")


class MappingTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.release = self.root / "r1"
        self.profile = cell.starter()

    def test_loopback_project_matches_contract(self):
        cell.stage(self.profile, self.release, None)
        folder = self.release / "projects/ac1"
        project = tomllib.loads((folder / "project.toml").read_text())
        self.assertEqual(project["drivers"][0]["config"]["max_operations_per_packet"], 4)
        simulated = tomllib.loads((self.release / "Sim.toml").read_text())
        self.assertEqual(len(project["tags"]), 18)
        self.assertEqual(len(simulated["tag"]), 18)
        for tag, sample in zip(project["tags"], simulated["tag"], strict=True):
            self.assertEqual(tag["driver"], "ac1")
            self.assertEqual(tag["address"], sample["name"])
            self.assertEqual(tag["path"].split("/")[0], tag["driver"])
        view = json.loads((folder / "views/machine.json").read_text())
        production = next(node for node in view["root"]["children"] if node["id"] == "production")
        metrics = production["children"][0]["children"]
        self.assertEqual([card["bindings"][0]["source"]["path"] for card in metrics],
                         ["ac1/total", "ac1/passed", "ac1/failed", "ac1/yield"])
        self.assertEqual([node["kind"] for node in production["children"]],
                         ["Container", "InspectionConveyor", "ResultIndicator"])
        self.assertNotIn("InspectionTable", json.dumps(view))
        self.assertNotIn("MachineCommand", json.dumps(view))
        self.assertNotIn("cell/", json.dumps(view))
        with self.assertRaises(FileExistsError):
            cell.stage(self.profile, self.release, None)

    def test_bad_mapping_never_stages(self):
        for change in ({"running": "Fault"}, {"total": "A.B"}, {"extra": "Unknown"}):
            profile = cell.starter()
            profile["addresses"].update(change)
            with self.assertRaises(ValueError):
                cell.stage(profile, self.release, None)
        del self.profile["addresses"]["state"]
        with self.assertRaises(ValueError):
            cell.stage(self.profile, self.release, None)
        self.assertFalse(self.release.exists())

    def test_private_target_requires_matching_scalar_inventory(self):
        self.profile["host"] = "192.0.2.10"
        self.profile["addresses"]["running"] = "LineActive"
        with self.assertRaises(ValueError):
            cell.stage(self.profile, self.release, None)
        inventory = self.root / "inventory.csv"
        for kind, access in (("DINT", "Read Only"), ("BOOL", "Read/Write"), ("BOOL", "Read Only")):
            with inventory.open("w", newline="") as stream:
                writer = csv.writer(stream)
                writer.writerow(["address", "type", "external_access"])
                for key, address in self.profile["addresses"].items():
                    writer.writerow([address, kind if key == "running" else cell.SIGNALS[key]["type"], access])
            if kind == "BOOL" and access == "Read Only":
                cell.stage(self.profile, self.release, inventory)
            else:
                with self.assertRaises(ValueError):
                    cell.stage(self.profile, self.release, inventory)
                self.assertFalse(self.release.exists())
        self.assertFalse((self.release / "Sim.toml").exists())
        self.assertIn('address = "LineActive"', (self.release / "projects/ac1/project.toml").read_text())

    def test_duplicate_json_keys_are_rejected(self):
        with self.assertRaises(ValueError):
            json.loads('{"running":"A","running":"B"}', object_pairs_hook=cell.unique)


class InventoryTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.output = self.root / "inventory.csv"
        self.fixture = Path(__file__).resolve().parents[1] / "examples/authoring"
        self.source = self.fixture / "logix/OfflineReview.L5X"
        self.snapshot = logix.read_json(self.fixture / "logix/inventory.json")
        self.profile = cell.starter()
        self.targets = logix.demo_targets(self.profile)

    def test_reviewed_inventory_passes_existing_checker(self):
        original = self.source.read_bytes()
        report = logix.compare(self.snapshot, self.targets)
        self.assertEqual(report["unresolved"], 0)
        self.assertEqual(len(report["rows"]), 18)
        self.assertEqual(report["source_sha256"], hashlib.sha256(original).hexdigest())
        with self.assertRaises(ValueError):
            logix.export(report, "unreviewed", self.output)
        self.assertFalse(self.output.exists())
        logix.export(report, report["review_id"], self.output)
        cell.validate(self.profile, self.output)
        with self.assertRaises(FileExistsError):
            logix.export(report, report["review_id"], self.output)
        self.assertEqual(original, self.source.read_bytes())

    def test_generated_mapping_is_separate_and_scoped(self):
        mapping = logix.read_json(self.fixture / "assembly.preview.json")["signals"]
        report = logix.compare(self.snapshot, logix.device_targets(mapping))
        self.assertEqual((len(report["rows"]), report["unresolved"]), (8, 0))
        mapping[0]["suggested_tag"] = "LocalReady"
        scoped = logix.compare(self.snapshot, logix.device_targets(mapping))
        self.assertIn("program_scope", scoped["rows"][0]["issues"])
        mapping[0]["suggested_tag"] = "Axis.Ready"
        with self.assertRaises(ValueError):
            logix.device_targets(mapping)
        mapping[0]["suggested_tag"] = mapping[1]["suggested_tag"].lower()
        with self.assertRaises(ValueError):
            logix.device_targets(mapping)

    def test_scope_collisions_duplicates_and_missing(self):
        program_tag = self.snapshot["programs"][0]["tags"][0]
        program_tag.update(name="infeedready", qualified_name="Program:Inspection.infeedready")
        row = logix.compare(self.snapshot, self.targets)["rows"][0]
        self.assertIn("ambiguous_scope", row["issues"])
        self.assertEqual(len(row["candidates"]), 2)
        self.snapshot["programs"] = []
        tags = self.snapshot["controller_tags"]
        first = tags.pop(0)
        self.assertIn("missing", logix.compare(self.snapshot, self.targets)["rows"][0]["issues"])
        tags.extend([first, dict(first)])
        self.assertIn("duplicate", logix.compare(self.snapshot, self.targets)["rows"][0]["issues"])

    def test_unsafe_or_incomplete_evidence_blocks_csv(self):
        for field, value, issue in [
            ("data_type", "DINT", "type_mismatch"), ("external_access", None, "access_unknown"),
            ("external_access", "Read/Write", "access_mismatch"), ("dimensions", "10", "array"),
            ("alias_for", "Axis.Ready", "alias"), ("tag_type", "Alias", "unsupported_tag"),
            ("qualified_name", "Axis.Ready", "unsupported_name"),
        ]:
            with self.subTest(field=field):
                snapshot = deepcopy(self.snapshot)
                snapshot["controller_tags"][0][field] = value
                report = logix.compare(snapshot, self.targets)
                self.assertIn(issue, report["rows"][0]["issues"])
                with self.assertRaises(ValueError):
                    logix.export(report, report["review_id"], self.output)
                self.assertFalse(self.output.exists())

    def test_snapshot_cannot_issue_inventory_and_missing_fields_fail_closed(self):
        snapshot = self.fixture / "logix/inventory.json"
        command = [sys.executable, logix.__file__, "--demo", "--snapshot", str(snapshot)]
        review = subprocess.run(command, check=True, capture_output=True)
        review_id = json.loads(review.stdout)["review_id"]
        denied = subprocess.run([*command, "--csv", str(self.output), "--reviewed", review_id],
                                capture_output=True)
        self.assertEqual(denied.returncode, 2)
        self.assertFalse(self.output.exists())
        for key in ("dimensions", "alias_for"):
            data = deepcopy(self.snapshot)
            del data["controller_tags"][0][key]
            with self.assertRaises(ValueError):
                logix.compare(data, self.targets)

    def test_unknown_access_reports_unresolved_without_crashing(self):
        del self.snapshot["controller_tags"][0]["external_access"]
        path = self.root / "unknown.json"
        path.write_text(json.dumps(self.snapshot), encoding="utf-8")
        result = subprocess.run([sys.executable, logix.__file__, "--demo", "--snapshot", str(path)],
                                capture_output=True)
        self.assertEqual(result.returncode, 1)
        self.assertEqual(json.loads(result.stdout)["rows"][0]["issues"], ["access_unknown"])

    def test_review_tracks_source_mapping_and_descriptions(self):
        original = logix.compare(self.snapshot, self.targets)["review_id"]
        for field in ("source_sha256", "description", "path"):
            data, targets = deepcopy(self.snapshot), deepcopy(self.targets)
            if field == "source_sha256":
                data[field] = "0" * 64
            elif field == "description":
                data["controller_tags"][0][field] = "Untrusted project text"
            else:
                targets[0][field] = "other/path"
            with self.assertRaises(ValueError):
                logix.export(logix.compare(data, targets), original, self.output)
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()
