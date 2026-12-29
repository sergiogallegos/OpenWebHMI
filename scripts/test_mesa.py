"""Check generated MC01 artifacts and exercise contract failures without changing the checkout."""
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
import tomllib
import unittest
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parents[1]
PROJECT = ROOT / "examples/projects/mesa-compute"


class Mesa(unittest.TestCase):
    def test_controller_replays(self):
        for folder, name, clock, seconds in (
            ("mesa-compute", "MesaCompute", "SimSecond", 60),
            ("arroyo-link", "ArroyoLink", "ReplaySecond", 121),
        ):
            project = PROJECT.parent / folder
            controller = ElementTree.parse(project / (name + ".L5X")).find("Controller")
            self.assertEqual(controller.get("Name"), name)
            self.assertEqual([item.get("CatalogNumber") for item in controller.findall(".//Module")], ["5069-L330ERM"])
            task, = controller.findall(".//Task")
            self.assertEqual((task.get("Type"), task.get("Rate"), task.get("DisableUpdateOutputs")),
                             ("PERIODIC", "1000", "true"))
            expected = {row["name"]: row for row in tomllib.loads((project / "Sim.toml").read_text())["tag"]}
            actual = {tag.get("Name"): (tag.get("DataType"), tag.get("ExternalAccess"))
                      for tag in controller.findall(".//Tag")}
            self.assertEqual(actual.pop(clock), ("DINT", "None"))
            self.assertEqual(actual, {key: (row["type"], "Read Only") for key, row in expected.items()})
            routine, = controller.findall(".//Routine")
            lines = iter(item.text for item in routine.findall("STContent/Line"))
            for line in lines:
                if line == f"CASE {clock} OF":
                    break
            state = {}
            line = next(lines)
            for index in range(seconds):
                self.assertEqual(line, f"{index}:")
                line = next(lines)
                while " := " in line:
                    key, literal = line.removesuffix(";").split(" := ")
                    state[key] = float(literal)
                    line = next(lines)
                self.assertEqual(set(state), set(expected))
                for key, row in expected.items():
                    self.assertAlmostEqual(state[key], row["behavior"]["values"][index], delta=0.000001)
            self.assertEqual(line, "END_CASE;")
            self.assertEqual(list(lines), [])

    def test_replay(self):
        tags = tomllib.loads((PROJECT / "project.toml").read_text())["tags"]
        traces = tomllib.loads((PROJECT / "Sim.toml").read_text())["tag"]
        document = ElementTree.parse(PROJECT / "MesaCompute.L5X")
        self.assertEqual(len(document.findall(".//Module")), 1)
        self.assertEqual(document.find(".//Task").get("DisableUpdateOutputs"), "true")
        exported = {tag.get("Name"): tag.get("DataType") for tag in document.findall(".//Tag")
                    if tag.get("ExternalAccess") == "Read Only"}
        self.assertEqual(len(exported), 353)
        self.assertEqual(set(exported), {tag["address"] for tag in tags})
        self.assertEqual(exported, {tag["name"]: tag["type"] for tag in traces})
        frames = {tag["name"]: tag["behavior"]["values"] for tag in traces}
        self.assertEqual(frames["MC01_Site_PumpReserve"][25], 1)
        self.assertEqual(frames["MC01_Site_PumpReserve"][45], 0)
        self.assertTrue(frames["MC01_FWS_P03_RunRequest"][12])
        self.assertFalse(frames["MC01_FWS_P03_RunProof"][12])
        self.assertTrue(frames["MC01_FWS_P03_RunProof"][15])
        view = json.loads((PROJECT / "views/overview.json").read_text(encoding="utf8"))
        def bindings(node):
            for binding in node["bindings"]:
                yield binding["source"]["path"]
            for child in node["children"]:
                yield from bindings(child)
        self.assertEqual(set(bindings(view["root"])), {tag["path"] for tag in tags})

    def test_reject_invalid_inputs(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            project = root / PROJECT.relative_to(ROOT)
            project.mkdir(parents=True)
            model = Path("apps/runtime-web/src/mesa/model.ts")
            (root / model.parent).mkdir(parents=True)
            shutil.copy(ROOT / model, root / model)
            shutil.copy(PROJECT / "generate.ts", project)
            for key, field, value, expected in [
                ("Site.ItPower", "id", "MC01.Missing", "Unexpected MC01"),
                ("Site.ItPower", "unit", "V", "Unexpected MC01"),
                ("Site.PumpReserve", "initial", "UNKNOWN", "Unknown enum"),
                ("Site.ActiveAlarms", "initial", -1, "Invalid value"),
            ]:
                fixture = "Mesa_Compute_Points.json"
                data = json.loads((PROJECT / fixture).read_text(encoding="utf8"))
                next(point for point in data["points"] if point["id"] == "MC01." + key)[field] = value
                (project / fixture).write_text(json.dumps(data), encoding="utf8")
                result = subprocess.run(["node", project / "generate.ts"], capture_output=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(expected.encode(), result.stderr)


if __name__ == "__main__":
    unittest.main()
