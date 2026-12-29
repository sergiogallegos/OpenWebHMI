import { useState, useEffect } from "react";
import spec from "../../../../examples/projects/luma-batch/Luma_Batch.json";
import {
  Station,
  History,
  exportEvidence,
  useAge,
  type Display,
} from "../kits/Station";
import type { Frame } from "./replay";
import { readRecord, watermark, type Receipt, type RecordFile } from "./mes";

interface Training {
  id: string;
  run: string;
  frames: Frame[];
  normal: Frame;
  record: RecordFile;
  speed: number;
  rate: (n: number) => void;
  paused: boolean;
  pause: (b: boolean) => void;
  start: (id: string, t: number) => void;
  step: (n: number) => void;
}
const heartbeat = { opc: "luma/Sim_Sequence" };
const binding = (id: string) => "luma/" + id.replaceAll(".", "_");

function useReceiver(enabled: boolean) {
  const [current, set] = useState<Receipt>();
  useEffect(() => {
    if (!enabled) return;
    let stopped = false,
      busy = false,
      prior: Receipt | undefined;
    async function poll() {
      if (busy) return;
      busy = true;
      try {
        prior = await readRecord(prior);
        if (!stopped) set(prior);
      } catch {
        if (!stopped) set(undefined);
      } finally {
        busy = false;
      }
    }
    void poll();
    const timer = setInterval(poll, 1000);
    return () => {
      stopped = true;
      clearInterval(timer);
    };
  }, [enabled]);
  return current;
}

export function Batch({
  training,
  ...display
}: Display & { training?: Training }) {
  const [page, navigate] = useState("Desk"),
    [filter, find] = useState(""),
    [rejects, limit] = useState(false);
  const [seen, confirmIncident] = useState<{
    run: string;
    times: Record<string, number>;
  }>();
  const [attempt, simulate] = useState<{ run: string; scenario: string }>();
  const [role, choose] = useState("Training operator"),
    [ack, mark] = useState("");
  const receipt = useReceiver(!training);
  const record = training ? training.record : receipt?.record;
  const order = record?.order;
  const age = useAge(
    display.boundValues,
    heartbeat,
    !training && !!display.connected,
  )("opc");
  const sample = (key: string) => display.boundValues[binding(key)];
  const raw = (key: string) => {
    const point = sample(key);
    return display.connected && point?.quality === "good"
      ? point.value.value
      : undefined;
  };
  const coherent =
    Number(raw("Sim.Sequence")) === 2 * Number(raw("Sim.Tick")) + 2;
  const valid =
    !!training ||
    (coherent && (age.status === "GOOD" || raw("Sim.Tick") === 210));
  const boundValues = { ...display.boundValues };
  if (!valid)
    for (const [key, point] of Object.entries(boundValues)) {
      if (point?.quality === "good")
        boundValues[key] = {
          ...point,
          quality: age.status === "STALE" ? "stale" : "bad",
        };
    }
  const get = (key: string) => (valid ? raw(key) : undefined);
  const show = (key: string) => String(get(key) ?? "—");
  const count = (key: string) => Number(get(key));
  const pending = count("MES.QueueDepth"),
    processed = count("Pack.Processed");
  const tick = count("Sim.Tick");
  const generated = count("MES.LastAck") + pending;
  const matches = order?.batch_id === get("Order.Batch") && !!order;
  const operator = training && role === "Training operator";
  const events = record?.events ?? [];
  const list = events.filter(
    (event) =>
      (page === "Record" || event.kind === "ITEM") &&
      (page !== "Genealogy" || !rejects || event.data.result === "REJECT") &&
      (page === "Packaging" ||
        (filter.startsWith("tick=")
          ? event.tick === Number(filter.slice(5))
          : JSON.stringify(event)
              .toLowerCase()
              .includes(filter.toLowerCase()))),
  );
  const tile = (label: string, value: string, warning = false) => (
    <div key={label} className={"tile" + (warning ? " fault" : "")}>
      <small>{label}</small>
      <h2>{value}</h2>
    </div>
  );
  const rows = (keys: string[]) => (
    <div className="grid">{keys.map((key) => tile(key, show(key)))}</div>
  );
  const history = training && (
    <History
      frames={training.frames.map((frame, time) => ({
        time,
        values: Object.fromEntries(
          Object.entries(frame).filter(([, v]) => typeof v !== "string"),
        ) as Record<string, boolean | number>,
        invalid: [],
      }))}
      pens={
        page === "Desk"
          ? ["MES.QueueDepth"]
          : [
              "MES.QueueDepth",
              "MES.Received",
              "Pack.Processed",
              "Batch.Held",
              "Sim.Sequence",
            ]
      }
      source={() => "opc"}
      unit={() => ""}
      markers={events.filter((e) => e.kind === "PHASE").map((e) => e.tick)}
    />
  );
  const selectLot = (lot: string) => {
    find(lot);
    limit(false);
    navigate("Genealogy");
  };
  const sum = (keys: string[]) => keys.reduce((n, key) => n + count(key), 0);
  const credits = sum([
    "Blend.Load",
    "Pack.Buffer",
    "Quality.Credited",
    "Quality.Loss",
  ]);
  const checked = sum(["Pack.Accepted", "Pack.Rejected"]);
  const exceptions = events.filter((e) =>
    ["STATE", "QUALITY", "LOT_CHECK", "BALANCE", "REPORT"].includes(e.kind),
  );
  const incident = training?.run + "-" + exceptions.at(-1)?.id;
  return (
    <Station
      preview={!!training}
      display={{ ...display, boundValues }}
      brand="Luma Batch"
      page={page}
      navigate={navigate}
      mode={watermark}
      status={
        <>
          <b>
            {show("Order.Batch")} · {show("Sim.Tick")} s
          </b>
          <span>
            {training
              ? "Local replay"
              : valid
                ? "OPC UA · Good"
                : "OPC UA · " + (coherent ? age.status : "Incomplete")}{" "}
            /{" "}
            {training
              ? "MES fixture"
              : record
                ? "REST connected"
                : "REST unavailable"}
          </span>
          {training && (
            <select
              aria-label="Preview role"
              value={role}
              onChange={(e) => choose(e.target.value)}
            >
              {["Observer", "Training operator", "Reviewer"].map((v) => (
                <option key={v} value={v}>
                  {v} · preview
                </option>
              ))}
            </select>
          )}
        </>
      }
      footer={
        training
          ? "Local playback · " + training.run
          : "Read-only · Independent OPC UA samples and MES receipts"
      }
    >
      {!valid && (
        <b className="fault">
          Equipment samples unavailable or out of sequence. Check diagnostics.
        </b>
      )}
      {!matches && (
        <b className="fault">
          No confirmed batch match. Treat the two sources separately.
        </b>
      )}
      <div className="grid">
        {tile("01   Execution", show("Batch.State"), !!get("Batch.Held"))}
        {tile(
          "02   MES delivery",
          record ? events.length + " received" : "Unknown",
        )}
        {tile(
          "03   Outbox",
          Number.isFinite(pending) ? pending + " pending" : "Unknown",
          pending > 0,
        )}
        {tile(
          "04   Quality review",
          show("Quality.Status"),
          get("Quality.ReviewRequired") === true,
        )}
      </div>
      {training && (
        <div className="actions">
          <b>
            {training.id} ·{" "}
            {training.paused || tick === 210 ? "Paused" : training.speed + "×"}
          </b>
          {operator && (
            <>
              <button
                className="primary"
                onClick={() => training.pause(!training.paused)}
              >
                {training.paused ? "Play" : "Pause"}
              </button>
              <button onClick={() => training.step(1)}>+1 s</button>
              <button onClick={() => training.start("B11", 165)}>
                Investigate B11
              </button>
              {training.id === "B11" && tick < 188 && (
                <button onClick={() => training.step(188 - tick)}>
                  Drain to 188 s
                </button>
              )}
              <button onClick={() => navigate("Diagnostics")}>Scenarios</button>
            </>
          )}
        </div>
      )}
      {(page === "Desk" || page === "Recipe") && (
        <div className="panel">
          <div className="spread">
            <h2>
              {spec.recipe.procedure} · {spec.recipe.id} / r
              {spec.recipe.revision}
            </h2>
            <b>
              {show("Batch.Operation")} {show("Batch.Reason")}
            </b>
          </div>
          <div className="actions">
            {spec.recipe.phases.map((phase, i) => (
              <button
                key={phase.name}
                aria-pressed={phase.name === get("Batch.Phase")}
                onClick={() => navigate("Recipe")}
              >
                {phase.name}
                <small>
                  {phase.start} – {spec.recipe.phases[i + 1]?.start ?? "end"} s
                </small>
              </button>
            ))}
          </div>
          {page === "Recipe" && (
            <>
              <b>
                Logical clock {show("Batch.LogicalTime")} s · order revision{" "}
                {order?.revision ?? "—"} · elapsed {show("Sim.Tick")} s
                {training && (
                  <>
                    {" "}
                    · held{" "}
                    {
                      training.frames
                        .slice(0, -1)
                        .filter((frame) => frame["Batch.Held"]).length
                    }{" "}
                    s
                  </>
                )}
              </b>
              {spec.recipe.phases.map((phase) => (
                <p key={phase.name}>
                  {phase.unit} / {phase.unit_procedure} → {phase.operation} →{" "}
                  {phase.name}
                </p>
              ))}
            </>
          )}
          {rows(["Pack.Processed", "Pack.Accepted", "Pack.Rejected"])}
        </div>
      )}
      {(page === "Order" || page === "Materials") && (
        <div className="panel">
          <h2>
            {order?.order_id ?? "No MES order"} · {order?.product} /{" "}
            {order?.recipe} r{order?.revision} · {order?.planned} planned
          </h2>
          {training && page === "Order" && (
            <details>
              <summary>Dispatch replay · local training only</summary>
              <p>
                The fixture stores one scenario per run. Compare the response to
                an identical or conflicting request without sending a command.
              </p>
              <div className="actions">
                {[training.id, training.id === "B11" ? "B00" : "B11"].map(
                  (scenario) => (
                    <button
                      key={scenario}
                      disabled={!operator}
                      onClick={() => simulate({ run: training.run, scenario })}
                    >
                      Repeat with {scenario}
                    </button>
                  ),
                )}
                {attempt?.run === training.run && (
                  <b>
                    {attempt.scenario === training.id
                      ? "200 · Existing order retained"
                      : "409 · Conflicting request blocked"}
                  </b>
                )}
              </div>
            </details>
          )}
          {order &&
            Object.entries(order.lots).map(([name, lot]) => (
              <div className="spread" key={name}>
                <button onClick={() => selectLot(lot)}>
                  {name} · {lot}
                </button>
                <b className={lot !== get("Material." + name) ? "fault" : ""}>
                  Observed {show("Material." + name)}
                </b>
              </div>
            ))}
          {rows([
            "Checks.Clearance",
            "Checks.MaterialMatch",
            "Checks.RevisionMatch",
            "Material.TotalIssued",
          ])}
        </div>
      )}
      {page === "Blend" && (
        <div className="panel">
          <h2>Virtual credits · BLD01 → transfer → PKG01</h2>
          {rows([
            "Blend.Load",
            "Blend.TransferProof",
            "Blend.TransferTotal",
            "Pack.Buffer",
          ])}
        </div>
      )}
      {["Packaging", "Genealogy", "Record"].includes(page) && (
        <div className="panel">
          <div className="spread">
            <h2>
              {page === "Record"
                ? "Electronic batch record"
                : "Received cartons"}{" "}
              · {order?.batch_id ?? "—"}
            </h2>
            <b>
              {record
                ? record.received_items +
                  " items · " +
                  record.accepted +
                  " accepted · " +
                  record.rejected +
                  " rejected"
                : "No receiver evidence"}
            </b>
          </div>
          <p>
            Receiver through sequence {record ? events.length : "—"} ·{" "}
            {record?.delivery} ·{" "}
            {matches && Number.isFinite(processed)
              ? processed -
                record!.received_items +
                " inspected less received (independent samples)"
              : "Coverage unknown"}
          </p>
          <div className="actions">
            {page !== "Packaging" && (
              <input
                type="search"
                placeholder="Serial, case, lot or event"
                aria-label="Search evidence"
                value={filter}
                onChange={(e) => find(e.target.value)}
              />
            )}
            {page === "Genealogy" && (
              <button aria-pressed={rejects} onClick={() => limit(!rejects)}>
                Rejected only
              </button>
            )}
            <b>{list.length} matching</b>
            {page === "Record" && record && (
              <button
                onClick={() =>
                  exportEvidence("Luma-" + record.order.batch_id, {
                    watermark,
                    run: training?.run ?? receipt?.run,
                    record,
                  })
                }
              >
                Export received EBR
              </button>
            )}
          </div>
          <div
            style={{
              maxHeight: 390,
              overflow: "auto",
              overflowWrap: "anywhere",
            }}
          >
            {list.map((event) => (
              <details key={event.id}>
                <summary style={{ padding: 14, cursor: "pointer" }}>
                  #{event.sequence} · {event.tick} s / {event.kind}{" "}
                  {String(event.data.serial ?? "")}{" "}
                  {String(event.data.result ?? event.data.state ?? "")}
                </summary>
                <b>
                  {event.batch} / {event.order}
                </b>
                <p>{JSON.stringify(event.data)}</p>
              </details>
            ))}
          </div>
        </div>
      )}
      {page === "Balance" && (
        <div className="panel">
          <h2>Credit and item reconciliation</h2>
          <p>
            Processed {show("Pack.Processed")} / accepted + rejected{" "}
            {Number.isFinite(checked) ? checked : "—"} · yield{" "}
            {processed > 0 && Number.isFinite(checked)
              ? ((100 * count("Pack.Accepted")) / processed).toFixed(1) +
                "% of inspected"
              : "No denominator"}
          </p>
          <p>
            Issued {show("Material.TotalIssued")} / blend + buffer + credited +
            loss {Number.isFinite(credits) ? credits : "—"}
          </p>
          {rows([
            "Blend.Load",
            "Pack.Buffer",
            "Quality.Credited",
            "Quality.Loss",
          ])}
          <button onClick={() => navigate("Quality")}>
            Review exception evidence
          </button>
        </div>
      )}
      {page === "Quality" && (
        <div className="panel">
          <h2>
            {show("Batch.State")} · {show("Batch.Reason")}
          </h2>
          <p>
            Received state and review transitions ·{" "}
            {record?.delivery ?? "Unknown"}
          </p>
          {training && (
            <IncidentLog
              key={training.run}
              frames={training.frames}
              operator={!!operator}
              seen={seen?.run === training.run ? seen.times : {}}
              acknowledge={(key) =>
                confirmIncident({
                  run: training.run,
                  times: {
                    ...(seen?.run === training.run ? seen.times : {}),
                    [key]: tick,
                  },
                })
              }
              evidence={(tick) => {
                find("tick=" + tick);
                navigate("Record");
              }}
            />
          )}
          {exceptions.map((e) => (
            <p style={{ overflowWrap: "anywhere" }} key={e.id}>
              #{e.sequence} / {e.tick} s · {e.kind} {JSON.stringify(e.data)}
            </p>
          ))}
          {training && (
            <button
              disabled={role !== "Reviewer" || ack === incident}
              onClick={() => mark(incident)}
            >
              {ack === incident
                ? "Seen locally"
                : "Mark evidence seen · reviewer preview"}
            </button>
          )}
        </div>
      )}
      {page === "MES" && (
        <div className="panel">
          <h2>Outbox → receiver → acknowledgment</h2>
          <p>
            {Number.isFinite(generated) ? generated : "—"} generated ·{" "}
            {record ? events.length : "—"} received · {show("MES.LastAck")}{" "}
            acknowledged · {record?.delivery}
          </p>
          {rows([
            "MES.LinkUp",
            "MES.Retries",
            "MES.DuplicateReceipts",
            "MES.SentComplete",
          ])}
        </div>
      )}
      {page === "Diagnostics" && (
        <div className="panel">
          {training && (
            <div className="actions">
              <select
                disabled={!operator}
                aria-label="Scenario"
                value={training.id}
                onChange={(e) => training.start(e.target.value, 0)}
              >
                {spec.scenarios.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.id} · {s.title}
                  </option>
                ))}
              </select>
              <button
                disabled={!operator}
                onClick={() => training.start(training.id, 0)}
              >
                Reset
              </button>
              {[1, 2, 5, 10].map((n) => (
                <button
                  disabled={!operator}
                  key={n}
                  aria-pressed={training.speed === n}
                  onClick={() => training.rate(n)}
                >
                  {n}×
                </button>
              ))}
            </div>
          )}
          {training && (
            <>
              <h2>
                Same elapsed time · normal B00 → {training.id} · {tick} s
              </h2>
              <div className="grid">
                {[
                  "Batch.Phase",
                  "Batch.LogicalTime",
                  "Pack.Processed",
                  "MES.QueueDepth",
                  "MES.Received",
                  "Quality.Status",
                ].map((key) =>
                  tile(
                    key,
                    String(training.normal[key]) + " → " + show(key),
                    get(key) !== training.normal[key],
                  ),
                )}
              </div>
            </>
          )}
          <details>
            <summary>
              64 mapped nodes · namespace{" "}
              {training
                ? "offline"
                : (document
                    .querySelector("meta[name=namespace]")
                    ?.getAttribute("content") ?? "unknown")}
            </summary>
            {spec.points.map((p) => (
              <p key={p.id}>
                {p.node} · {p.id} / {p.type} ·{" "}
                {sample(p.id)?.quality ?? "absent"} · {show(p.id)} ·{" "}
                {sample(p.id)?.ts}
              </p>
            ))}
          </details>
        </div>
      )}
      {["Desk", "MES", "Diagnostics"].includes(page) && history}
    </Station>
  );
}
function IncidentLog({
  frames,
  operator,
  evidence,
  seen,
  acknowledge,
}: {
  frames: Frame[];
  operator: boolean;
  evidence: (tick: number) => void;
  seen: Record<string, number>;
  acknowledge: (key: string) => void;
}) {
  const rules: [string, string, (frame: Frame) => string][] = [
    [
      "Batch",
      "Execution blocked",
      (f) => (f["Batch.Reason"] ? String(f["Batch.Reason"]) : ""),
    ],
    ["MES", "Outbox delayed", (f) => (!f["MES.LinkUp"] ? "Link offline" : "")],
    [
      "Quality",
      "Exception",
      (f) =>
        f["Quality.Status"] === "EXCEPTION_REVIEW" ? "Review required" : "",
    ],
  ];
  return (
    <div className="stacked">
      {rules.map(([asset, label, reason]) => {
        const tick = frames.findIndex((frame) => !!reason(frame));
        if (tick < 0) return null;
        const cleared = frames.findIndex(
          (frame, time) => time > tick && !reason(frame),
        );
        return (
          <div className="tile" key={asset}>
            <b>
              {asset} / {label} · {reason(frames[tick])}
            </b>
            <p>
              Observed {tick} s ·{" "}
              {cleared < 0 ? "Active" : "Returned " + cleared + " s"} ·{" "}
              {seen[asset] === undefined
                ? "Unacknowledged"
                : "Acknowledged " + seen[asset] + " s"}
            </p>
            <div className="actions">
              <button
                disabled={!operator || seen[asset] !== undefined}
                onClick={() => acknowledge(asset)}
              >
                Acknowledge locally
              </button>
              <button onClick={() => evidence(tick)}>
                Received events at {tick} s
              </button>
            </div>
          </div>
        );
      })}
    </div>
  );
}
