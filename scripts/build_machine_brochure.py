"""Rebuild the product overview and machine HMI brochure from the local website gallery.

Run with Python 3 and ReportLab. The website uses the same PDF as the standalone copy.
"""
from pathlib import Path
from shutil import copyfile

from reportlab.lib.colors import HexColor
from reportlab.pdfgen.canvas import Canvas
from reportlab.pdfbase.pdfmetrics import stringWidth

ROOT = Path(__file__).resolve().parents[1]
PUBLIC = ROOT / "apps/website/public"
OUTPUT = ROOT / "output/pdf/OpenWebHMI-brochure.pdf"
BLUE, INK, GRAY = "#008CC2", "#0A0E1A", "#4A5568"
GREEN, CLOUD, WHITE = "#00B894", "#F5F7FA", "#FFFFFF"
URL = "https://openwebhmi.com"
REPO = "https://github.com/sergiogallegos/OpenWebHMI"
OUTPUT.parent.mkdir(parents=True, exist_ok=True)
pdf = Canvas(str(OUTPUT), pagesize=(640, 800), invariant=True, pageCompression=True)
pdf.setTitle("OpenWebHMI | Automated Cell 1")
pdf.setAuthor("OpenWebHMI")
pdf.setSubject("An open-source machine HMI, from offline simulation to Rockwell monitoring")


def box(x, top, width, height, color, radius=0):
    pdf.setFillColor(HexColor(color))
    pdf.roundRect(x, 800 - top - height, width, height, radius, stroke=0, fill=1)


def text(x, top, value, size=16, color=INK, weight="Helvetica", limit=604):
    if x + stringWidth(value, weight, size) > limit:
        raise ValueError(f"Line exceeds margin: {value}")
    pdf.setFillColor(HexColor(color))
    pdf.setFont(weight, size)
    pdf.drawString(x, 800 - top, value)


def link(x, top, label, dest, color="#00658E"):
    text(x, top, label, 14, color, "Helvetica-Bold")
    pdf.linkURL(dest, (x, 796 - top, x + stringWidth(label, "Helvetica-Bold", 14), 816 - top))


def header(number, section, dark=False):
    color = WHITE if dark else INK
    brand = BLUE
    box(0, 0, 640, 800, INK if dark else WHITE)
    for x, offset in [(38, 0), (62, -5)]:
        box(x, 32, 3, 22, brand)
        for y in [32, 51]:
            box(x + offset, y, 8, 3, brand)
    pdf.circle(51.5, 757, 3, fill=1, stroke=0)
    text(74, 50, "OpenWebHMI", 20, color, "Helvetica-Bold")
    text(485, 48, f"PRE-ALPHA   /   0{number}", 12, color, "Helvetica-Bold")
    text(38, 98, section.upper(), 13, GREEN if dark else "#00658E", "Helvetica-Bold")
    box(38, 747, 564, 1, "#344155" if dark else "#DCE4EF")
    link(38, 778, "openwebhmi.com", URL, color)
    link(447, 778, "Explore the source  +", REPO, color)


def shot(name, top):
    box(33, top - 5, 574, 362.5, "#DCE4EF", 9)
    pdf.drawImage(str(PUBLIC / f"screenshots/automated-cell-1-{name}.png"),
                  38, 800 - top - 352.5, width=564, height=352.5)


def feature(number, section, title, subtitle, image, items):
    header(number, section)
    text(38, 147, title, 36, INK, "Helvetica-Bold")
    text(38, 180, subtitle, 17, GRAY)
    shot(image, 207)
    for index, (name, copy) in enumerate(items):
        top = 608 + 72 * index
        box(38, top - 17, 5, 46, BLUE if not index else GREEN, 2)
        text(56, top, name, 18, INK, "Helvetica-Bold")
        text(56, top + 24, copy, 15, GRAY)
    pdf.showPage()


header(1, "Open-source machine HMI", True)
text(38, 159, "Automated Cell 1", 52, WHITE, "Helvetica-Bold")
text(38, 197, "A browser-based inspection line you can run on a laptop.", 20, WHITE)
shot("overview", 235)
text(38, 644, "Choose your own PC and display.", 24, WHITE, "Helvetica-Bold")
text(38, 680, "Compare shift yield with the last 35 inspections. Spot the reject.", 18, "#CBDAEF")
text(38, 710, "Free and open source. No per-screen or server license fees.", 18, "#CBDAEF")
pdf.showPage()

feature(2, "Operator workflow", "What stopped the line?",
        "Use the start conditions and live signal quality to investigate a stop.",
        "diagnostics", [
            ("Reproduce a fault", "Select Simulate jam. The drive stops and the outfeed signal changes."),
            ("Recover deliberately", "Clear the jam, reset the fault, then press Start to resume in Auto."),
        ])
feature(3, "Inspection", "Check the right part.",
        "The demo pairs a local camera illustration with its part ID and age.",
        "camera", [
            ("Test stale data", "Stop for 15 seconds. The image expires until the next cycle or refresh."),
            ("Keep the result in context", "A mismatched frame stays hidden. Refreshing adds no inspection."),
        ])
feature(4, "Production history", "Trace a rejected rotor.",
        "The red × in Overview marks a reject. Find its part ID in History.",
        "history", [
            ("Look up AC-1272", "Open History after reloading. Select Reject and enter the part ID."),
            ("Understand the counts", "History holds 35 recent parts. Overview shows simulated shift totals."),
        ])
feature(5, "OpenWebHMI Designer", "Build a machine profile.",
        "Start before login. Choose a template, equipment and panel width.",
        "wizard", [
            ("Compare preview modes", "Disconnected shows missing data. Simulate lets you step one cycle."),
            ("Keep the source editable", "Save a revision, clone the ID and export a widget or project files."),
        ])
feature(6, "Rockwell EtherNet/IP", "Map the controller tags.",
        "Give your coding agent the 18-tag contract and a controller inventory.",
        "gateway", [
            ("Generate and check the mapping", "The agent stages a project and verifies 18 signals on a local simulator."),
            ("Physical PLC testing remains open", "Use approved read-only tags and review the mapping with site staff."),
        ])
feature(7, "Local configuration", "Switch to monitoring.",
        "Use rust-ethernet-ip 1.2.1, the open-source Rust driver library (MIT).",
        "configuration", [
            ("Prepare the profile in the local source demo", "Enter the IP, slot and tags. Download the file for your agent to check."),
            ("Confirm the deployed target", "Sign in to the reviewed gateway. Return to simulation to try commands."),
        ])
header(8, "Try the pre-alpha")
text(38, 151, "Run your first cycle.", 39, INK, "Helvetica-Bold")
text(38, 190, "Enjoy Ignition or FactoryTalk Optix? Try this free demo.", 19, GRAY)
text(38, 220, "Choose Stop, then Manual, then Single cycle. Watch the count.", 17, GRAY)
box(38, 246, 564, 66, BLUE, 12)
text(60, 287, "Launch the simulation at openwebhmi.com/play/", 21, WHITE, "Helvetica-Bold")
pdf.linkURL(URL + "/play/", (38, 488, 602, 554))
text(38, 361, "Prefer to build locally?", 24, INK, "Helvetica-Bold")
text(38, 393, "Give Codex, Claude Code or your preferred coding agent this prompt.", 16, GRAY)
box(38, 415, 564, 152, INK, 13)
for index, command in enumerate([
    "Clone https://github.com/sergiogallegos/OpenWebHMI into a new",
    "folder. Read AGENTS.md and the Automated Cell 1 agent guide.",
    "Install the pinned dependencies. Run the demo locally and verify",
    "one manual cycle and jam recovery. Stay in simulation.",
]):
    text(55, 450 + 29 * index, command, 16, WHITE)
text(38, 609, "The website and offline ZIP simulate the entire cell. The local gateway", 16, GRAY)
text(38, 633, "example is read-only. Physical PLC testing is still pending.", 16, GRAY)
link(38, 681, "Download the ZIP, read the setup guide and give feedback  +", URL + "/demo/")
text(38, 722, "AGPL-3.0-only core   /   MPL-2.0 protocol packages", 14, GRAY)
pdf.showPage()
pdf.save()
copyfile(OUTPUT, PUBLIC / OUTPUT.name)

pdf = Canvas(str(ROOT / "brand/OpenWebHMI.pdf"), pagesize=(640, 800),
             invariant=True, pageCompression=True)
pdf.setTitle("OpenWebHMI | Product overview")
pdf.setAuthor("OpenWebHMI")
header(1, "Open-source HMI and SCADA")
text(38, 146, "Build a machine HMI with AI agents.", 32, INK, "Helvetica-Bold")
text(38, 178, "Describe the machine, review the screens and test in a browser.", 17, GRAY)
shot("overview", 202)
text(38, 596, "Try Automated Cell 1", 23, INK, "Helvetica-Bold")
text(38, 624, "Run a cycle, trace a rejected part or simulate a jam. No PLC required.", 16, GRAY)
box(38, 646, 564, 54, BLUE, 9)
text(56, 680, "Launch the demo at openwebhmi.com/play/", 20, WHITE, "Helvetica-Bold")
pdf.linkURL(URL + "/play/", (38, 100, 602, 154))
text(38, 729, "AGPL-3.0-only core   /   MPL-2.0 protocol packages", 14, GRAY)
pdf.showPage()
pdf.save()
