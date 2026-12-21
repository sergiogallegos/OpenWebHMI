"""Offline checks for the agent's Rockwell mapping and staging workflow."""

import csv
import hashlib
import json
import subprocess
import sys
import tempfile
import tomllib
import unittest
from copy import deepcopy
from pathlib import Path

import logix_inventory as logix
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
