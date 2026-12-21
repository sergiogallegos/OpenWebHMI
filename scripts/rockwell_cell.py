"""Prepare the Automated Cell 1 monitoring project offline. No network or PLC writes."""

import argparse
import csv
import ipaddress
import json
import re
import sys
from copy import deepcopy
from pathlib import Path

SOURCE = Path(__file__).resolve().parents[1] / "examples/projects/automated-cell-1"
with (SOURCE / "rockwell-tags.csv").open(encoding="utf-8", newline="") as stream:
    SIGNALS = {row["signal"]: row for row in csv.DictReader(stream)}


def unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"Duplicate key {key}")
        result[key] = value
    return result


def starter():
    return {
        "schema": 1,
        "id": "ac1",
        "title": "Automated Cell 1",
        "host": "127.0.0.1",
        "slot": 0,
        "addresses": {key: row["address"] for key, row in SIGNALS.items()},
    }


def validate(profile, inventory=None):
    if not isinstance(profile, dict) or profile.keys() != starter().keys() or profile["schema"] != 1:
        raise ValueError("Expected version 1 profile with the exact keys produced by init")
    if not re.fullmatch("[a-z][a-z0-9-]{0,39}", profile["id"]):
        raise ValueError("Use a lowercase project ID starting with a letter")
    if not isinstance(profile["title"], str) or not 1 <= len(profile["title"].strip()) <= 64:
        raise ValueError("Expected a machine title of 1–64 characters")
    if not isinstance(profile["host"], str):
        raise ValueError("Expected a controller IPv4 address")
    address = ipaddress.IPv4Address(profile["host"])
    if address.is_multicast or address.is_unspecified or address.is_reserved:
        raise ValueError("Expected a unicast controller IPv4 address")
    if type(profile["slot"]) is not int or not 0 <= profile["slot"] <= 255:
        raise ValueError("Slot must be an integer from 0 through 255")
    mapping = profile["addresses"]
    if not isinstance(mapping, dict) or mapping.keys() != SIGNALS.keys():
        raise ValueError("Missing or unexpected signals. Compare addresses against rockwell-tags.csv")
    seen = set()
    for key, name in mapping.items():
        if (not re.fullmatch("[A-Za-z][A-Za-z0-9_]{0,39}", name)
                or "__" in name or name.endswith("_") or name.lower() in seen):
            raise ValueError(f"{key} requires a distinct controller-scoped scalar tag name")
        seen.add(name.lower())
    if inventory:
        with inventory.open(encoding="utf-8-sig", newline="") as stream:
            rows = csv.DictReader(stream)
            if rows.fieldnames != ["address", "type", "external_access"]:
                raise ValueError("Expected CSV columns address,type,external_access")
            actual = unique((row["address"].lower(), row) for row in rows)
        for key, name in mapping.items():
            row = actual.get(name.lower())
            if not row or row["type"] != SIGNALS[key]["type"] or row["external_access"] != "Read Only":
                raise ValueError(f"{key} requires {name} {SIGNALS[key]['type']} with Read Only access")
    return address.is_loopback


def build_view(profile):
    view = json.loads((SOURCE / "views/machine.json").read_text(encoding="utf-8"))
    root = view["root"]
    view["title"] = root["props"]["title"] = profile["title"]
    root["props"]["pages"] = ["Overview", "Quality", "Diagnostics", "I/O"]
    root["bindings"] = [b for b in root["bindings"] if b["prop"] != "operator"]
    nodes = {node["id"]: node for node in root["children"]}
    nodes.update({child["id"]: child for child in nodes["quality"]["children"]})
    overview = nodes["production"]["children"][0]
    nodes.update({child["id"]: child for child in overview["children"]})
    result = nodes["result"]
    overview["children"] = [nodes["total"], nodes["passed"]]
    for key in ("failed", "yield"):
        card = deepcopy(nodes[key])
        card["id"] = "overview-" + key
        overview["children"].append(card)
    nodes["production"]["children"] = [
        overview,
        {"id": "line", "kind": "InspectionConveyor", "props": {}, "children": [],
         "bindings": [{"prop": key, "source": {"kind": "tag", "path": "cell/" + key}}
                      for key in ("running", "outfeedClear", "vision")]},
        result,
    ]
    for device in nodes["equipment"]["children"]:
        device["props"]["detailPage"] = "I/O"
    root["children"] = [
        {"id": "read-only", "kind": "Label", "bindings": [], "children": [],
         "props": {"text": "Monitoring only · " + profile["id"]}},
        *(nodes[key] for key in ("operator", "production", "quality", "equipment", "monitor")),
    ]
    used = set()

    def scoped(path):
        prefix, key = path.split("/", 1)
        if prefix != "cell" or key not in SIGNALS:
            raise ValueError(f"Unmapped signal {path}")
        used.add(key)
        return profile["id"] + "/" + key

    def visit(node):
        for binding in node["bindings"]:
            source = binding["source"]
            source["path"] = scoped(source["path"])
        if "tagPaths" in node["props"]:
            node["props"]["tagPaths"] = [scoped(path) for path in node["props"]["tagPaths"]]
        for child in node["children"]:
            visit(child)

    visit(root)
    if used != SIGNALS.keys():
        raise ValueError(f"Unused signals {SIGNALS.keys() - used}")
    return view


def stage(profile, output, inventory):
    local = validate(profile, inventory)
    if not local and not inventory:
        raise ValueError("Provide --inventory from the approved controller export before non-loopback staging")
    view = build_view(profile)
    project_id = profile["id"]
    project = ['schema_version = 1', f'name = "{project_id}"', '', '[[drivers]]',
               f'id = "{project_id}"', 'type = "rockwell"', '', '[drivers.config]',
               f'host = "{profile["host"]}"', f'slot = {profile["slot"]}', 'poll_rate_ms = 500',
               # The six Logix STRING replies can overflow one mixed read on a 5069-L330ERM.
               'max_operations_per_packet = 4']
    simulator = []
    for key, row in SIGNALS.items():
        name = profile["addresses"][key]
        project.extend(['', '[[tags]]', f'path = "{project_id}/{key}"',
                        f'driver = "{project_id}"', f'address = "{name}"'])
        simulator.extend(['[[tag]]', f'name = "{name}"', f'type = "{row["type"]}"',
                          'behavior = { kind = "static", value = ' + row["example"] + ' }', ''])
    output.mkdir(parents=True, exist_ok=False)
    folder = output / "projects" / project_id
    (folder / "views").mkdir(parents=True)
    (folder / "project.toml").write_text("\n".join(project) + "\n", encoding="utf-8")
    (folder / "views/machine.json").write_text(json.dumps(view, indent=2) + "\n", encoding="utf-8")
    if local:
        (output / "Sim.toml").write_text("\n".join(simulator), encoding="utf-8")
    with (output / "tag-review.csv").open("w", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(["address", "type", "external_access", "path", "meaning"])
        for key, row in SIGNALS.items():
            writer.writerow([profile["addresses"][key], row["type"], "Read Only",
                             f"{project_id}/{key}", row["meaning"]])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="command", required=True)
    for command in ("init", "check", "stage"):
        action = actions.add_parser(command)
        action.add_argument("profile", type=Path)
        if command != "init":
            action.add_argument("--inventory", type=Path)
        if command == "stage":
            action.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    if args.command == "init":
        with args.profile.open("x", encoding="utf-8") as stream:
            stream.write(json.dumps(starter(), indent=2) + "\n")
        print(f"Created {args.profile} with loopback defaults")
        return
    profile = json.loads(args.profile.read_text(encoding="utf-8"), object_pairs_hook=unique)
    if args.command == "stage":
        stage(profile, args.out, args.inventory)
        print(f"Staged {args.out}. No deployment or controller access.")
    else:
        validate(profile, args.inventory)
        build_view(profile)
        print(json.dumps({"project": profile["id"], "signals": len(SIGNALS),
                          "inventory_checked": bool(args.inventory), "connected": False}))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, TypeError, KeyError, AttributeError, csv.Error) as error:
        sys.exit(f"Profile error: {error}")
