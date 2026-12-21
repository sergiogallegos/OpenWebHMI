"""Compare saved Logix declarations to one OpenWebHMI feedback contract offline."""

import argparse
import asyncio
import csv
import hashlib
import json
import os
import re
import sys
from collections import defaultdict
from importlib import metadata
from pathlib import Path

import rockwell_cell as cell


def read_json(path):
    with path.open(encoding="utf-8-sig") as stream:
        return json.load(stream, object_pairs_hook=cell.unique)


def demo_targets(profile):
    cell.validate(profile)
    return [{"path": f"{profile['id']}/{key}", "address": profile["addresses"][key],
             "type": signal["type"], "meaning": signal["meaning"]}
            for key, signal in cell.SIGNALS.items()]


def device_targets(mapping):
    if not isinstance(mapping, list) or not 1 <= len(mapping) <= 72:
        raise ValueError("Expected a generated mapping.json array with 1–72 devices")
    targets = []
    names, paths = set(), set()
    for row in mapping:
        name, path = row["suggested_tag"], row["path"]
        if (not re.fullmatch(r"[A-Za-z][A-Za-z0-9_]{0,31}", name)
                or "__" in name or name.endswith("_") or name.lower() in names
                or not re.fullmatch(r"cell/device/[a-z][a-z0-9_]{0,18}", path)
                or path in paths or row["data_type"] != "BOOL" or row["access"] != "read"
                or row["kind"] not in {"motor", "cylinder", "valve", "camera", "sensor"}):
            raise ValueError(f"Expected unique scalar read-only BOOL mapping at {path}")
        names.add(name.lower())
        paths.add(path)
        targets.append({"path": path, "address": name, "type": "BOOL",
                        "meaning": row["kind"] + " feedback", "station": row["station"]})
    return targets


def index_tags(snapshot):
    groups = [(None, snapshot["controller_tags"])]
    if not isinstance(snapshot["programs"], list):
        raise ValueError("Expected programs from get_inventory")
    for program in snapshot["programs"]:
        if not isinstance(program["name"], str) or not program["name"]:
            raise ValueError("Missing program name")
        groups.append((program["name"], program["tags"]))
    index = defaultdict(list)
    for program, tags in groups:
        if not isinstance(tags, list):
            raise ValueError("Expected tag declarations from get_inventory")
        for tag in tags:
            scope = "program" if program else "controller"
            if tag["scope"] != scope or not isinstance(tag["name"], str) or not tag["name"]:
                raise ValueError("Missing or inconsistent tag scope/name")
            fields = ("name", "qualified_name", "scope", "tag_type", "data_type", "description",
                      "external_access", "dimensions", "alias_for")
            if "dimensions" not in tag or "alias_for" not in tag:
                raise ValueError("Missing array or alias metadata. Use full get_inventory output.")
            if any(tag.get(key) is not None and not isinstance(tag[key], str) for key in fields):
                raise ValueError("Invalid tag metadata")
            candidate = {key: tag.get(key) for key in fields}
            candidate["program"] = program
            index[tag["name"].casefold()].append(candidate)
    return index


def issues_for(target, candidates):
    if not candidates:
        return ["missing"]
    issues = []
    if len(candidates) > 1:
        scopes = {tag["program"] for tag in candidates}
        if len(scopes) > 1:
            issues.append("ambiguous_scope")
        if len(scopes) < len(candidates):
            issues.append("duplicate")
    for tag in candidates:
        if tag["scope"] != "controller":
            issues.append("program_scope")
        elif tag["qualified_name"] != tag["name"] or not tag["name"].isascii():
            issues.append("unsupported_name")
        if tag["tag_type"] != "Base":
            issues.append("unsupported_tag")
        if tag["alias_for"] is not None:
            issues.append("alias")
        if tag["dimensions"] is not None:
            issues.append("array")
        if tag["data_type"] != target["type"]:
            issues.append("type_mismatch")
        if not tag["external_access"]:
            issues.append("access_unknown")
        elif tag["external_access"] != "Read Only":
            issues.append("access_mismatch")
    return sorted(set(issues))


def compare(snapshot, targets):
    if not re.fullmatch("[0-9a-f]{64}", snapshot["source_sha256"]):
        raise ValueError("Missing saved project fingerprint")
    index = index_tags(snapshot)
    rows = []
    for target in targets:
        candidates = index[target["address"].casefold()]
        rows.append({**target, "candidates": candidates, "issues": issues_for(target, candidates)})
    report = {"schema_version": 1, "controller": snapshot["controller"]["name"],
              "format": snapshot["format"], "source_sha256": snapshot["source_sha256"],
              "software_revision": snapshot["software_revision"], "rows": rows,
              "unresolved": sum(bool(row["issues"]) for row in rows),
              "engineering_review_required": True, "connected": False}
    report["review_id"] = hashlib.sha256(json.dumps(report, sort_keys=True).encode()).hexdigest()
    return report


def export(report, reviewed, path):
    if report["unresolved"] or reviewed != report["review_id"]:
        raise ValueError("Unresolved signals or stale review. Review the current report first.")
    with path.open("x", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(["address", "type", "external_access"])
        for row in report["rows"]:
            tag = row["candidates"][0]
            writer.writerow([tag["name"], tag["data_type"], tag["external_access"]])


async def capture(source):
    # Keep saved JSON review usable in the standard-library-only demo environment.
    from mcp import ClientSession, StdioServerParameters
    from mcp.client.stdio import stdio_client

    if source.suffix.lower() not in {".l5x", ".l5k", ".acd"} or not source.is_file():
        raise ValueError("Select an approved saved L5X, ACD or L5K file")
    params = StdioServerParameters(command=sys.executable, args=[
        "-I", "-m", "logix_project_mcp.server", "--project", str(source.absolute())])
    async with stdio_client(params) as streams, ClientSession(*streams) as session:
        await session.initialize()
        result = await session.call_tool("get_inventory", {})
        if result.isError or not result.structuredContent:
            raise ValueError("get_inventory failed. Check the project with the upstream doctor.")
        snapshot = result.structuredContent
    with source.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    if (snapshot["source_sha256"] != digest or snapshot["format"] != source.suffix[1:].lower()
            or snapshot["file"] != source.name):
        raise ValueError("Saved project differs from the inventory snapshot")
    return snapshot


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    inputs = parser.add_mutually_exclusive_group(required=True)
    inputs.add_argument("--project", type=Path, help="Saved project via local logix-project-mcp")
    inputs.add_argument("--snapshot", type=Path, help="get_inventory structuredContent for review only")
    contracts = parser.add_mutually_exclusive_group(required=True)
    contracts.add_argument("--demo", action="store_true", help="Default Automated Cell 1 addresses")
    contracts.add_argument("--profile", type=Path, help="Existing Automated Cell 1 profile")
    contracts.add_argument("--mapping", type=Path, help="Generated machine mapping.json")
    parser.add_argument("--reviewed", help="Exact review ID approved by the controls engineer")
    parser.add_argument("--csv", type=Path, help="New private inventory CSV after review")
    args = parser.parse_args()
    if (args.reviewed is None) != (args.csv is None) or (args.csv and args.snapshot):
        parser.error("CSV export requires --project, --reviewed and --csv together")
    if args.mapping:
        targets = device_targets(read_json(args.mapping))
    else:
        targets = demo_targets(read_json(args.profile) if args.profile else cell.starter())
    if args.project:
        version = metadata.version("logix-project-mcp")
        snapshot = asyncio.run(capture(args.project))
    else:
        version = None
        snapshot = read_json(args.snapshot)
    report = compare(snapshot, targets)
    report["mcp_package_version"] = version
    report["input"] = "project" if args.project else "snapshot"
    if args.csv:
        export(report, args.reviewed, args.csv)
    print(json.dumps(report, indent=2))
    return 1 if report["unresolved"] else 0


if __name__ == "__main__":
    if os.name == "posix":
        os.umask(0o077)
    try:
        sys.exit(main())
    except ImportError:
        print(json.dumps({"schema_version": 1, "error":
              "Use a dedicated Python environment with logix-project-mcp or pass --snapshot"}),
              file=sys.stderr)
        sys.exit(2)
    except (ValueError, TypeError, KeyError, AttributeError, OSError, ExceptionGroup) as error:
        print(json.dumps({"schema_version": 1, "error": str(error)}), file=sys.stderr)
        sys.exit(2)
