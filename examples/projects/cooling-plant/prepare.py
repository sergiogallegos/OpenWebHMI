"""Prepare or verify a private North Loop monitoring workspace without networking."""
import argparse
from ipaddress import IPv4Address, IPv4Network
import json
from pathlib import Path
import re
import shutil
import tomllib


SOURCE = Path(__file__).resolve().parent
SIGNALS = ("supply", "returnTemp", "primaryIn", "primaryOut", "flow", "pressure",
           "level", "valve", "pumpA", "pumpB", "load", "power", "ambient")
NETWORKS = tuple(map(IPv4Network, ("10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16")))


def configuration(workspace, controller, port, namespace, prefix):
    if not any(controller in network for network in NETWORKS):
        raise ValueError("Choose a private IPv4 address on the approved isolated network.")
    if not (1 <= port <= 65535 and 1 <= namespace <= 65535):
        raise ValueError("Port and namespace must be in 1..65535.")
    if not re.fullmatch(r"[A-Za-z0-9_.:]{0,96}", prefix):
        raise ValueError("Use letters, digits, periods, underscores or colons for the common prefix.")
    pki = json.dumps((workspace / "cooling-client-pki").as_posix(), ensure_ascii=False)
    text = f'''schema_version = 1
name = "cooling-plant"

[[drivers]]
id = "plant"
type = "opcua"

[drivers.config]
endpoint = "opc.tcp://{controller}:{port}"
security_policy = "Basic256Sha256"
message_security_mode = "SignAndEncrypt"
trust_server_certs = false
verify_server_certs = true
sampling_interval_ms = 500
pki_dir = {pki}
'''
    for name in SIGNALS:
        text += f'''
[[tags]]
path = "plant/{name}"
driver = "plant"
address = "ns={namespace};s={prefix}{name}"
'''
    return text


def verify(workspace, project):
    text = (project / "project.toml").read_text(encoding="utf8")
    data = tomllib.loads(text)
    endpoint = data["drivers"][0]["config"]["endpoint"]
    target = re.fullmatch(r"opc\.tcp://([0-9.]+):(\d+)", endpoint)
    node = re.fullmatch(r"ns=(\d+);s=(.*)supply", data["tags"][0]["address"])
    if not target or not node or text != configuration(
            workspace, IPv4Address(target[1]), int(target[2]), int(node[1]), node[2]):
        raise ValueError("Expected an unmodified prepared monitoring project.")
    for name in ("views/overview.json", "alarms/alarms.json"):
        if (project / name).read_bytes() != (SOURCE / name).read_bytes():
            raise ValueError(f"Unexpected {name}. Prepare a fresh workspace.")
    return text


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("workspace", type=Path)
    parser.add_argument("--controller", type=IPv4Address)
    parser.add_argument("--port", type=int, default=4840)
    parser.add_argument("--namespace", type=int)
    parser.add_argument("--prefix", default="")
    parser.add_argument("--verify", action="store_true")
    args = parser.parse_args()
    workspace = args.workspace.resolve()
    project = workspace / "projects/cooling-plant"
    try:
        if args.verify:
            print(verify(workspace, project), end="")
            return
        if args.controller is None or args.namespace is None:
            parser.error("Specify --controller and --namespace from the approved server.")
        text = configuration(workspace, args.controller, args.port, args.namespace, args.prefix)
        workspace.mkdir(mode=0o700)
        for name in ("views/overview.json", "alarms/alarms.json"):
            (project / name).parent.mkdir(parents=True)
            shutil.copyfile(SOURCE / name, project / name)
        (project / "project.toml").write_text(text, encoding="utf8")
        print(f"Prepared {project} for local review. No network connection was made.")
    except (ValueError, TypeError, KeyError, IndexError, OSError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
