"""Stage a fresh Cell 1 monitoring project locally without opening any sockets."""

import argparse
import shutil
import tomllib
from ipaddress import IPv4Address
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("workspace", type=Path)
    parser.add_argument("--controller", type=IPv4Address, default="127.0.0.1")
    parser.add_argument("--namespace", type=int, default=6)
    args = parser.parse_args()
    if not 1 <= args.namespace <= 65535:
        parser.error("Choose a nonzero UInt16 namespace from the server browse results.")
    if args.controller.is_multicast or args.controller.is_unspecified or args.controller.is_reserved:
        parser.error("Choose a unicast address.")
    source = Path(__file__).resolve().parent
    template = (source / "project.toml").read_text(encoding="utf-8")
    text = template.replace("127.0.0.1:4840", f"{args.controller}:4840").replace(
        "ns=6;s=", f"ns={args.namespace};s=")
    project = tomllib.loads(text)
    tags = project["tags"]
    config = project["drivers"][0]["config"]
    if (len(tags) != 53 or len({tag["path"] for tag in tags}) != 53
            or len({tag["address"] for tag in tags}) != 53
            or any(not tag["address"].startswith(f"ns={args.namespace};s=") for tag in tags)
            or config["endpoint"] != f"opc.tcp://{args.controller}:4840"
            or config["security_policy"] != "Basic256Sha256"
            or config["message_security_mode"] != "SignAndEncrypt"
            or config["trust_server_certs"] or not config["verify_server_certs"]):
        parser.error("Unexpected project template. Check the original kit.")
    try:
        args.workspace.mkdir(mode=0o700)
    except FileExistsError:
        parser.error("Choose a new workspace. Existing files are never replaced.")
    target = args.workspace / "projects/cell1-opcua"
    (target / "views").mkdir(parents=True)
    (target / "project.toml").write_text(text, encoding="utf-8")
    shutil.copyfile(source / "views/machine.json", target / "views/machine.json")
    print(f"Staged 53 mappings at {target.resolve()}. No network connection was made.")


if __name__ == "__main__":
    main()
