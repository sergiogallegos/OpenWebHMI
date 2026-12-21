"""Package the Vite simulation as a self-contained page and downloadable archive."""

import base64
import hashlib
import re
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / "apps/runtime-web/build/automated-cell-1"
PUBLIC = ROOT / "apps/website/public"
PLAY = PUBLIC / "play"
ENTRY = ROOT / "apps/website/.demo/index.html"


def asset(extension):
    files = list((BUILD / "assets").glob(f"*.{extension}"))
    if len(files) != 1:
        raise ValueError(f"Expected one self-contained {extension} asset, got {files}")
    return files[0].read_text(encoding="utf-8")


def package():
    script = asset("js")
    style = asset("css")
    if re.search(r"</script|\bimport\s*\(|new WebSocket\(", script, re.I) or "</style" in style.lower():
        raise ValueError("Review embedded assets before distributing the offline demo")
    digest = base64.b64encode(hashlib.sha256(script.encode()).digest()).decode()
    policy = (f"default-src 'none'; script-src 'sha256-{digest}'; style-src 'unsafe-inline'; "
              "img-src data:; connect-src 'none'; base-uri 'none'; form-action 'none'")
    page = (BUILD / "automated-cell-1.html").read_text(encoding="utf-8")
    page, scripts = re.subn(r'<script [^>]*src="[^"]+\.js"[^>]*></script>', "",
                            page)
    page, styles = re.subn(r'<link [^>]*href="[^"]+\.css"[^>]*>', "", page)
    if (scripts, styles) != (1, 1):
        raise ValueError("Unexpected entry point in the cell build")
    page = page.replace("<head>", f'<head>\n<meta http-equiv="Content-Security-Policy" content="{policy}">')
    page = page.replace("</head>", f"<style>{style}</style></head>")
    page = page.replace("</body>", f'<script type="module">{script}</script></body>')
    files = {"index.html": page.encode()}
    for name in ("LICENSE", "LICENSE-POLICY.md", "MPL-2.0.txt", "THIRD_PARTY_NOTICES.md"):
        files[f"legal/{name}"] = (BUILD / "legal" / name).read_bytes()
    with ZipFile(PUBLIC / "OpenWebHMI-demo.zip", "w", compression=ZIP_DEFLATED) as archive:
        for name, data in files.items():
            target = ENTRY if name == "index.html" else PLAY / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
            archive.writestr(name, data)
        archive.writestr("README.txt", "Extract the folder and open index.html in a modern browser.\n"
                         "Simulation only. No PLC, login or installation required.\n"
                         "Keep the legal folder beside index.html. See License and source in the demo.\n"
                         "Guide and limitations: https://openwebhmi.com/demo/\n")


if __name__ == "__main__":
    package()
