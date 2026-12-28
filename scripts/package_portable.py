"""Build the Windows x64 local evaluation ZIP from a clean checkout."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
from zipfile import ZIP_DEFLATED, ZipFile

from package_cell import ROOT, BUILD, offline_files, with_checksums


RUNTIME = ROOT / "apps/runtime-web"
TARGET = "x86_64-pc-windows-msvc"
OUTPUT = ROOT / "target/portable/OpenWebHMI-windows-x64.zip"


def capture(*args):
    return subprocess.check_output(args, cwd=ROOT)


def notices():
    metadata = json.loads(capture("cargo", "metadata", "--format-version", "1", "--locked",
                                  "--offline", "--filter-platform", TARGET))
    packages = {item["id"]: item for item in metadata["packages"]}
    nodes = {item["id"]: item for item in metadata["resolve"]["nodes"]}
    pending = [key for key, item in packages.items() if item["name"] == "openwebhmi-gateway"]
    if len(pending) != 1:
        raise ValueError("Expected exactly one gateway package")
    report = []
    files = {}
    seen = set()
    while pending:
        key = pending.pop()
        if key in seen:
            continue
        seen.add(key)
        item = packages[key]
        name = f"{item['name']}-{item['version']}"
        report.append(f"Rust  {name}  {item['license'] or item['license_file']}")
        if item["source"]:
            for path in Path(item["manifest_path"]).parent.iterdir():
                if path.is_file() and path.name.upper().startswith(("LICENSE", "COPYING", "NOTICE")):
                    files[f"legal/rust/{name}/{path.name}"] = path.read_bytes()
        for dep in nodes[key]["deps"]:
            if any(kind["kind"] != "dev" for kind in dep["dep_kinds"]):
                pending.append(dep["pkg"])

    modules = RUNTIME / "node_modules"
    lock = (ROOT / "pnpm-lock.yaml").read_text(encoding="utf-8")
    for directory in (modules / "react", modules / "react-dom",
                      (modules / "react-dom").resolve().parent / "scheduler"):
        item = json.loads((directory / "package.json").read_bytes())
        name = f"{item['name']}@{item['version']}"
        if name not in lock:
            raise ValueError(f"{name} absent from pnpm lockfile")
        report.append(f"Browser  {name}  {item['license']}")
        files[f"legal/browser/{name}/LICENSE"] = (directory / "LICENSE").read_bytes()
    files["legal/dependencies.txt"] = (
        "Windows gateway dependency graph including build dependencies and browser libraries.\n"
        "Workspace feature resolution may include additional packages.\n\n"
        + "\n".join(sorted(report)) + "\n"
    ).encode()
    return files


def assemble(executable, source, revision):
    portable = RUNTIME / "build/portable"
    files = {
        "OpenWebHMI.exe": executable.read_bytes(),
        "index.html": (portable / "index.html").read_bytes(),
        "START-HERE.txt": (ROOT / "docs/deployment/portable-windows.md").read_bytes(),
        "Dockerfile": (ROOT / "deploy/portable/Dockerfile").read_bytes(),
        "LINUX.txt": (ROOT / "docs/deployment/portable-linux.md").read_bytes(),
        "source.zip": source,
        "BUILD.txt": f"Windows x64 evaluation build\nSource revision {revision}\n".encode(),
    }
    if b"ws://127.0.0.1:8080" not in files["index.html"]:
        raise ValueError("Expected the local portable runtime")
    for name, data in offline_files(BUILD, "automated-cell-1.html").items():
        files["cell/" + name] = data
        if name.startswith("legal/"):
            files[name] = data
    files.update(notices())
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    temporary = OUTPUT.with_suffix(".tmp")
    with ZipFile(temporary, "w", compression=ZIP_DEFLATED) as archive:
        for name, data in sorted(with_checksums(files).items()):
            archive.writestr(name, data)
    temporary.replace(OUTPUT)
    digest = hashlib.sha256(OUTPUT.read_bytes()).hexdigest()
    OUTPUT.with_suffix(".zip.sha256").write_text(f"{digest}  {OUTPUT.name}\n", encoding="ascii")
    print(OUTPUT, digest)


def main():
    if os.name != "nt" or f"host: {TARGET}" not in capture("rustc", "-vV").decode():
        raise SystemExit("Build on Windows x64 with the MSVC Rust toolchain")
    if capture("git", "status", "--porcelain"):
        raise SystemExit("Commit the intended sources before packaging")
    revision = capture("git", "rev-parse", "HEAD").decode().strip()
    env = dict(os.environ, OPENWEBHMI_BUILD_COMMIT=revision, NODE_ENV="production",
               RUSTFLAGS="-Ctarget-feature=+crt-static", CARGO_INCREMENTAL="0",
               CARGO_TARGET_DIR=str(ROOT / "target"))
    env.pop("CARGO_ENCODED_RUSTFLAGS", None)
    subprocess.run(["cargo", "build", "--locked", "--target", TARGET, "-p",
                    "openwebhmi-gateway", "--bin", "openwebhmi-gateway"],
                   cwd=ROOT, env=env, check=True)
    for config in ("cell", "portable"):
        subprocess.run(["node", "node_modules/vite/bin/vite.js", "build", "--config",
                        f"vite.{config}.config.ts", "--mode",
                        "portable" if config == "portable" else "production"],
                       cwd=RUNTIME, env=env, check=True)
    if capture("git", "status", "--porcelain") or capture("git", "rev-parse", "HEAD").decode().strip() != revision:
        raise SystemExit("Checkout changed during the build")
    source = capture("git", "archive", "--format=zip", revision)
    assemble(ROOT / "target" / TARGET / "debug/openwebhmi-gateway.exe", source, revision)


if __name__ == "__main__":
    main()
