"""Exercise a locally built Windows ZIP. QA needs Python 3.11+ and websocket-client."""
import argparse
from contextlib import closing, contextmanager
import hashlib
import json
import os
from pathlib import Path
import queue
import secrets
import shutil
import socket
import subprocess
import tempfile
import threading
import zipfile

from station_production import login, receive


READY = "OpenWebHMI SIMULATION | ws://127.0.0.1:"
PASSWORD = "First-run admin password: "
OPEN = dict(kind="view.open", project_id="portable-demo", view_id="home")


def check(condition, message):
    if not condition:
        raise RuntimeError(message)


def busy_port(executable, env):
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        endpoint = f"127.0.0.1:{listener.getsockname()[1]}"
        result = subprocess.run(
            [executable, "--portable", "--bind", endpoint],
            cwd=executable.parent, env=env, stdin=subprocess.DEVNULL,
            capture_output=True, timeout=20,
        )
        check(result.returncode != 0 and f"failed to bind gateway listener at {endpoint}".encode()
              in result.stderr, "Missing busy-port diagnostic")
        check(PASSWORD.encode() not in result.stdout + result.stderr,
              "Busy port consumed the first-run password")


def audit_key_refusal(executable, env, key, diagnostic):
    invalid = env.copy()
    if key is None:
        invalid.pop("OPENWEBHMI_AUDIT_HMAC_KEY")
    else:
        invalid["OPENWEBHMI_AUDIT_HMAC_KEY"] = key
    result = subprocess.run(
        [executable, "--portable", "--bind", "127.0.0.1:0"],
        cwd=executable.parent, env=invalid, stdin=subprocess.DEVNULL,
        capture_output=True, timeout=20,
    )
    output = result.stdout + result.stderr
    check(result.returncode != 0 and diagnostic in output, "Missing audit key diagnostic")
    check(PASSWORD.encode() not in output and READY.encode() not in output,
          "Rejected audit key exposed a password or reported readiness")
    check(key is None or key.encode() not in output, "Diagnostic exposed the supplied key")


@contextmanager
def gateway(executable, env):
    # Keep credentials off disk, out of process arguments and out of failure reports.
    lines = queue.Queue()

    def drain(output):
        for line in output:
            if line.startswith((PASSWORD, READY)):
                lines.put(line.rstrip())
        lines.put(None)

    with subprocess.Popen(
        [executable], cwd=executable.parent, env=env, stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8", errors="replace",
    ) as process:
        reader = threading.Thread(target=drain, args=(process.stdout,))
        reader.start()
        try:
            password = None
            while True:
                try:
                    line = lines.get(timeout=20)
                except queue.Empty:
                    raise TimeoutError("Gateway readiness message missing") from None
                check(line is not None, "Gateway exited before the simulation was ready")
                if line.startswith(READY):
                    yield int(line.removeprefix(READY)), password
                    break
                check(password is None, "Gateway displayed a password twice")
                password = line.removeprefix(PASSWORD)
        finally:
            # Abrupt termination also checks SQLite recovery on the next launch.
            process.terminate()
            process.wait(timeout=10)
            reader.join()


def verify_auth(port):
    import websocket
    with closing(websocket.create_connection(
        f"ws://127.0.0.1:{port}", timeout=10, suppress_origin=True,
        http_no_proxy=["127.0.0.1"], redirect_limit=0,
    )) as client:
        client.send(json.dumps(OPEN))
        reply = json.loads(client.recv())
        check(reply.get("kind") == "error" and reply.get("code") == "auth.required",
              "Anonymous client was not challenged")


def view(client):
    client.send(json.dumps(OPEN))
    message = receive(client)
    check(message["kind"] == "view.definition" and message["project_id"] == OPEN["project_id"]
          and message["view_id"] == OPEN["view_id"], "Expected the portable demo home view")
    return message["view"]


def verify(archive, browser=False):
    check(os.name == "nt", "Run this test on Windows")
    checksum = archive.with_suffix(".zip.sha256").read_text(encoding="ascii").split()[0]
    check(hashlib.sha256(archive.read_bytes()).hexdigest() == checksum, "ZIP checksum mismatch")
    with tempfile.TemporaryDirectory(prefix="OpenWebHMI QA ") as folder:
        root = Path(folder)
        tools = root / "empty path"
        tools.mkdir()
        local = root / "Local AppData"
        local.mkdir()
        data = local / "OpenWebHMI" / "Portable"
        env = dict(OPENWEBHMI_AUDIT_HMAC_KEY=secrets.token_hex(32),
                   SystemRoot=os.environ["SystemRoot"], LOCALAPPDATA=str(local),
                   USERPROFILE=folder, PATH=str(tools), TEMP=folder, TMP=folder)
        original = root / "first installation" / "OpenWebHMI.exe"
        candidate = root / "staged update" / "OpenWebHMI.exe"
        with zipfile.ZipFile(archive) as package:
            sums = package.read("SHA256SUMS").decode().splitlines()
            expected = {name: digest for digest, name in (line.split("  ", 1) for line in sums)}
            check(sorted(package.namelist()) == sorted([*expected, "SHA256SUMS"]), "Invalid manifest")
            for name, digest in expected.items():
                check(hashlib.sha256(package.read(name)).hexdigest() == digest, f"Bad digest for {name}")
            for name in ("OpenWebHMI.exe", "index.html", "cell/index.html"):
                check(package.getinfo(name).file_size > 0, f"Empty archive entry {name}")
            for executable in (original, candidate):
                package.extractall(executable.parent)

        audit_key_refusal(original, env, None, b"OPENWEBHMI_AUDIT_HMAC_KEY")
        audit_key_refusal(original, env, "too-short", b"32 bytes")
        check(not any(data.rglob("*")), "Invalid audit key initialized a profile")
        busy_port(original, env)
        check(not any(data.rglob("*")), "Gateway wrote data before binding")
        changed = "Retained after portable restart"
        with gateway(original, env) as (port, password):
            check(password, "First run did not display a generated password")
            verify_auth(port)
            if browser:
                subprocess.run(["node", Path(__file__).with_name("check_portable.ts"),
                                original.parent], input=password.encode(), check=True)
            with login(port, "admin", password) as client:
                base = view(client)
                check(base["title"] != changed, "Expected a newly seeded view")
                client.send(json.dumps(dict(kind="project.save_view", request_id="qa",
                                            project_id=OPEN["project_id"], base=base,
                                            view=dict(base, title=changed))))
                result = receive(client)
                check(result["kind"] == "project.save_result" and result["request_id"] == "qa",
                      "Gateway did not confirm the edited view")

        saved = data / "projects" / OPEN["project_id"] / "views" / "home.json"
        check(json.loads(saved.read_bytes())["title"] == changed, "Missing persisted edit")
        # Copy the stopped profile including SQLite journals. A second profile ensures
        # the restored gateway cannot accidentally read the original installation.
        restored = root / "restored profile"
        shutil.copytree(data, restored / data.relative_to(local))
        journal = data / "openwebhmi-audit.sqlite"
        before = hashlib.sha256(journal.read_bytes()).digest()
        audit_key_refusal(candidate, env, secrets.token_hex(32), b"audit hash chain broken")
        check(hashlib.sha256(journal.read_bytes()).digest() == before,
              "Wrong key changed the audit journal")
        busy_port(candidate, env)
        for executable, profile in ((original, local), (candidate, local), (original, restored)):
            with gateway(executable, dict(env, LOCALAPPDATA=str(profile))) as (port, generated):
                check(generated is None, "Restart generated a new credential")
                with login(port, "admin", password) as client:
                    check(view(client)["title"] == changed, "Restart overwrote a saved edit")
                    client.send(json.dumps(dict(kind="tag.subscribe", paths=["system/sim/counter"])))
                    update = receive(client)
                    check(update["kind"] == "tag.update" and update["path"] == "system/sim/counter"
                          and update["quality"] == "good", "Expected a healthy simulated counter")
            check(not any(executable.parent.rglob("*.sqlite")), "Database in replaceable files")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--browser", action="store_true")
    options = parser.parse_args()
    verify(options.archive, options.browser)
    print("Passed audit key recovery, busy port, authenticated simulation, edit, restart, update recovery and cold restore")
