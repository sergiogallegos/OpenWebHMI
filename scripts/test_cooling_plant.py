"""Offline North Loop deployment checks. Never open a network connection."""
import http.client
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import tomllib
import unittest
import xml.etree.ElementTree as ET


ROOT = Path(__file__).resolve().parent.parent
PREPARE = ROOT / "examples/projects/cooling-plant/prepare.py"


class CoolingPlantTests(unittest.TestCase):
    def test_controller_contract(self):
        controller = ET.parse(PREPARE.parent / "NorthLoop.L5X").find("Controller")
        self.assertEqual(controller.get("Name"), "NorthLoop_UA")
        self.assertEqual([module.get("Name") for module in controller.findall("./Modules/Module")], ["Local"])
        self.assertEqual(controller.find("./Tasks/Task").get("DisableUpdateOutputs"), "true")
        self.assertEqual(controller.find("./Tasks/Task").get("Rate"), "100")
        tags = controller.findall("./Tags/Tag")
        exposed = {tag.get("Name") for tag in tags if tag.get("OpcUaAccess") == "Read Only"}
        config = tomllib.loads((PREPARE.parent / "project.toml").read_text())
        self.assertEqual(exposed, {"NL_" + item["path"].split("/")[1] for item in config["tags"]})
        for tag in tags:
            self.assertIn(tag.get("OpcUaAccess", "None"), ["None", "Read Only"])
            self.assertIn(tag.get("ExternalAccess"), ["None", "Read Only"])
            if tag.get("Name") in exposed:
                self.assertEqual(tag.get("DataType"), "REAL")
        logic = "\n".join(line.text for line in controller.findall(".//STContent/Line"))
        for name in exposed:
            self.assertIn(name + " :=", logic)

    def test_simulator_records_temperature_and_standby_zero(self):
        config = tomllib.loads((PREPARE.parent / "project.toml").read_text())
        history = {tag["path"]: tag["history"] for tag in config["tags"] if "history" in tag}
        self.assertEqual(history, {
            "plant/supply": {"rate_ms": 1000},
            "plant/pumpB": {"rate_ms": 1000},
        })

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.workspace = Path(folder.name) / "Cooling Plant"
        self.project = self.workspace / "projects/cooling-plant/project.toml"
        self.arguments = ["--controller", "192.168.10.10", "--namespace", "6",
                          "--port", "4841", "--prefix", "NorthLoop."]

    def prepare(self, *args):
        return subprocess.run([sys.executable, PREPARE, self.workspace, *args],
                              text=True, capture_output=True, check=False)

    def test_matching_secure_contract_and_no_overwrite(self):
        result = self.prepare(*self.arguments)
        self.assertEqual(result.returncode, 0, result.stderr)
        data = tomllib.loads(self.project.read_text(encoding="utf8"))
        config = data["drivers"][0]["config"]
        self.assertEqual(config["endpoint"], "opc.tcp://192.168.10.10:4841")
        self.assertEqual(config["security_policy"], "Basic256Sha256")
        self.assertEqual(config["message_security_mode"], "SignAndEncrypt")
        self.assertFalse(config["trust_server_certs"])
        self.assertTrue(config["verify_server_certs"])
        self.assertEqual(len(data["tags"]), 13)
        for tag in data["tags"]:
            self.assertEqual(tag["address"], "ns=6;s=NorthLoop." + tag["path"].split("/")[1])
        self.assertEqual(self.prepare("--verify").returncode, 0)
        self.assertNotEqual(self.prepare(*self.arguments).returncode, 0)
        original = self.project.read_text(encoding="utf8")
        for changed in [original.replace("Basic256Sha256", "None"),
                        original.replace("NorthLoop.supply", "Output"),
                        original + '\n[[drivers]]\nid = "other"\n']:
            self.project.write_text(changed, encoding="utf8")
            self.assertNotEqual(self.prepare("--verify").returncode, 0)

    def test_rejects_invalid_target_or_mapping(self):
        for args in [["--controller", "203.0.113.1"], ["--namespace", "65536"],
                     ["--port", "0"], ["--prefix", 'bad"prefix']]:
            self.assertNotEqual(self.prepare(*self.arguments, *args).returncode, 0)
            self.assertFalse(self.workspace.exists())

    def test_launcher_never_accepts_an_implicit_hardware_target(self):
        for args in [["--hardware", str(self.workspace)], ["--isolated"],
                     ["--hardware", str(self.workspace), "--isolated", "--check"],
                     ["--hardware", str(self.workspace), "--isolated", "--quality"]]:
            result = subprocess.run(["node", ROOT / "scripts/cooling_plant.ts", *args],
                                    text=True, capture_output=True, check=False)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("requires --hardware WORKSPACE and --isolated", result.stderr)

    def test_standalone_server_exposes_only_runtime_files(self):
        server = self.workspace / "serve.ts"
        runtime = self.workspace / "runtime"
        (runtime / "assets").mkdir(parents=True)
        (runtime / "legal").mkdir()
        (runtime / "index.html").write_text("<html><head></head><body></body></html>")
        (runtime / "assets/example.js").write_text("sample")
        (runtime / "legal/LICENSE").write_text("license")
        shutil.copyfile(PREPARE.with_name("serve.ts"), server)
        for value in ["0", "65536", "example.org", "1/path"]:
            self.assertNotEqual(subprocess.run(["node", server, "--port", value], capture_output=True).returncode, 0)
        with socket.socket() as gateway:
            gateway.bind(("127.0.0.1", 0))
            port = str(gateway.getsockname()[1])
        args = ["node", server, "--port", port, "--simulation"]
        with subprocess.Popen(args, stdout=subprocess.PIPE, text=True) as child:
            try:
                ready = child.stdout.readline().strip()
                self.assertRegex(ready, r"^Cooling listening http://127\.0\.0\.1:\d+/$")
                client = http.client.HTTPConnection(ready.split("//")[1].rstrip("/"), timeout=5)
                self.addCleanup(client.close)
                for path, status, data in [
                    ("/", 200, f'<meta name="gateway" content="ws://127.0.0.1:{port}">'.encode()),
                    ("/index.html", 200, b'<meta name="simulation" content="true">'),
                    ("/assets/example.js", 200, b"sample"), ("/legal/LICENSE", 200, b"license"),
                    ("/assets/../../serve.ts", 404, b""), ("/serve.ts", 404, b"")]:
                    client.request("GET", path)
                    response = client.getresponse()
                    self.assertEqual(response.status, status)
                    self.assertIn(data, response.read())
                client.request("GET", "/", headers={"Host": "example.org"})
                self.assertEqual(client.getresponse().status, 403)
            finally:
                child.terminate()


if __name__ == "__main__":
    unittest.main()
