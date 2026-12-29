"""Build schema-v1 monitoring tabs and compact offline playback from the same fixture."""
import csv
import json
from pathlib import Path
import re

from rio_claro_sim import CASES, MB, POINTS, REMOTE, frame, encode

ROOT = Path(__file__).parent
PAGES = {
    "Desk": ["Finished.Flow","Zone.Flow","Reservoir.Volume","WetWell.Discharge","Headworks.Inflow","Effluent.Flow"],
    "Intake": ["Raw.","Intake","Clarifier."],
    "Filters": ["Filter","Finished."],
    "Storage": ["Reservoir.","Zone.","HighLift"],
    "Lift": ["WetWell.","Lift","Headworks.Inflow"],
    "Headworks": ["Headworks.","Equalization.","Primary."],
    "Aeration": ["Aeration.","Blower"],
    "Reuse": ["Secondary.","Effluent.","Reuse."],
    "Energy": [point["id"] for point in REMOTE if point["id"].endswith(".Power")],
    "Alarms": ["Lift02.Request","Lift02.RunProof","Zone.MeterValid"],
    "History": ["WetWell.Discharge","Headworks.Inflow"],
    "Training": [block["group"]+"." for block in MB["blocks"]],
}


def path(key):
    return "rio/"+key.replace(".", "_")


def save(filename, data, compact=False):
    dest = ROOT / filename
    dest.parent.mkdir(exist_ok=True)
    dest.write_text(json.dumps(data, ensure_ascii=False, indent=None if compact else 2)+"\n", encoding="utf8")


def build():
    expected = {offset:block["group"] for block in MB["blocks"]
                for offset in range(block["offset"], block["offset"]+block["count"])}
    if len({path(p["id"]) for p in POINTS}) != 162 or len(REMOTE) != 139:
        raise ValueError("Missing or duplicated points")
    if len(set(p["offset"] for p in REMOTE)) != 139:
        raise ValueError("Duplicate offset")
    for point in POINTS:
        if not re.fullmatch(r"[A-Za-z0-9]+\.[A-Za-z0-9]+(?:\.[A-Za-z0-9]+)?", point["id"]) or point["access"] != "read":
            raise ValueError(point)
        if point in REMOTE and (expected.get(point["offset"]) != point["group"] or
                                point["word"] != "%MW"+str(point["offset"]) or point["divisor"] <= 0 or
                                point["raw"] != "UINT16" or point["kind"] not in ("bool","number")):
            raise ValueError(point)
    with (ROOT/"Rio_Claro_Register_Map.csv").open("w", encoding="utf8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames="group id unit kind access offset word raw divisor initial_raw initial".split())
        writer.writeheader()
        writer.writerows(POINTS)
    with (ROOT/"points.csv").open("w", encoding="utf8", newline="") as stream:
        sheet = csv.writer(stream)
        sheet.writerow(["id","group","binding","offset","proposed_word","divisor","unit","access","history"])
        for point in POINTS:
            sheet.writerow([point["id"],point["group"],path(point["id"]) if "offset" in point else "",
                            point.get("offset"),point.get("word"),point.get("divisor"),point["unit"],"read","raw 1s" if "offset" in point else "session"])
    playback = {}
    for case in CASES:
        rows = [frame(case,t) for t in range(181)]
        for row in rows:
            encode(row)
        playback[case] = {key:[row[key] for row in rows] for key in rows[0]
                          if any(row[key]!=rows[0][key] for row in rows[1:])}
    save("traces.json", playback, True)
    config = ['''schema_version = 1
name = "rio-claro"

[[drivers]]
id = "rio"
type = "modbus"
[drivers.config]
transport = "tcp"
host = "127.0.0.1"
port = 15027
connection_timeout_ms = 5000
request_timeout_ms = 2000
poll_rate_ms = 1000''']
    for p in REMOTE:
        config.append(f'''[[tags]]
path = "{path(p['id'])}"
driver = "rio"
address = "{MB['unit']}/holding/{p['offset']}:u16"
[tags.history]
rate_ms = 1000''')
    (ROOT/"project.toml").write_text("\n\n".join(config)+"\n", encoding="utf8")
    counter = 0
    bound = set()

    def node(kind, props, children=None, key=None):
        nonlocal counter
        counter += 1
        if key:
            bound.add(key)
        return dict(id="rio"+str(counter), kind=kind, props=props, children=children or [],
                    bindings=[dict(prop="value", source=dict(kind="tag", path=path(key)))] if key else [])

    tabs, pages = [], []
    for page, prefixes in PAGES.items():
        tabs.append(dict(id=page, label=page))
        rows = [node("Label", dict(text="TRAINING • SYNTHETIC DATA   /   "+page+"   /   FC03 raw words"))]
        if page=="Alarms":
            rows.append(node("AlarmTable", dict(projectId="rio-claro", title="Gateway validity alarms", stateFilter="all")))
        if page=="History":
            rows.append(node("Trend",dict(tagPaths=list(map(path,prefixes)),windowSeconds=180,maxPoints=181,showLegend=True)))
        cards = [node("KpiCard", dict(label=p["id"], unit="raw ÷ "+str(p["divisor"]), decimals=0), key=p["id"])
                 for p in REMOTE if p["id"].startswith(tuple(prefixes))]
        for index in range(0,len(cards),3):
            rows.append(node("Container",dict(direction="row",padding=4,gap=8),cards[index:index+3]))
        container=node("Container",dict(direction="column",gap=8,padding=4),rows)
        container["id"]=page
        pages.append(container)
    if len(bound)!=139:
        raise ValueError("Unmapped registers")
    save("views/overview.json",dict(id="overview",schema_version=1,title="Rio Claro",
         root=node("Tabs",dict(tabs=tabs,activeTab="Desk",tabPosition="left"),pages)))
    save("alarms/alarms.json",[dict(id=key.replace(".","-"),tag_path=path(key),priority=2,
        label=key+" invalid",message="Training validity flag low",enabled=True,require_ack=False,
        condition=dict(kind="low_limit",threshold=0.5)) for key in ["Zone.MeterValid","Finished.AnalyzerValid","Aeration.ProbeValid"]])
    save("bindings.json",dict(tags={key:path(key) for key in sorted(bound)},orphan=[],
         local=[p["id"] for p in POINTS if p["group"]=="LOCAL"],pages=PAGES))


if __name__=="__main__":
    build()
