"""Rio Claro, fictional signals only. Python 3.10+, no dependencies.
python rio_claro_sim.py --check
python rio_claro_sim.py W01 --serve
python rio_claro_sim.py W02 --trace > W02.jsonl
"""
import argparse
import json
from pathlib import Path
import socket
import socketserver
import struct
import threading
import time

DOC = json.loads(Path(__file__).with_name("Rio_Claro_Points.json").read_text(encoding="utf8"))
MB = DOC["modbus"]
POINTS = DOC["points"]
REMOTE = [p for p in POINTS if "offset" in p]
CASES = [s["id"] for s in DOC["scenarios"]]
INIT = {p["id"]:p["initial"] for p in REMOTE}
LIFT = [p["id"] for p in REMOTE if p["group"]=="LIFT"]


def frame(case, t):
    """Closed-form playback. Sample at integer t, rates cover [t,t+1)."""
    x = INIT.copy()
    freeze = case in ("W05","W11") and 30 <= t < 60
    for b in MB["blocks"]:
        x[b["group"]+".Sequence"] = t % 65536

    def pulse(a,b):
        return min(max(t-a,0),b-a)

    def tank(name, value):
        x[name+".Volume"] = round(value, 4)
        x[name+".Level"] = round(100 * value / x[name+".Capacity"], 4)

    storm = case in ("W01","W02","W11")
    proof = storm and case!="W02" and 40<=t<140
    diverted = 32*pulse(40,140) if storm and case!="W02" else 0
    arrival = 40*pulse(20,100) if storm else 0
    x["WetWell.Inflow"] = 85 if storm and 20<=t<100 else 45
    x["Lift02.Request"] = storm and 37<=t<140
    x["Lift02.RunProof"] = proof
    x["Lift02.Speed"] = 70 if proof else 0
    x["Lift02.Power"] = 10 if proof else 0
    x["Lift02.Flow"] = 32 if proof else 0
    x["WetWell.Discharge"] = x["Headworks.Inflow"] = 45+x["Lift02.Flow"]
    tank("WetWell",12+(arrival-diverted)/1000)
    tank("Equalization",100+diverted/1000)

    if case=="W03" and 30<=t<65:
        x["FilterA.QualityValid"]=x["Finished.AnalyzerValid"]=False
    if case=="W04":
        if 20<=t<70:
            x.update({"Blower01.Speed":50,"Blower01.Power":29,"Aeration.AirFlow":600})
        x["Aeration.DO"]=round(2.4-0.02*pulse(25,75)+0.02*pulse(75,125),2)
    if case=="W06":
        if 20<=t<80:
            x.update({"FilterA.WashActive":True,"FilterA.InService":False,"FilterA.Flow":0,
                      "FilterB.Flow":40,"Finished.Flow":40,"Reservoir.Inflow":40,
                      "Raw.Flow":42,"Reservoir.WashDraw":5})
        tank("Reservoir",300-0.025*pulse(20,80))
    if case=="W07":
        if 20<=t<80:
            x["Zone.Flow"]=x["Reservoir.Demand"]=80
            x["HighLift01.Power"]=41
        tank("Reservoir",300-0.020*pulse(20,80))
    if case=="W08":
        x["Zone.Pressure"]=330+2*pulse(20,45)-2*pulse(70,95)
    if case=="W09":
        x["Secondary.Blanket"]=round(0.85+0.01*pulse(20,80)-0.01*pulse(80,140),2)
    if case=="W10" and 30<=t<60:
        x["Zone.MeterValid"]=False
    if freeze:
        old=frame(case,29)
        for key in LIFT:
            x[key]=old[key]
    return x


def encode(x):
    result={}
    for p in REMOTE:
        n=round(x[p["id"]]*p["divisor"])
        if not 0<=n<=65535:
            raise ValueError(p["id"])
        result[p["offset"]]=n
    return result


def answer(pdu, raw):
    """Support only two read functions. Sparse holes are unmapped."""
    fc=pdu[0]
    def exception(code):
        return bytes((fc|128,code))
    if fc not in (3,4):
        return exception(1)
    if len(pdu)!=5:
        return exception(3)
    start,count=struct.unpack(">HH",pdu[1:])
    if not 1<=count<=125:
        return exception(3)
    try:
        vals=[raw[i] for i in range(start,start+count)]
    except KeyError:
        return exception(2)
    return bytes((fc,count*2))+struct.pack(">"+str(count)+"H",*vals)


class Reader(socketserver.StreamRequestHandler):
    def handle(self):
        self.request.settimeout(10)
        try:
            while True:
                header=self.rfile.read(7)
                if len(header)!=7:
                    break
                tx,protocol,length,unit=struct.unpack(">HHHB",header)
                if protocol or not 2<=length<=254 or unit!=MB["unit"]:
                    break
                pdu=self.rfile.read(length-1)
                if len(pdu)!=length-1:
                    break
                reply=answer(pdu,self.server.snapshot())
                self.wfile.write(struct.pack(">HHHB",tx,0,len(reply)+1,unit)+reply)
        except (OSError,TimeoutError):
            return


class LocalServer(socketserver.ThreadingTCPServer):
    daemon_threads=True
    allow_reuse_address=True


def server(case,port):
    if MB["server"]!="127.0.0.1":
        raise ValueError("This fixture is loopback only")
    srv=LocalServer(("127.0.0.1",port),Reader)
    start=time.monotonic()
    srv.snapshot=lambda:encode(frame(case,int(time.monotonic()-start)))
    return srv


def verify():
    def expect(condition, label):
        if not condition:
            raise ValueError(label)
    expect(len(POINTS)==len(set(p["id"] for p in POINTS))==162,"point ids")
    expect(len(REMOTE)==len({p["offset"] for p in REMOTE})==139,"offsets")
    expect(all(p["access"]=="read" for p in POINTS),"access")
    expect(encode(INIT)=={p["offset"]:p["initial_raw"] for p in REMOTE},"seed")
    for case in CASES:
        for t in range(181):
            x=frame(case,t)
            expect(set(x)==set(INIT),"field set")
            encode(x)
            expect(x["Raw.Flow"]==x["Finished.Flow"]+x["Clarifier.SludgeFlow"],"water")
            expect(x["Effluent.Flow"]==x["Reuse.Flow"]+x["Reuse.OtherOutflow"],"reuse")
            if t and case not in ("W05","W11"):
                for tank,delta in [
                  ("WetWell",prev["WetWell.Inflow"]-prev["WetWell.Discharge"]),
                  ("Equalization",prev["Headworks.Inflow"]-prev["Equalization.Outflow"]),
                  ("Reservoir",prev["Reservoir.Inflow"]-prev["Reservoir.Demand"]-prev["Reservoir.WashDraw"])]:
                    expect(abs(x[tank+".Volume"]-prev[tank+".Volume"]-delta/1000)<1e-6,case+tank)
            prev=x
    for case,t,tag,n in [
        ("W01",100,"WetWell.Volume",13.28),("W01",140,"WetWell.Volume",12),
        ("W01",140,"Equalization.Volume",103.2),("W02",100,"WetWell.Volume",15.2),
        ("W03",40,"Finished.AnalyzerValid",False),("W04",75,"Aeration.DO",1.4),
        ("W05",59,"LIFT.Sequence",29),("W06",80,"Reservoir.Volume",298.5),
        ("W07",80,"Reservoir.Volume",298.8),("W08",45,"Zone.Pressure",380),
        ("W09",80,"Secondary.Blanket",1.45),("W10",50,"Zone.MeterValid",False),
        ("W11",50,"Headworks.Inflow",77),("W11",50,"WetWell.Discharge",45)]:
        expect(frame(case,t)[tag]==n,case+tag)
    with server("W00",0) as srv:
        srv.snapshot=lambda:encode(frame("W00",0))
        thread=threading.Thread(target=srv.serve_forever,daemon=True)
        thread.start()
        try:
            with socket.create_connection(srv.server_address,timeout=3) as sock, sock.makefile("rb") as r:
                def read(fc,start,count):
                    sock.sendall(struct.pack(">HHHBBHH",1,0,6,MB["unit"],fc,start,count))
                    tx,pr,size,unit=struct.unpack(">HHHB",r.read(7))
                    expect((tx,pr,unit)==(1,0,MB["unit"]),"header")
                    return r.read(size-1)
                for block in MB["blocks"]:
                    start,n=block["offset"],block["count"]
                    for fc in [3,4]:
                        raw=read(fc,start,n)
                        expect(raw[:2]==bytes([fc,2*n]),"response")
                        expect(list(struct.unpack(">"+str(n)+"H",raw[2:]))==[encode(INIT)[i] for i in range(start,start+n)],"block")
                expect(read(3,99,1)==bytes([131,2]),"hole")
                expect(read(6,0,1)==bytes([134,1]),"write refusal")
        finally:
            srv.shutdown()
            thread.join()
    print("PASS | 162 points | 139 register offsets | 12 x 181 model frames | FC03/04 loopback, unmapped and write checks")


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scenario",nargs="?",default="W01",choices=CASES)
    group=parser.add_mutually_exclusive_group(required=True)
    for opt in ("check","trace","serve"):
        group.add_argument("--"+opt,action="store_true")
    args=parser.parse_args()
    if args.check:
        verify()
    elif args.trace:
        for t in range(181):
            print(json.dumps(dict(t=t,case=args.scenario,signals=frame(args.scenario,t))))
    else:
        with server(args.scenario,MB["port"]) as srv:
            print("SIMULATION",args.scenario,srv.server_address,"unit",MB["unit"],"FC03/04 read only. Ctrl+C to stop.",flush=True)
            try:
                srv.serve_forever()
            except KeyboardInterrupt:
                pass
