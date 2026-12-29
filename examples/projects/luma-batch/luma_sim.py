"""Luma Batch | deterministic fictional batch + local MES + optional OPC UA.
Python 3.10+. Run --check first. Only --serve and --check-opc need asyncua.
"""
import argparse
import asyncio
import copy
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import sqlite3
import tempfile
import threading
import time
from urllib.request import Request, urlopen
from urllib.error import HTTPError

SPEC=json.loads(Path(__file__).with_name("Luma_Batch.json").read_text(encoding="utf-8"))
R=SPEC["recipe"]
POINTS=SPEC["points"]
CASES=[v["id"] for v in SPEC["scenarios"]]
URL="opc.tcp://127.0.0.1:48480/luma/"
LOCK=threading.RLock()


def order_for(case):
    return dict(order_id="WO-08-"+case,batch_id="LOT-08-"+case,scenario=case,product="PLACEBO-DEMO",
                recipe=R["id"],revision=2 if case=="B02" else R["revision"],planned=100,
                lots=R["inputs"].copy())


def model(case,t):
    """Credit ledger, not a formulation or process controller."""
    order=order_for(case)
    actual=order["lots"].copy()
    if case=="B01":
        actual["LotA"]="SIM-OTHER"
    reason={"B01":"MATERIAL_MISMATCH","B02":"REVISION_MISMATCH","B03":"CLEARANCE_MISSING"}.get(case,"")
    delay=0
    if case in ("B04","B11"):
        delay=max(0,min(t-65,15))
        if 65<=t<80:
            reason="EQUIPMENT_HOLD"
    if case=="B05":
        delay=max(0,min(t-85,10))
        if 85<=t<95:
            reason="INSPECTION_INVALID"
    blocked=case in ("B01","B02","B03")
    abort=case=="B09" and t>=70
    if abort:
        reason="ABORTED_TRAINING"
    logical=0 if blocked else min(t-delay,70 if abort else 150)
    ph=[p for p in R["phases"] if p["start"]<=logical][-1]
    phase=ph["name"]
    done=logical==150
    state="BLOCKED" if blocked else "ABORTED" if abort else "HELD" if reason else "COMPLETE" if done else "RUNNING"
    running=state=="RUNNING"
    a=(605 if case=="B08" else 600) if logical>=10 else 0
    b=400 if logical>=10 else 0
    transferred=100*max(0,min(logical-30,10))
    count=min(100,max(0,logical-40))
    reject=set(R["reject_items"])
    if case=="B10":
        reject.update(range(61,69))
    bad=sum(i<=count for i in reject)
    good=count-bad
    result=("REJECT" if count in reject else "ACCEPT") if count else "NONE"
    difference=a+b-1000 if logical>=140 else 0
    exception=bool(difference or bad>4 or abort)
    status=("BLOCKED" if blocked else "INCOMPLETE" if abort else "EXCEPTION_REVIEW" if exception
            else "AWAITING_REVIEW" if done else "IN_PROCESS")
    data={}
    def put(group,**values):
        data.update({group+"."+k:v for k,v in values.items()})
    put("Sim",Tick=t,Sequence=t*2+2,Scenario=case,Training=True)
    put("Order",Id=order["order_id"],Batch=order["batch_id"],Product=order["product"],RecipeId=R["id"],
        Revision=order["revision"],Planned=100,Status=state)
    put("Batch",State=state,Procedure=R["procedure"],UnitProcedure=ph["unit_procedure"],Operation=ph["operation"],
        Phase=phase,LogicalTime=logical,Progress=round(logical/1.5,3),Held=state=="HELD",Reason=reason,Done=done)
    put("Checks",Clearance=case!="B03",MaterialMatch=case!="B01",RevisionMatch=case!="B02",
        EquipmentReady=reason!="EQUIPMENT_HOLD",Deviation=bool(exception or reason or delay))
    put("Material",**actual,IssuedA=a,IssuedB=b,TotalIssued=a+b)
    put("Blend",Unit="BLD01",Busy=running and phase in ("ISSUE","BLEND","TRANSFER"),Available=True,
        Load=a+b-transferred,MixProof=phase=="BLEND" and running,TransferProof=phase=="TRANSFER" and running,
        TransferTotal=transferred)
    put("Pack",Unit="PKG01",Ready=not reason,Busy=running and phase=="PACK" and count<100,
        InspectionValid=reason!="INSPECTION_INVALID",Buffer=transferred-count*10,Processed=count,Accepted=good,
        Rejected=bad,LastSerial=order["batch_id"]+f"-{count:03}" if count else "",LastResult=result,
        LastCase=f"CASE-{(good-1)//12+1:02}" if result=="ACCEPT" else "")
    put("Quality",Status=status,ReviewRequired=done or exception,Loss=bad*10,Credited=good*10,
        Difference=difference,Reconciled=logical>=140 and difference==0)
    return data


def event_list(current,previous):
    x=current
    def changed(key):
        return previous.get(key)!=x[key]
    if not previous:
        yield "ORDER",order_for(x["Sim.Scenario"])
        yield "LOT_CHECK",{key:x[key] for key in ["Material.LotA","Material.LotB","Material.CartonLot",
            "Checks.Clearance","Checks.MaterialMatch","Checks.RevisionMatch"]}
    if changed("Batch.State"):
        yield "STATE",dict(state=x["Batch.State"],reason=x["Batch.Reason"])
    if changed("Batch.Phase"):
        yield "PHASE",dict(phase=x["Batch.Phase"],operation=x["Batch.Operation"],unit_procedure=x["Batch.UnitProcedure"])
    if changed("Material.TotalIssued") and x["Material.TotalIssued"]:
        yield "ISSUE",dict(a=x["Material.IssuedA"],b=x["Material.IssuedB"],lots=R["inputs"])
    if changed("Pack.Processed") and x["Pack.Processed"]:
        yield "ITEM",dict(serial=x["Pack.LastSerial"],result=x["Pack.LastResult"],
                          case=x["Pack.LastCase"] or None,lots=R["inputs"])
    if changed("Quality.Status"):
        yield "QUALITY",dict(status=x["Quality.Status"])
    if changed("Batch.Phase") and x["Batch.Phase"]=="RECONCILE":
        yield "BALANCE",dict(issued=x["Material.TotalIssued"],accepted=x["Quality.Credited"],
                             reject=x["Quality.Loss"],difference=x["Quality.Difference"])
    if x["Batch.Done"] and changed("Batch.Done"):
        yield "REPORT",dict(processed=x["Pack.Processed"],accepted=x["Pack.Accepted"],
                            rejected=x["Pack.Rejected"],status=x["Quality.Status"])


class Run:
    """Separate SQLite source outbox and receiver tables, one fictional order per file."""
    def __init__(self,db=":memory:"):
        self.db=sqlite3.connect(db,check_same_thread=False)
        self.db.executescript("""
          CREATE TABLE IF NOT EXISTS saved (id INTEGER PRIMARY KEY, data TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS outbox (seq INTEGER PRIMARY KEY, payload TEXT NOT NULL, ack INTEGER DEFAULT 0);
          CREATE TABLE IF NOT EXISTS inbox (seq INTEGER PRIMARY KEY, payload TEXT NOT NULL);
        """)
        row=self.db.execute("SELECT data FROM saved WHERE id=1").fetchone()
        self.s=json.loads(row[0]) if row else dict(case=None,t=-1,seq=0,retries=0,dupes=0,ack=0,link=True)
    def save(self):
        self.db.execute("INSERT OR REPLACE INTO saved VALUES(1,?)",(json.dumps(self.s),))
    def dispatch(self,case):
        if case not in CASES:
            raise ValueError("unknown case")
        if self.s["case"]:
            return 200 if self.s["case"]==case else 409
        self.s["case"]=case
        with self.db:
            self.save()
        self.step()
        return 201
    def step(self):
        s=self.s
        c=s["case"]
        if not c or s["t"]>=210:
            return
        before=model(c,s["t"]) if s["t"]>=0 else {}
        s["t"]+=1
        t=s["t"]
        x=model(c,t)
        s["link"]=not (c in ("B06","B11") and 55<=t<(180 if c=="B11" else 165))
        with self.db:
            for kind,detail in event_list(x,before):
                s["seq"]+=1
                msg=dict(id=f'{x["Order.Batch"]}:{s["seq"]:04}',sequence=s["seq"],tick=t,
                         batch=x["Order.Batch"],order=x["Order.Id"],kind=kind,data=detail)
                self.db.execute("INSERT INTO outbox(seq,payload) VALUES (?,?)",(s["seq"],json.dumps(msg,sort_keys=True)))
            self.save()
        if s["link"]:
            for seq,payload in self.db.execute("SELECT seq,payload FROM outbox WHERE ack=0 ORDER BY seq LIMIT 12").fetchall():
                with self.db:
                    added=self.db.execute("INSERT OR IGNORE INTO inbox VALUES(?,?)",(seq,payload)).rowcount
                    if not added:
                        if self.db.execute("SELECT payload FROM inbox WHERE seq=?",(seq,)).fetchone()[0]!=payload:
                            raise ValueError("conflicting event")
                        s["dupes"]+=1
                    self.save()
                if c in ("B07","B11") and not s["retries"] and json.loads(payload)["kind"]=="ITEM" and t>=(70 if c=="B07" else 180):
                    s["retries"]+=1
                    with self.db:
                        self.save()
                    break
                with self.db:
                    self.db.execute("UPDATE outbox SET ack=1 WHERE seq=?",(seq,))
                    s["ack"]=seq
                    self.save()
    def state(self):
        s=self.s
        if s["t"]<0:
            return {}
        x=model(s["case"],s["t"])
        n=self.db.execute("SELECT COUNT(*) FROM inbox").fetchone()[0]
        pending=s["seq"]-s["ack"]
        status="SYNC_PENDING" if pending else x["Quality.Status"]
        x.update({"MES.LinkUp":s["link"],"MES.QueueDepth":pending,"MES.Received":n,"MES.LastAck":s["ack"],
                  "MES.Retries":s["retries"],"MES.DuplicateReceipts":s["dupes"],
                  "MES.SentComplete":x["Batch.Done"] and pending==0,"MES.RecordState":status})
        return x
    def events(self):
        return [json.loads(r[0]) for r in self.db.execute("SELECT payload FROM inbox ORDER BY seq")]
    def record(self):
        events=self.events()
        items=[m["data"] for m in events if m["kind"]=="ITEM"]
        order=next((m["data"] for m in events if m["kind"]=="ORDER"),None)
        report=next((m["data"] for m in events if m["kind"]=="REPORT"),None)
        return dict(training=True,order=order,master_recipe=R,received_items=len(items),
                    accepted=sum(m["result"]=="ACCEPT" for m in items),rejected=sum(m["result"]=="REJECT" for m in items),
                    report=report,delivery=self.state().get("MES.RecordState","WAITING"),
                    disposition="TRAINING ONLY - NO RELEASE",events=events)
    def close(self):
        self.db.close()


def api(run,port=18088):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self,*args):
            pass
        def reply(self,status,data):
            raw=json.dumps(data,allow_nan=False).encode()
            self.send_response(status)
            self.send_header("Content-Type","application/json")
            self.send_header("Cache-Control","no-store")
            self.send_header("Content-Length",str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)
        def do_GET(self):
            with LOCK:
                funcs={"/v1/state":run.state,"/v1/order":lambda:order_for(run.s["case"]) if run.s["case"] else {},
                       "/v1/events":run.events,"/v1/ebr":run.record,"/v1/health":lambda:dict(training=True,**run.s)}
                fn=funcs.get(self.path)
                result=fn() if fn else {"error":"unknown path"}
            self.reply(200 if fn else 404,result)
        def do_POST(self):
            if self.path!="/v1/dispatch":
                return self.reply(404,{"error":"unknown path"})
            try:
                n=int(self.headers.get("Content-Length","0"))
                if self.headers.get_content_type()!="application/json" or not 0<n<=2048:
                    raise ValueError
                data=json.loads(self.rfile.read(n))
                if not isinstance(data,dict) or set(data)!={"scenario"} or data["scenario"] not in CASES:
                    raise ValueError
            except (ValueError,TypeError):
                return self.reply(400,{"error":"send JSON with only scenario B00 through B11"})
            with LOCK:
                status=run.dispatch(data["scenario"])
                result=order_for(run.s["case"])
            self.reply(status,dict(active=result,conflict=status==409))
    srv=ThreadingHTTPServer(("127.0.0.1",port),Handler)
    threading.Thread(target=srv.serve_forever,daemon=True).start()
    return srv


def require(condition,label):
    if not condition:
        raise RuntimeError(label)


def check():
    ids={p["id"] for p in POINTS}
    require(len(ids)==len(POINTS)==len({p["node"] for p in POINTS})==64,"contract uniqueness")
    for c in CASES:
        run=Run()
        require(run.dispatch(c)==201 and run.dispatch(c)==200,"dispatch")
        for tick in range(211):
            x=run.state()
            require(x["Sim.Tick"]==tick and set(x)==ids,"frame keys")
            for point in POINTS:
                v=x[point["id"]]
                require(type(v)=={"Int32":int,"Boolean":bool,"String":str,"Double":float}[point["type"]],point["id"])
            require(x["Pack.Processed"]==x["Pack.Accepted"]+x["Pack.Rejected"],"item count")
            require(x["Material.TotalIssued"]==sum(x[k] for k in ("Blend.Load","Pack.Buffer","Quality.Loss","Quality.Credited")),"ledger")
            if c in ("B06","B11") and tick==165-1:
                require(x["Batch.Done"]==(c=="B06") and x["MES.QueueDepth"]>0 and not x["MES.SentComplete"],"sync gap")
            if c=="B04" and tick==79:
                require(x["Batch.Held"] and x["Pack.Processed"]==25,"hold")
            if c=="B05" and tick==90:
                require(not x["Pack.InspectionValid"] and x["Pack.Processed"]==45,"inspection hold")
            run.step()
        doc=run.record()
        events=doc["events"]
        require(len(events)==len({m["id"] for m in events})==run.s["seq"],"event uniqueness")
        require([m["sequence"] for m in events]==list(range(1,len(events)+1)),"event order")
        serials=[m["data"]["serial"] for m in events if m["kind"]=="ITEM"]
        require(len(serials)==len(set(serials))==doc["received_items"],"serials")
        require(x["MES.QueueDepth"]==0,"drain")
        if c in ("B01","B02","B03"):
            require(doc["received_items"]==0 and not doc["report"] and x["Material.TotalIssued"]==0,"precheck")
        elif c=="B09":
            require(doc["received_items"]==30 and not doc["report"] and x["Pack.Buffer"]==700,"abort")
        else:
            require(doc["received_items"]==100 and doc["accepted"]==(88 if c=="B10" else 96),"final totals")
            require(doc["report"]["accepted"]==doc["accepted"] and x["MES.SentComplete"],"report")
        require(x["MES.DuplicateReceipts"]==int(c in ("B07","B11")),"duplicates")
        if c=="B08":
            require(x["Quality.Difference"]==5 and not x["Quality.Reconciled"],"difference")
        run.close()
    with tempfile.TemporaryDirectory() as td:
        for c,stop in [("B07",70),("B11",175)]:
            db=str(Path(td)/(c+".db"))
            run=Run(db)
            run.dispatch(c)
            for _ in range(stop):
                run.step()
            require(run.state()["MES.QueueDepth"]>0,"restart fixture")
            run.close()
            run=Run(db)
            for _ in range(210-stop):
                run.step()
            require(run.record()["received_items"]==100 and run.state()["MES.DuplicateReceipts"]==1 and run.s["ack"]==run.s["seq"],"restart")
            run.close()
    run=Run()
    srv=api(run,0)
    base="http://127.0.0.1:"+str(srv.server_address[1])
    try:
        for c,expected in (("B99",400),("B00",201),("B00",200),("B11",409)):
            req=Request(base+"/v1/dispatch",data=json.dumps({"scenario":c}).encode(),headers={"Content-Type":"application/json"})
            try:
                with urlopen(req,timeout=3) as response:
                    code=response.status
            except HTTPError as exc:
                code=exc.code
            require(code==expected,"HTTP dispatch")
        for _ in range(155):
            run.step()
        for route in ("order","state","events","ebr","health"):
            with urlopen(base+"/v1/"+route,timeout=3) as response:
                payload=json.load(response)
                if route=="ebr":
                    require(payload["accepted"]==96,"HTTP EBR")
    finally:
        srv.shutdown()
        srv.server_close()
        run.close()
    print("PASS | 12 x 211 frames | 64 types | ledger | event replay | 2 restart cases | local MES HTTP")


async def opc(run,test=False,rate=1.0):
    from asyncua import Server,Client,ua
    from asyncua.ua.uaerrors import UaStatusCodeError
    server=Server()
    await server.init()
    server.set_endpoint(URL)
    server.set_server_name("Luma training | loopback")
    server.set_security_policy([ua.SecurityPolicyType.NoSecurity])
    server.set_identity_tokens([ua.AnonymousIdentityToken])
    ns=await server.register_namespace(SPEC["opcua"]["uri"])
    root=await server.nodes.objects.add_folder(ua.NodeId(7000,ns),ua.QualifiedName("Luma",ns))
    with LOCK:
        first=run.state()
    nodes={}
    groups={}
    for point in POINTS:
        key=point["id"]
        group,name=key.split(".")
        if group not in groups:
            groups[group]=await root.add_folder(ua.NodeId(7100+len(groups),ns),ua.QualifiedName(group,ns))
        typ=getattr(ua.VariantType,point["type"])
        node=await groups[group].add_variable(ua.NodeId(point["node"],ns),ua.QualifiedName(name,ns),ua.Variant(first[key],typ))
        await node.set_read_only()
        nodes[key]=(node,typ)
    async def update(x):
        serial=x["Sim.Sequence"]
        node,typ=nodes["Sim.Sequence"]
        await node.write_value(ua.Variant(serial-1,typ))
        for key,(n,ty) in nodes.items():
            if key!="Sim.Sequence":
                await n.write_value(ua.Variant(x[key],ty))
        await node.write_value(ua.Variant(serial,typ))
    async with server:
        print("OPC UA training only",URL,"namespace index",ns,flush=True)
        if test:
            async with Client(URL) as client:
                idx=await client.get_namespace_index(SPEC["opcua"]["uri"])
                remotes=[client.get_node(ua.NodeId(p["node"],idx)) for p in POINTS]
                for offset in [0,72,110]:
                    for _ in range(offset):
                        run.step()
                    x=run.state()
                    await update(x)
                    vals=await client.read_values(remotes)
                    require(vals==[x[p["id"]] for p in POINTS],"OPC values")
                try:
                    await remotes[0].write_value(ua.Variant(0,ua.VariantType.Int32))
                except UaStatusCodeError as ex:
                    require(ex.code in [ua.StatusCodes.BadUserAccessDenied,ua.StatusCodes.BadNotWritable],"write rejection status")
                else:
                    raise RuntimeError("unexpected write")
                print("PASS | OPC UA loopback | namespace lookup, 64 nodes read on 3 frames, write rejected")
            return
        deadline=time.monotonic()
        while True:
            deadline+=1/rate
            await asyncio.sleep(max(0,deadline-time.monotonic()))
            with LOCK:
                run.step()
                x=run.state()
            await update(x)


async def serve(run,args):
    if not args.manual:
        if run.dispatch(args.case)==409:
            raise ValueError("Database belongs to a different scenario. Use the matching case or a fresh path.")
    srv=api(run)
    print("Training REST",SPEC["mes"]["base"],"case",run.s["case"] or "waiting for POST /v1/dispatch",flush=True)
    try:
        while run.s["t"]<0:
            await asyncio.sleep(.1)
        if args.serve:
            await opc(run,rate=args.speed)
        else:
            while True:
                await asyncio.sleep(1/args.speed)
                with LOCK:
                    run.step()
    finally:
        srv.shutdown()
        srv.server_close()


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("case",nargs="?",choices=CASES,default="B00")
    g=p.add_mutually_exclusive_group(required=True)
    for opt in ("check","check-opc","trace","record","serve","rest"):
        g.add_argument("--"+opt,action="store_true")
    p.add_argument("--manual",action="store_true",help="Wait for a preset order from the local MES API")
    p.add_argument("--speed",type=int,choices=(1,2,5,10),default=1)
    p.add_argument("--db",help="Single-run SQLite file for --serve or --rest. Default is in memory.")
    args=p.parse_args()
    if (args.manual or args.db) and not (args.serve or args.rest):
        p.error("--db and --manual apply only to --serve or --rest")
    if args.check:
        check()
    else:
        run=Run(args.db or ":memory:")
        try:
            if args.serve or args.rest:
                asyncio.run(serve(run,args))
            elif args.check_opc:
                run.dispatch("B11")
                asyncio.run(opc(run,test=True))
            else:
                run.dispatch(args.case)
                for _ in range(211):
                    if args.trace:
                        print(json.dumps(run.state()))
                    run.step()
                if args.record:
                    print(json.dumps(run.record(),indent=2))
        except KeyboardInterrupt:
            pass
        finally:
            run.close()
