"""Offline test oracle for five Arroyo Link scenarios. Standard library only, Python 3.10+.
Run python arroyo_replay.py --check or python arroyo_replay.py S01 > freeze.jsonl
The output is a compact subset of expected observations, not live PLC data.
"""
import argparse
import json
import math
from pathlib import Path
import re

FILE = Path(__file__).with_name("Arroyo_Link_Points.json")
DOC = json.loads(FILE.read_text(encoding="utf-8"))
P = {x["id"]: x for x in DOC["points"]}
CASES = {x["id"]: x for x in DOC["scenarios"] if x["reference_replay"]}


def initial(name):
    return P[name]["initial"]


def replay(case, duration=120):
    """One-second frames. Flow over [t,t+1) updates the next frame's total."""
    changes = CASES[case]["stimuli"]
    rate = initial("ORG.Meter.Rate") / 3600
    window = DOC["time"]["window_s"]
    inlet = actual = measured = 0.0
    inventory = initial("SEG02.Inventory")
    epoch = initial("RCV.Meter.Epoch")
    last_seq = -1
    last_total = last_rate = None
    samples = {}
    gap = False
    high = low = 0
    alarm = False
    for t in range(duration + 1):
        events = {r[2]: r[4:] for r in changes if r[0] <= t < r[1]}
        if "new_epoch" in events:
            measured = 0.0
            epoch += 1
            samples.clear()
        delivered_rate = rate * events.get("delivery_factor", [1.0])[0]
        apparent_rate = delivered_rate * events.get("meter_factor", [1.0])[0]
        missing = "freeze_source" in events
        if not missing:
            last_seq, last_total, last_rate = t, measured, apparent_rate * 3600
        age = t - last_seq
        quality = ("BAD" if age >= 10 else "STALE" if age >= 3 else
                   "RECOVERING" if gap and not missing else "GOOD")
        eligible = not missing and not gap
        gap = missing
        if not eligible:
            samples.clear()
        else:
            samples[t] = (inlet, measured, inventory)
        residual = None
        if t-window in samples:
            prev_in, prev_out, prev_inv = samples.pop(t-window)
            residual = round((inlet-prev_in)-(measured-prev_out)-(inventory-prev_inv),6)
            high = high+1 if abs(residual) > 2 else 0
            low = low+1 if abs(residual) < 1 else 0
            if high >= 3:
                alarm = True
            if low >= 3:
                alarm = False
        else:
            high = low = 0
        row = {"scenario":case, "t":t, "RCV.Sequence":last_seq, "RCV.Meter.Total":last_total,
               "RCV.Meter.Rate":last_rate,"RCV.Meter.Epoch":epoch,
               "Health.RCV.Age":age,"quality":quality,"fresh_for_balance":eligible,
               "ORG.Meter.Total":inlet,"SEG02.Inventory":inventory,
               "RCV.TK01.Volume":initial("RCV.TK01.Volume")+last_total if case=="S01" else initial("RCV.TK01.Volume")+actual,
               "Batch.Percent":100*inlet/initial("Transfer.Target"),
               "Balance.Valid":residual is not None,"Balance.Residual":residual,
               "Balance.Advisory":alarm}
        yield {k:round(v,6) if isinstance(v,float) else v for k,v in row.items()}
        inlet += rate
        actual += delivered_rate
        measured += apparent_rate
        inventory += rate - delivered_rate


def check():
    def require(test, name):
        if not test:
            raise ValueError(name)
    require(len(P)==len(DOC["points"])==182,"point count or duplicate")
    syms = [item["symbol"] for item in P.values() if "symbol" in item]
    require(len(set(x.upper() for x in syms))==len(syms)==153,"PLC symbol count or collision")
    require(all(re.fullmatch(r'K6_[A-Za-z0-9_]+',x) and len(x)<=40 for x in syms),"symbol format")
    require(all(x["access"]=="read" for x in P.values()),"access")
    require(len({x["id"] for x in DOC["scenarios"]})==len(DOC["scenarios"])==12,"scenarios")
    for item in P.values():
        if "symbol" in item:
            require(type(item["initial"]) is {"REAL":float,"DINT":int,"BOOL":bool}[item["datatype"]],item["id"])
    a,b,c,d,e = [list(replay(f"S0{i}")) for i in range(5)]
    require(a[60]["Balance.Residual"]==0 and a[120]["Batch.Percent"]==10,"baseline")
    require([b[i]["quality"] for i in (22,29,40,41)]==["STALE","BAD","RECOVERING","GOOD"],"quality")
    require(b[39]["RCV.Sequence"]==19 and b[39]["RCV.Meter.Rate"]==3600,"last known")
    require(all(not r["Balance.Valid"] for r in b[:101]) and b[101]["Balance.Valid"],"recovery")
    require(b[120]["RCV.Meter.Total"]==120 and not any(x["Balance.Advisory"] for x in b),"no false alarm")
    require(c[60]["Balance.Residual"]==4 and c[62]["Balance.Advisory"] and not c[120]["Balance.Advisory"],"meter bias")
    require(math.isclose(d[60]["SEG02.Inventory"],1802) and all(x["Balance.Residual"]==0 for x in d[60:]),"inventory")
    require(not e[104]["Balance.Valid"] and e[105]["Balance.Residual"]==0,"epoch")
    print("PASS | 182 points | 153 distinct PLC symbols | 12 scenarios | S00-S04 replay checks")


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case",nargs="?",choices=sorted(CASES),default="S01")
    parser.add_argument("--check",action="store_true")
    args=parser.parse_args()
    if args.check:
        check()
    else:
        for frame in replay(args.case):
            print(json.dumps(frame,allow_nan=False))
