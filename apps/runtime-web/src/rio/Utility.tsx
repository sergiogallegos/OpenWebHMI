import { useEffect, useState, useRef } from "react";
import {
  Station,
  History,
  exportEvidence,
  type Display,
  type HistoryFrame,
} from "../kits/Station";
import {
  Water,
  binding,
  snapshot,
  map,
  groups,
  points,
  remote,
  quality,
  scenarios,
  alarms,
  unit,
  group,
} from "./model";
import "./utility.css";
interface Training {
  plant: Water;
  id: string;
  paused: boolean;
  pause: (value: boolean) => void;
  speed: number;
  rate: (n: number) => void;
  start: (id: string, t: number) => void;
  step: (seconds: number) => void;
  update: () => void;
}
const preset = [
  "WetWell.Discharge",
  "Headworks.Inflow",
  "Lift02.Request",
  "Lift02.RunProof",
  "WetWell.Volume",
  "Equalization.Volume",
];
const tanks: Record<string, [string, string[]]> = {
  Reservoir: ["Reservoir.Inflow", ["Reservoir.Demand", "Reservoir.WashDraw"]],
  WetWell: ["WetWell.Inflow", ["WetWell.Discharge"]],
  Equalization: ["Headworks.Inflow", ["Equalization.Outflow"]],
};
function format(value: unknown) {
  return value == null
    ? "Unavailable"
    : typeof value === "boolean"
      ? value
        ? "Yes"
        : "No"
      : Number(Number(value).toFixed(4)).toLocaleString("en-US", {
          maximumFractionDigits: 4,
        });
}
export function Utility({
  training,
  ...display
}: Display & { training?: Training }) {
  const [live] = useState(() => new Water());
  const plant = training?.plant ?? live;
  const [page, show] = useState("Desk");
  const [selected, select] = useState("");
  const [pens, setPens] = useState(preset);
  const [filter, setFilter] = useState("All");
  const [query, search] = useState("");
  const [note, edit] = useState("");
  const [viewer, restrict] = useState(false);
  const [compare, save] = useState<{ id: string; history: HistoryFrame[] }>();
  const [, draw] = useState(0);
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (selected) dialog.current?.showModal();
    else dialog.current?.close();
  }, [selected]);
  const started = useRef(performance.now());
  const received = useRef(0);
  useEffect(() => {
    if (training) return;
    const scan = display.connected ? snapshot(display.boundValues) : undefined;
    const now = performance.now();
    if (scan && scan.stamp > live.receipt) {
      live.ingest(
        scan.values,
        Math.round((now - started.current) / 1000),
        scan.stamp,
      );
      received.current = now;
      draw((n) => n + 1);
    } else if (
      !display.connected ||
      Object.values(display.boundValues).some(
        (sample) => sample?.quality === "bad",
      )
    ) {
      live.lost();
      draw((n) => n + 1);
    }
  }, [display.boundValues, display.connected, training, live]);
  useEffect(() => {
    if (training) return;
    const timer = setInterval(() => {
      if (
        performance.now() - received.current > 3000 &&
        Object.keys(live.values).length
      ) {
        live.lost();
        draw((n) => n + 1);
      }
    }, 500);
    return () => clearInterval(timer);
  }, [training, live]);
  const values = plant.values,
    t = plant.t;
  const active = plant.incidents.filter((a) => a.end === undefined);
  const age = (name: string) => values["Health." + name + ".Age"];
  const state = (name: string) =>
    quality[Number(values["Health." + name + ".QualityCode"])] ?? "Unavailable";
  const read = (key: string) => {
    const value = values[key];
    if (value == null && plant.raw[key] != null && Number(age(group(key))) > 0)
      return (
        "Last " +
        format(plant.raw[key]) +
        " " +
        unit(key) +
        " · " +
        age(group(key)) +
        " s old"
      );
    return value == null ? "Unavailable" : format(value) + " " + unit(key);
  };
  const mode = training
    ? "OFFLINE · " +
      training.id +
      " · " +
      (t === 180 ? "End" : training.paused ? "Paused" : training.speed + "×")
    : "MODBUS TCP · " + (display.connected ? "Connected" : "Disconnected");
  const status = (
    <>
      <b>
        {mode} · {t < 0 ? "Waiting" : t + " s"}
      </b>
      <div className="actions">
        {groups.map((name) => (
          <small key={name} className={state(name) === "Fresh" ? "" : "fault"}>
            {name} · {state(name)} {age(name) ?? "—"} s
          </small>
        ))}
      </div>
      <button
        className={active.length ? "fault" : ""}
        onClick={() => go("Alarms")}
      >
        {active.length} open
      </button>
    </>
  );
  function go(name: string) {
    select("");
    show(name);
    window.scrollTo(0, 0);
  }
  function trend(key: string) {
    setPens([...new Set([key, ...preset])].slice(0, 6));
    go("History");
  }
  const series = (keys: string[], frames = plant.history) => (
    <History
      frames={frames}
      pens={keys}
      source={group}
      unit={unit}
      markers={plant.incidents.map((i) => i.start)}
    />
  );
  const tiles = (keys: string[]) => (
    <div className="grid">
      {keys.map((key) => (
        <button
          key={key}
          className={"tile " + (values[key] == null ? "uncertain" : "")}
          onClick={() => select(key.split(".")[0])}
        >
          <small>{key}</small>
          <strong>{read(key)}</strong>
          <small>
            {group(key)} ·{" "}
            {group(key) === "LOCAL" ? "Calculated" : state(group(key))}
          </small>
        </button>
      ))}
    </div>
  );
  const machines = (name: string) => (
    <div className="split">
      {["01", "02"].map((number) => {
        const key = name + number;
        return (
          <button key={key} className="tile" onClick={() => select(key)}>
            <b>
              {key} ·{" "}
              {values[key + ".RunProof"] == null
                ? "Unknown"
                : values[key + ".RunProof"]
                  ? "● Proven"
                  : "○ No proof"}
            </b>
            <span>
              Request {read(key + ".Request")} · proof {read(key + ".RunProof")}
            </span>
            <span>
              {read(key + ".Power")} · {read(key + ".Speed")}{" "}
              {name === "Lift" && " · " + read(key + ".Flow")}
            </span>
          </button>
        );
      })}
    </div>
  );
  function storage(name: string) {
    const [incoming, outgoing] = tanks[name];
    const volume = name + ".Volume",
      capacity = name + ".Capacity",
      level = name + ".Level";
    const valid = [volume, capacity, incoming, ...outgoing].every(
      (key) => values[key] != null,
    );
    const rate = valid
      ? Number(values[incoming]) -
        outgoing.reduce((sum, key) => sum + Number(values[key]), 0)
      : null;
    return (
      <button className="tank" onClick={() => select(name)}>
        <svg viewBox="0 0 88 100" aria-label={name + " fill"}>
          <path d="M8 4V96H80V4" fill="#eee" stroke="#415766" strokeWidth="3" />
          {valid && (
            <rect
              x="10"
              width="68"
              y={94 - Number(values[level]) * 0.88}
              height={Number(values[level]) * 0.88}
              fill="#7eafc8"
            />
          )}
          {[20, 40, 60, 80].map((y) => (
            <path key={y} d={"M10 " + y + "h10"} stroke="#415766" />
          ))}
        </svg>
        <div>
          <b>
            {name} · {read(level)}
          </b>
          <p>
            {read(volume)} / {read(capacity)}
          </p>
          <small>
            In {read(incoming)} · out {outgoing.map(read).join(" + ")}
          </small>
          <p>
            Net {format(rate)} L/s · {state(group(volume))}
          </p>
        </div>
      </button>
    );
  }
  function train(items: [string, string, string][]) {
    return (
      <div className="process">
        {items.map(([asset, key, label], index) => (
          <button
            key={asset}
            onClick={() => select(asset)}
            className={values[key] == null ? "uncertain" : ""}
          >
            <svg viewBox="0 0 96 52" aria-hidden="true">
              <path d="M0 26H96" stroke="currentColor" strokeWidth="2" />
              {asset.match(/Lift|Intake|Blower/) ? (
                <>
                  <circle
                    cx="48"
                    cy="26"
                    r="21"
                    fill="#f6f9fa"
                    stroke="currentColor"
                    strokeWidth="2"
                  />
                  <path
                    d="M34 11L68 26 34 41Z"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="2"
                  />
                </>
              ) : (
                <path
                  d="M22 7H74V39L48 48 22 39ZM24 24H72"
                  stroke="currentColor"
                  strokeWidth="2"
                  fill="#dfedf1"
                />
              )}
              {index < items.length - 1 &&
                values[key] != null &&
                typeof values[key] === "number" &&
                Number(values[key]) > 0 && (
                  <path
                    d="M86 21L94 26 86 31"
                    stroke="currentColor"
                    fill="none"
                  />
                )}
            </svg>
            <b>{label}</b>
            <small>{read(key)}</small>
          </button>
        ))}
      </div>
    );
  }
  const comparison = tiles([
    "WetWell.Discharge",
    "Headworks.Inflow",
    "Lift02.RunProof",
    "Equalization.Volume",
  ]);
  const controls = training && (
    <div className="actions">
      <button
        disabled={viewer}
        onClick={() => training.pause(!training.paused)}
      >
        {training.paused ? "Resume" : "Pause"}
      </button>
      {[1, 10].map((n) => (
        <button key={n} disabled={viewer} onClick={() => training.step(n)}>
          +{n} s
        </button>
      ))}
      <select
        disabled={viewer}
        aria-label="Playback rate"
        value={training.speed}
        onChange={(e) => training.rate(+e.target.value)}
      >
        {[1, 5, 10, 30].map((n) => (
          <option key={n} value={n}>
            {n}×
          </option>
        ))}
      </select>
      <button disabled={viewer} onClick={() => training.start(training.id, 0)}>
        Reset
      </button>
    </div>
  );
  const rawBindings = { ...display.boundValues };
  for (const point of remote) {
    const key = binding(point.id),
      sample = rawBindings[key];
    if (sample && values[point.id] == null)
      rawBindings[key] = { ...sample, quality: "bad" };
  }
  return (
    <Station
      preview={!!training}
      display={{ ...display, boundValues: rawBindings }}
      page={page}
      navigate={go}
      brand="Rio Claro"
      mode="TRAINING • SYNTHETIC DATA"
      status={status}
      footer="Separate facilities · circle = pump · vessel = process stage · hatch = unavailable · no water safety determination"
    >
      <div className="spread">
        <h2>{page === "Desk" ? "Municipal utility desk" : page}</h2>
        {controls}
        {page !== "Desk" && (
          <button onClick={() => go("Desk")}>← Utility desk</button>
        )}
      </div>
      {page === "Desk" && (
        <>
          <div className="responsibility">
            <div className="stacked">
              <div className="panel">
                <div className="spread">
                  <h2>Drinking water</h2>
                  <b>Analyzer valid · {read("Finished.AnalyzerValid")}</b>
                </div>
                {train([
                  ["Intake01", "Raw.Flow", "Intake"],
                  ["Clarifier", "Clarifier.SettledTurbidity", "Settling"],
                  ["FilterA", "KPI.FilteredFlow", "Filters A/B"],
                  ["Reservoir", "Reservoir.Volume", "Reservoir"],
                  ["Zone", "Zone.Flow", "Delivery"],
                ])}
                <div className="spread">
                  <b>Monitored {read("KPI.WaterPower")}</b>
                  <button onClick={() => go("Storage")}>Distribution →</button>
                </div>
              </div>
              <div className="panel">
                <h2>Wastewater · nonpotable reuse</h2>
                {train([
                  ["WetWell", "WetWell.Volume", "Wet well"],
                  ["Lift02", "WetWell.Discharge", "Lift"],
                  ["Headworks", "Headworks.Inflow", "Headworks"],
                  ["Aeration", "Aeration.DO", "Aeration"],
                  ["Effluent", "Effluent.Flow", "Effluent"],
                ])}
                <div className="spread">
                  <b>Monitored {read("KPI.WastePower")}</b>
                  <button onClick={() => go("Lift")}>Investigate lift →</button>
                </div>
              </div>
            </div>
            <div className="panel">
              <h2>First observation</h2>
              <p>
                {plant.events[0]
                  ? plant.events[0].t +
                    " s · " +
                    plant.events[0].key +
                    " · " +
                    plant.events[0].message
                  : "No transitions"}
              </p>
              {active.map((i) => (
                <button
                  className="fault"
                  key={i.key}
                  onClick={() => go("Alarms")}
                >
                  ▲ {i.key} · {i.code}
                </button>
              ))}
              <p>
                Measured storage · {read("Equalization.Volume")} in equalization
              </p>
              <button onClick={() => go("Training")}>
                Diagnostics &amp; cases →
              </button>
            </div>
          </div>
          {comparison}
        </>
      )}
      {page === "Intake" && (
        <div className="panel">
          {machines("Intake")}
          {train([
            ["Raw", "Raw.Flow", "Intake"],
            ["Clarifier", "Clarifier.MixProof", "Mixing"],
            ["Clarifier", "Clarifier.FlocProof", "Flocculation"],
            ["Clarifier", "Clarifier.SettledTurbidity", "Settling"],
          ])}
          {tiles([
            "Raw.PH",
            "Raw.Temperature",
            "Raw.Turbidity",
            "Clarifier.SludgeFlow",
          ])}
        </div>
      )}
      {page === "Filters" && (
        <div className="panel">
          {["FilterA", "FilterB"].map((name) => (
            <div key={name}>
              <h2>
                {name} · wash {read(name + ".WashActive")} · in service{" "}
                {read(name + ".InService")}
              </h2>
              {tiles(
                ["Flow", "HeadLoss", "Turbidity", "QualityValid"].map(
                  (field) => name + "." + field,
                ),
              )}
            </div>
          ))}
          {tiles([
            "Finished.Flow",
            "Finished.Turbidity",
            "Finished.DisinfectionIndicated",
          ])}
          {series(["FilterA.Flow", "FilterB.Flow", "Finished.Flow"])}
        </div>
      )}
      {page === "Storage" && (
        <div className="panel">
          {storage("Reservoir")}
          {machines("HighLift")}
          {tiles([
            "Reservoir.WashDraw",
            "Zone.Pressure",
            "Zone.ReferencePressure",
            "KPI.PressureDifference",
          ])}
          {series([
            "Reservoir.Volume",
            "Zone.Pressure",
            "Zone.ReferencePressure",
          ])}
        </div>
      )}
      {page === "Lift" && (
        <div className="panel">
          {comparison}
          {storage("WetWell")}
          {machines("Lift")}
          <p>
            Float indication · {read("WetWell.FloatIndication")} · Independent
            downstream flow cannot prove a particular motor is running.
          </p>
          {series(preset.slice(0, 4))}
        </div>
      )}
      {page === "Headworks" && (
        <div className="panel">
          {train([
            ["Headworks", "Headworks.ScreenProof", "Screen"],
            ["Headworks", "Headworks.GritProof", "Grit"],
            ["Equalization", "Equalization.Outflow", "Equalization"],
            ["Primary", "Primary.Blanket", "Primary settling"],
          ])}
          {storage("Equalization")}
          {series([
            "Headworks.Inflow",
            "Equalization.Outflow",
            "Equalization.Volume",
          ])}
        </div>
      )}
      {page === "Aeration" && (
        <div className="panel">
          {machines("Blower")}
          {tiles([
            "Aeration.DO",
            "Aeration.ProbeValid",
            "Aeration.AirFlow",
            "Aeration.Temperature",
          ])}
          {series(["Blower01.Power", "Aeration.AirFlow", "Aeration.DO"])}
        </div>
      )}
      {page === "Reuse" && (
        <div className="panel">
          {train([
            ["Secondary", "Secondary.Blanket", "Settling"],
            ["Effluent", "Effluent.DisinfectionIndicated", "Disinfection"],
            ["Reuse", "Reuse.Flow", "Reuse"],
          ])}
          <div className="pipe">
            ↩ Internal return to aeration · {read("Secondary.ReturnFlow")}
            　│　Solids branch ↓ {read("Secondary.SolidsBranch")}
          </div>
          {tiles([
            "Effluent.Flow",
            "Reuse.Flow",
            "Reuse.OtherOutflow",
            "Reuse.MeterValid",
          ])}
          {series(["Secondary.Blanket", "Effluent.Flow"])}
        </div>
      )}
      {page === "Energy" && (
        <div className="panel">
          <h2>Monitored loads · {t} s</h2>
          <p>
            Excludes unmetered utility loads. Gaps invalidate through-period
            totals. Storage differences use the first valid reading.
          </p>
          {plant.incomplete.size > 0 && (
            <p className="fault">
              Incomplete ·{" "}
              {Array.from(plant.incomplete)
                .map(
                  (key) =>
                    key +
                    " partial " +
                    format(plant.partial[key]) +
                    " " +
                    unit("KPI." + key),
                )
                .join(" · ")}
            </p>
          )}
          {tiles(
            points.filter((p) => p.id.startsWith("KPI.")).map((p) => p.id),
          )}
        </div>
      )}
      {page === "Alarms" && (
        <div className="panel">
          <div className="actions">
            {["All", "Active", "Unacknowledged", "Returned"].map((name) => (
              <button
                key={name}
                aria-pressed={filter === name}
                onClick={() => setFilter(name)}
              >
                {name}
              </button>
            ))}
          </div>
          <p>
            Local observation log · {active.length} open · gateway validity
            journal below in connected mode
          </p>
          {plant.incidents
            .filter(
              (i) =>
                filter === "All" ||
                (filter === "Active"
                  ? i.end === undefined
                  : filter === "Returned"
                    ? i.end !== undefined
                    : i.ack === undefined),
            )
            .map((i) => (
              <div className="panel" key={i.key + i.start}>
                <b>
                  {i.priority} · {i.key} · {i.start} s · age {i.age} s ·{" "}
                  {i.end === undefined ? "Active" : "Returned " + i.end + " s"}
                </b>
                <p>
                  {alarms.find((a) => a.code === i.code)?.condition} ·{" "}
                  {alarms.find((a) => a.code === i.code)?.returns}
                </p>
                <div className="actions">
                  <button onClick={() => trend(i.key)}>Trend</button>
                  <button
                    disabled={!training || viewer || i.ack !== undefined}
                    onClick={() => {
                      plant.ack(i, !!training && !viewer);
                      training?.update();
                    }}
                  >
                    {i.ack !== undefined
                      ? "Ack " + i.ack + " s"
                      : "Acknowledge"}
                  </button>
                </div>
              </div>
            ))}
          <div className="journal">
            {plant.events.map((event, index) => (
              <div key={index}>
                {event.t} s · {event.key} · {event.message}
              </div>
            ))}
          </div>
          <textarea
            aria-label="Shift note"
            disabled={!training || viewer}
            value={note}
            onChange={(e) => edit(e.target.value)}
          />
          <div className="actions">
            <button
              disabled={!training || viewer || !note.trim()}
              onClick={() => {
                plant.log("Shift", note);
                edit("");
              }}
            >
              Record note
            </button>
            <button
              onClick={() =>
                exportEvidence("Rio-" + plant.run, {
                  mode: "TRAINING • SYNTHETIC DATA " + mode,
                  run: plant.run,
                  time: t,
                  incidents: plant.incidents,
                  events: plant.events,
                  incomplete: Array.from(plant.incomplete),
                })
              }
            >
              Export shift ↓
            </button>
          </div>
        </div>
      )}
      {page === "History" && (
        <>
          <div className="actions">
            {pens.map((key) => (
              <button
                key={key}
                onClick={() => setPens(pens.filter((item) => item !== key))}
              >
                {key} ×
              </button>
            ))}
            <select
              aria-label="Add pen"
              value=""
              disabled={pens.length >= 6}
              onChange={(e) => setPens([...pens, e.target.value])}
            >
              <option value="" disabled>
                Add pen
              </option>
              {points
                .filter((p) => !pens.includes(p.id))
                .map((p) => (
                  <option key={p.id}>{p.id}</option>
                ))}
            </select>
            {training && (
              <button
                onClick={() =>
                  save({ id: training.id, history: [...plant.history] })
                }
              >
                Pin for comparison
              </button>
            )}
            <button
              onClick={() => {
                const contents = [
                  [
                    "TRAINING • SYNTHETIC DATA",
                    "mode",
                    "time_s",
                    ...pens.map((key) => key + " " + unit(key)),
                  ],
                  ...plant.history.map((f) => [
                    plant.run,
                    mode,
                    f.time,
                    ...pens.map((key) => f.values[key]),
                  ]),
                ]
                  .map((row) => row.join(","))
                  .join("\n");
                const url = URL.createObjectURL(
                  new Blob([contents], { type: "text/csv" }),
                );
                const link = document.createElement("a");
                link.href = url;
                link.download = "Rio-" + plant.run + ".csv";
                link.click();
                URL.revokeObjectURL(url);
              }}
            >
              CSV ↓
            </button>
          </div>
          {series(pens)}
          {compare && (
            <>
              <h2>Pinned · {compare.id}</h2>
              {series(pens, compare.history)}
            </>
          )}
          <p>
            Local session history · 1,801 samples. Gateway Trend below uses
            unscaled raw registers.
          </p>
        </>
      )}
      {page === "Training" && (
        <div className="panel">
          {training && (
            <>
              <div className="spread">
                <h2>Offline instructor · playback ends at 180 s</h2>
                <button onClick={() => restrict(!viewer)}>
                  {viewer ? "Viewer preview" : "Operator preview"}
                </button>
              </div>
              <div className="grid">
                {scenarios.map((s) => (
                  <button
                    key={s.id}
                    disabled={viewer}
                    aria-pressed={training.id === s.id}
                    onClick={() => {
                      training.start(s.id, 0);
                      edit("");
                    }}
                  >
                    {s.id} · {s.title}
                  </button>
                ))}
              </div>
              <button
                disabled={viewer}
                onClick={() => training.start("W11", 50)}
              >
                Investigate W11 at 50 s
              </button>
            </>
          )}
          <p>
            139 register words · 23 local results · receipt {plant.receipt} ms ·{" "}
            {mode}
          </p>
          <input
            type="search"
            aria-label="Point search"
            value={query}
            onChange={(e) => search(e.target.value)}
          />
          <div className="journal">
            {points
              .filter((p) => p.id.toLowerCase().includes(query.toLowerCase()))
              .map((p) => (
                <div key={p.id}>
                  {p.group} · {p.id} · {read(p.id)}{" "}
                  {p.divisor && (
                    <small>
                      {p.word} · raw{" "}
                      {format(display.boundValues[binding(p.id)]?.value.value)}{" "}
                      ÷ {p.divisor} · {state(p.group)}
                    </small>
                  )}
                </div>
              ))}
          </div>
        </div>
      )}
      <dialog
        ref={dialog}
        aria-label="Instrument faceplate"
        onCancel={() => select("")}
      >
        <div className="spread">
          <h2>{selected}</h2>
          <button onClick={() => select("")}>Close ×</button>
        </div>
        <p>
          TRAINING • SYNTHETIC DATA · {mode} · {t} s
        </p>
        <div className="grid">
          {points
            .filter((p) => p.id.startsWith(selected + "."))
            .map((p) => (
              <button className="tile" key={p.id} onClick={() => trend(p.id)}>
                <small>{p.id}</small>
                <b>{read(p.id)}</b>
                <small>
                  {p.group} · {age(p.group) ?? "—"} s · trend →
                </small>
              </button>
            ))}
        </div>
      </dialog>
    </Station>
  );
}
