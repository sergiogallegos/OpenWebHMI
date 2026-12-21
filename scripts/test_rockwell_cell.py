"""Offline checks for the agent's Rockwell mapping and staging workflow."""

import csv
import json
import tempfile
import tomllib
import unittest
from pathlib import Path

import rockwell_cell as cell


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


if __name__ == "__main__":
    unittest.main()
