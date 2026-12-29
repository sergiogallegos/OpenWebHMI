"""Example MES consumer. Local synthetic data only. No external targets."""
import argparse
import json
from pathlib import Path
import time
from urllib.request import Request, urlopen
from urllib.error import HTTPError

BASE="http://127.0.0.1:18088/v1/"

def request(path,data=None):
    req=Request(BASE+path,data=json.dumps(data).encode() if data else None,headers={"Content-Type":"application/json"})
    try:
        with urlopen(req,timeout=4) as f:
            return json.load(f)
    except HTTPError as exc:
        raise SystemExit(f"HTTP {exc.code}: "+exc.read().decode()) from exc


def validate(doc):
    def check(cond,why):
        if not cond:
            raise ValueError(why)
    ev=doc["events"]
    check(doc["training"] and doc["order"],"No training order")
    check([m["sequence"] for m in ev]==list(range(1,len(ev)+1)),"event sequence")
    check(len(set(m["id"] for m in ev))==len(ev),"duplicate event")
    check(all(m["batch"]==doc["order"]["batch_id"] and m["order"]==doc["order"]["order_id"] for m in ev),"foreign batch")
    items=[m["data"] for m in ev if m["kind"]=="ITEM"]
    check(len(set(x["serial"] for x in items))==len(items),"duplicate serial")
    check(all(x["lots"]==doc["order"]["lots"] for x in items),"lot genealogy")
    check(len(items)==doc["received_items"]==doc["accepted"]+doc["rejected"],"item counts")
    check(sum(x["result"]=="ACCEPT" for x in items)==doc["accepted"],"accepted count")
    if doc["report"]:
        check(len(items)==doc["order"]["planned"]==doc["report"]["processed"],"completion mismatch")
        check(all(doc[k]==doc["report"][k] for k in ["accepted","rejected"]),"summary mismatch")
    else:
        check(doc["delivery"] in ("BLOCKED","INCOMPLETE"),"incomplete transport")
    return doc["delivery"]


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case",choices=[f"B{i:02}" for i in range(12)])
    parser.add_argument("--out",type=Path,help="New file only")
    args=parser.parse_args()
    out=args.out or Path("EBR_"+args.case+".json")
    if out.exists():
        raise SystemExit("Use a new --out path. Existing file kept.")
    print("Dispatch",request("dispatch",dict(scenario=args.case)),flush=True)
    end=time.monotonic()+300
    last=None
    while time.monotonic()<end:
        x=request("state")
        status=(x["Batch.State"],x["Batch.Phase"],x["MES.LinkUp"],x["MES.RecordState"])
        if status!=last:
            print(x["Sim.Tick"],*status,"pending",x["MES.QueueDepth"],flush=True)
            last=status
        if x["Batch.State"] in ("BLOCKED","ABORTED","COMPLETE") and not x["MES.QueueDepth"]:
            doc=request("ebr")
            if doc["order"]["scenario"]!=args.case:
                raise ValueError("unexpected scenario")
            disposition=validate(doc)
            with out.open("x",encoding="utf-8") as f:
                json.dump(doc,f,indent=2)
            print("Saved",out,disposition,doc["accepted"],"accepted",doc["rejected"],"rejected")
            return
        time.sleep(.25)
    raise SystemExit("Timed out waiting for a terminal state and empty outbox.")


if __name__=="__main__":
    main()
