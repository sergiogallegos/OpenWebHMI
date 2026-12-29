"""Generate native subscriptions and offline change frames from the supplied training ledger."""
import csv
import json
from pathlib import Path

from luma_sim import CASES, POINTS, Run
from mes_client import validate

ROOT = Path(__file__).parent
PAGES = {
    "Desk": ["Batch.State","Batch.Done","Quality.Status","MES.QueueDepth","Pack.Accepted","Pack.Rejected"],
    "Order": ["Order.","Checks."], "Recipe": ["Batch."], "Materials": ["Material."],
    "Blend": ["Blend.","Pack.Buffer"], "Packaging": ["Pack."], "Genealogy": ["Material.Lot","Material.Carton"],
    "Balance": ["Quality.","Material.TotalIssued"], "Quality": ["Quality.","Checks."],
    "MES": ["MES."], "Record": ["MES.RecordState","Order.Batch"], "Diagnostics": ["Sim."]
}


def save(name, value, compact=False):
    dest = ROOT/name
    dest.parent.mkdir(exist_ok=True)
    dest.write_text(json.dumps(value,ensure_ascii=False,indent=None if compact else 2)+"\n",encoding="utf8")


def path(key):
    return "luma/"+key.replace(".", "_")


def generate():
    if {p["node"] for p in POINTS} != set(range(8001,8065)) or len({p["id"] for p in POINTS})!=64:
        raise ValueError("Node mapping")
    with (ROOT/"Luma_Nodes.csv").open(encoding="utf-8-sig") as stream:
        if list(csv.DictReader(stream)) != [{k:str(v) for k,v in point.items()} for point in POINTS]:
            raise ValueError("Node CSV differs from contract")
    traces = {}
    for case in CASES:
        run = Run()
        run.dispatch(case)
        changes = []
        previous = {}
        for tick in range(211):
            frame = run.state()
            changes.append({key:value for key,value in frame.items() if previous.get(key)!=value})
            previous = frame
            run.step()
        doc=run.record()
        validate(doc)
        if case=="B11" and doc!=json.loads((ROOT/"Luma_Example_EBR.json").read_text(encoding="utf8")):
            raise ValueError("B11 example mismatch")
        traces[case]=dict(changes=changes,events=doc["events"])
        run.close()
    save("traces.json",traces,True)
    config=['''schema_version = 1
name = "luma-batch"
[[drivers]]
id = "luma"
type = "opcua"
[drivers.config]
endpoint = "opc.tcp://127.0.0.1:0/luma/"
security_policy = "None"
message_security_mode = "None"
sampling_interval_ms = 100
pki_dir = "./luma-pki"''']
    with (ROOT/"points.csv").open("w",encoding="utf8",newline="") as stream:
        writer=csv.writer(stream)
        writer.writerow(["id","path","node","type","unit","access","ownership","proposed_bench"])
        for point in POINTS:
            key=point["id"]
            if point["access"]!="read":
                raise ValueError(key)
            writer.writerow([key,path(key),point["node"],point["type"],point["unit"],"read",point["origin"],
                             "" if key.startswith(("MES.","Sim.","Order.")) else point["symbol"]])
            config.append(f'''[[tags]]
path = "{path(key)}"
driver = "luma"
address = "ns=0;i={point['node']}"
[tags.history]
rate_ms = 0''')
    (ROOT/"project.toml").write_text("\n\n".join(config)+"\n",encoding="utf8")
    counter=0
    bound=set()

    def node(kind,props,children=None,key=None):
        nonlocal counter
        counter+=1
        if key:
            bound.add(key)
        return dict(id="batch"+str(counter),kind=kind,props=props,children=children or [],
                    bindings=[dict(prop="value",source=dict(kind="tag",path=path(key)))] if key else [])

    tabs,pages=[],[]
    for name,prefixes in PAGES.items():
        tabs.append(dict(id=name,label=name))
        rows=[node("Label",dict(text="TRAINING • SYNTHETIC RECORD • NO PRODUCT RELEASE   /   "+name))]
        if name=="Quality":
            rows.append(node("AlarmTable",dict(projectId="luma-batch",title="Gateway hold events",stateFilter="all")))
        if name=="Diagnostics":
            rows.append(node("Trend",dict(tagPaths=[path("MES.QueueDepth"),path("Pack.Processed")],
                                          windowSeconds=240,maxPoints=300,showLegend=True)))
        cards=[]
        for p in POINTS:
            key=p["id"]
            if key.startswith(tuple(prefixes)):
                if p["type"] in ("Int32","Double"):
                    cards.append(node("KpiCard",dict(label=key,unit=p["unit"],decimals=int(p["type"]=="Double")),key=key))
                else:
                    cards.append(node("Container",dict(direction="column",gap=4,padding=4),
                                      [node("Label",dict(text=key)),node("ValueDisplay",dict(format="auto"),key=key)]))
        for index in range(0,len(cards),3):
            rows.append(node("Container",dict(direction="row",gap=8,padding=4),cards[index:index+3]))
        container=node("Container",dict(direction="column",gap=8,padding=4),rows)
        container["id"]=name
        pages.append(container)
    if len(bound)!=64:
        raise ValueError("Unmapped nodes")
    save("views/overview.json",dict(id="overview",schema_version=1,title="Luma Batch",
         root=node("Tabs",dict(tabs=tabs,activeTab="Desk",tabPosition="left"),pages)))
    save("alarms/alarms.json",[dict(id="batch-held",tag_path=path("Batch.Held"),priority=2,
         label="Training hold",message="Inspect phase evidence",enabled=True,require_ack=False,
         condition=dict(kind="digital",active_when=True))])
    save("bindings.json",dict(tags={key:path(key) for key in sorted(bound)},orphan=[],pages=PAGES))


if __name__=="__main__":
    generate()
