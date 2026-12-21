"""Search the graphics registry or prepare a new, offline project theme."""

import argparse
import json
from pathlib import Path

LIBRARY = Path(__file__).resolve().parents[1] / "packages/component-library/src"
GRAPHICS = json.loads((LIBRARY / "graphics.json").read_text(encoding="utf-8"))
PALETTES = json.loads((LIBRARY / "project-palettes.json").read_text(encoding="utf-8"))


def search(query):
    return {
        kind: entry for kind, entry in GRAPHICS.items()
        if query.casefold() in " ".join([kind, *entry.values()]).casefold()
    }


def export_theme(name, mode, destination):
    theme = PALETTES[name].copy()
    if mode:
        theme["mode"] = mode
    destination.parent.mkdir(parents=True, exist_ok=True)
    with destination.open("x", encoding="utf-8") as output:
        json.dump(theme, output, indent=2)
        output.write("\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("search").add_argument("query", nargs="?", default="")
    commands.add_parser("palettes")
    export = commands.add_parser("export")
    export.add_argument("palette", choices=PALETTES)
    export.add_argument("destination", type=Path)
    export.add_argument("--mode", choices=["light", "dark"])
    args = parser.parse_args()
    if args.command == "export":
        try:
            export_theme(args.palette, args.mode, args.destination)
        except OSError as error:
            parser.error(str(error))
        return
    print(json.dumps(search(args.query) if args.command == "search" else list(PALETTES), indent=2))


if __name__ == "__main__":
    main()
