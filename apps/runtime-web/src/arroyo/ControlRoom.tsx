import { useState, useRef, useEffect } from "react";
import {
  Station,
  History,
  exportEvidence,
  useAge,
  type Display,
} from "../kits/Station";
import {
  contract,
  decode,
  path,
  points,
  scenarios,
  stations,
  tags,
  valve,
  type Line,
  type Values,
} from "./model";

const signals = Object.fromEntries(
  stations.map((group) => [group, path("K6_" + group + "_Sequence")]),
);
const names = ["Juniper", "Cinder", "Lantern"];
const units = (key: string) => contract.get(key)?.unit ?? "";
const group = (key: string) => contract.get(key)?.source ?? "";
const defaultPens = ["ORG.Flow", "RCV.Meter.Rate", "Balance.Residual"];
interface Training {
  line: Line;
  start: (index: number, t?: number) => void;
  paused: boolean;
  pause: (flag: boolean) => void;
  refresh: () => void;
  speed: number;
  setSpeed: (speed: number) => void;
}
export function ControlRoom({
  training,
  ...display
}: Display & { training?: Training }) {
  const line = training?.line;
  const [page, show] = useState("Overview");
  const [asset, open] = useState("");
  const [filter, setFilter] = useState("Journal");
  const [pens, setPens] = useState(defaultPens);
  const [end, setEnd] = useState<number>();
  const [note, edit] = useState("");
  const [viewer, restrict] = useState(false);
  const [search, query] = useState("");
  const face = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (asset) face.current?.showModal();
    else face.current?.close();
  }, [asset]);
  function go(name: string) {
    open("");
    show(name);
    window.scrollTo(0, 0);
  }
  const age = useAge(
    display.boundValues,
    signals,
    !!display.connected && !line,
  );
  const values: Values = line?.values ?? {};
  const quality = (station: string) => {
    if (!line) return age(station);
    const seconds = Number(values["Health." + station + ".Age"]);
    return {
      age: seconds,
      status: !line.connected
        ? "NO DATA"
        : seconds > 0 && seconds < 3
          ? "AWAITING UPDATE"
          : line.quality(station),
    };
  };
  const boundValues = { ...display.boundValues };
  for (const point of tags) {
    const key = path(point.symbol!),
      sample = boundValues[key];
    if (!line)
      values[point.id] =
        sample?.quality === "good" &&
        display.connected &&
        typeof sample.value.value !== "string"
          ? sample.value.value
          : null;
  }
  for (const point of tags) {
    const key = path(point.symbol!),
      sample = boundValues[key];
    if (
      sample &&
      (quality(point.source).status !== "GOOD" ||
        (/\.TK\d+\.(Volume|Level)$/.test(point.id) &&
          values[point.id.split(".").slice(0, 2).join(".") + ".LevelValid"] !==
            true))
    )
      boundValues[key] = { ...sample, quality: "bad" };
  }
  const uncertain = stations.filter((s) => quality(s).status !== "GOOD");
  const issues =
    line?.incidents
      .filter((i) => i.end === undefined)
      .sort((a, b) => a.priority - b.priority) ?? [];
  const raw = (key: string) => decode(key, values[key]) + " " + units(key);
  function read(key: string) {
    if (!display.connected && contract.get(key)?.symbol) return "Unavailable";
    if (values[key] == null) return "Unavailable";
    const station = group(key);
    if (stations.includes(station) && quality(station).status !== "GOOD")
      return (
        "Last observed " +
        raw(key) +
        " · " +
        (quality(station).age ?? "—") +
        " s old"
      );
    if (
      /\.TK\d+\.(Volume|Level)$/.test(key) &&
      values[key.split(".").slice(0, 2).join(".") + ".LevelValid"] !== true
    )
      return "Uncertain";
    return raw(key);
  }
  const time = line?.t;
  const caption = training
    ? "OFFLINE · " +
      (training.paused ? "Paused" : training.speed + "×") +
      " · " +
      time +
      " s"
    : "GATEWAY · " +
      (display.connected ? "Connected" : "Disconnected") +
      " · " +
      new Date().toLocaleTimeString();
  const status = (
    <>
      <div>
        <b>Batch {read("Transfer.BatchId")}</b>
        <small>{caption}</small>
      </div>
      <b className={uncertain.length ? "fault" : ""}>
        {uncertain.length
          ? "▲ " + uncertain.map((s) => s + " " + quality(s).status).join(" / ")
          : "✓ Fresh sequences"}
      </b>
      <button onClick={() => go("Alarms")}>
        {issues[0]
          ? "P" + issues[0].priority + " · " + issues[0].asset
          : "Alarms"}{" "}
        →
      </button>
    </>
  );
  function trend(key: string, t?: number) {
    setEnd(t);
    setPens([...new Set([key, ...defaultPens])]);
    go("Trends");
  }
  const plot = (keys: string[], until?: number) =>
    line && (
      <History
        frames={line.history}
        source={group}
        unit={units}
        pens={keys}
        markers={line.incidents.map((a) => a.start)}
        end={until}
      />
    );
  const stationTile = (station: string, index: number) => (
    <button
      key={station}
      className={"tile " + (uncertain.includes(station) ? "uncertain" : "")}
      onClick={() => go(["Origin", "Booster", "Receipt"][index])}
    >
      <b>
        {station} · {names[index]} ↗
      </b>
      <strong>{read(station + ".Flow")}</strong>
      <span>
        {read(station + (index === 2 ? ".InletPressure" : ".OutletPressure"))}
      </span>
      <small>
        {quality(station).status} · {quality(station).age ?? "—"} s old
      </small>
    </button>
  );
  const profileKeys = [
    "ORG.OutletPressure",
    "SEG01.MidPressure",
    "BST.InletPressure",
    "BST.OutletPressure",
    "SEG02.MidPressure",
    "RCV.InletPressure",
  ];
  const profile = (
    <div className="panel">
      <div className="spread">
        <b>Pressure by location · psig</b>
        <span>
          Δ1 {read("Profile.S1.PressureDrop")} · Δ2{" "}
          {read("Profile.S2.PressureDrop")}
        </span>
      </div>
      <div className="profile">
        <svg
          viewBox="0 0 600 110"
          preserveAspectRatio="none"
          aria-label="Pressure profile with gaps"
        >
          {profileKeys.map((key, index) => {
            const prior = profileKeys[index - 1];
            if (uncertain.includes(group(key)) || values[key] == null)
              return null;
            const x = 50 + 100 * index,
              y = 104 - Number(values[key]) / 4;
            return (
              <g key={key} fill="#36586c">
                {prior &&
                  values[prior] != null &&
                  !uncertain.includes(group(prior)) && (
                    <line
                      x1={x - 100}
                      x2={x}
                      y1={104 - Number(values[prior]) / 4}
                      y2={y}
                      stroke="#36586c"
                      strokeWidth="2"
                    />
                  )}
                <circle cx={x} cy={y} r="4" />
              </g>
            );
          })}
        </svg>
        {["ORG out", "Mid 1", "BST in", "BST out", "Mid 2", "RCV in"].map(
          (label, i) => (
            <span key={label}>
              {label}
              <br />
              <b>
                {uncertain.includes(group(profileKeys[i]))
                  ? "—"
                  : decode(profileKeys[i], values[profileKeys[i]])}
              </b>
            </span>
          ),
        )}
      </div>
    </div>
  );
  const journal = line && (
    <div className="panel">
      <h2>Observed events · simulated seconds</h2>
      <div className="journal">
        {line.events.map((e) => (
          <div key={e.index}>
            {e.at} s · {e.asset} · {e.text}
          </div>
        ))}
      </div>
    </div>
  );
  const station = ["Origin", "Booster", "Receipt"].indexOf(page);
  const stationId = stations[station];
  const tiles = (keys: string[]) => (
    <div className="grid">
      {keys.map((key) => (
        <button key={key} className="tile" onClick={() => open(key)}>
          <b>{key} ↗</b>
          <strong>
            {key.includes("XV")
              ? uncertain.includes(key.split(".")[0])
                ? "No data"
                : valve(values, key)
              : read(
                  key +
                    (key.includes("Meter")
                      ? ".Total"
                      : key.includes("TK")
                        ? ".Volume"
                        : key.includes(".P0")
                          ? ".Power"
                          : ".Flow"),
                )}
          </strong>
          {key.includes(".P0") && (
            <small>
              Request {read(key + ".RunRequest")} · Proof{" "}
              {read(key + ".RunProof")}
            </small>
          )}
          {key.includes("TK") && (
            <>
              <progress
                max="100"
                value={
                  values[key + ".LevelValid"] &&
                  !uncertain.includes(group(key + ".Level"))
                    ? Number(values[key + ".Level"])
                    : undefined
                }
              />
              <small>
                Free{" "}
                {values[key + ".LevelValid"] &&
                !uncertain.includes(group(key + ".Level"))
                  ? Number(values[key + ".Capacity"]) -
                    Number(values[key + ".Volume"]) +
                    " bbl"
                  : "—"}{" "}
                · {read(key + ".ProductCode")} · selected{" "}
                {read(key + ".Selected")}
              </small>
            </>
          )}
        </button>
      ))}
    </div>
  );
  const evidence = line && (
    <button
      onClick={() =>
        exportEvidence("Arroyo-" + line.run, {
          mode: "TRAINING • SYNTHETIC DATA · OFFLINE",
          model: 1,
          run: line.run,
          scenario: scenarios[line.index].id,
          seconds: [0, line.t],
          units: Object.fromEntries(points.map((p) => [p.id, p.unit])),
          incidents: line.incidents,
          events: line.events,
          frames: line.history,
        })
      }
    >
      Export evidence ↓
    </button>
  );
  const start = training && (
    <div className="actions">
      <button
        disabled={viewer}
        onClick={() => training.pause(!training.paused)}
      >
        {training.paused ? "Resume" : "Pause"}
      </button>
      <button
        disabled={viewer}
        onClick={() => {
          training.pause(true);
          training.line.advance();
          training.refresh();
        }}
      >
        +1 s
      </button>
      <button
        disabled={viewer}
        onClick={() => {
          training.pause(true);
          training.line.advance(10);
          training.refresh();
        }}
      >
        +10 s
      </button>
      <select
        aria-label="Playback speed"
        disabled={viewer}
        value={training.speed}
        onChange={(e) => training.setSpeed(+e.target.value)}
      >
        {[1, 5, 20, 60].map((n) => (
          <option key={n} value={n}>
            {n}×
          </option>
        ))}
      </select>
    </div>
  );
  return (
    <Station
      preview={!!training}
      display={{ ...display, boundValues }}
      brand="Arroyo Link"
      mode="TRAINING • SYNTHETIC DATA"
      status={status}
      page={page}
      navigate={go}
      footer="Refined products · psig gauge pressure · psi differential · hatch means uncertain · synthetic only"
    >
      <div className="spread">
        <h2>{page === "Overview" ? "Pipeline control center" : page}</h2>
        {page !== "Overview" && (
          <button onClick={() => go("Overview")}>← Overview</button>
        )}
        {page === "Overview" && (
          <button onClick={() => go("Shift")}>Shift &amp; training →</button>
        )}
      </div>
      {page === "Overview" && (
        <>
          <div className="grid">
            {[
              "Summary.ServiceCode",
              "ORG.Flow",
              "RCV.Meter.Rate",
              "Transfer.InletTotal",
              "Balance.Coverage",
            ].map((key) => (
              <div className="tile" key={key}>
                <small>{key}</small>
                <strong>{read(key)}</strong>
              </div>
            ))}
          </div>
          <div className="responsibility">
            <div className="stacked">
              <div className="line">
                {stationTile("ORG", 0)}
                <div className="pipe">
                  SEG 01 →<br />
                  {read("SEG01.Inventory")}
                </div>
                {stationTile("BST", 1)}
                <div className="pipe">
                  SEG 02 →<br />
                  {read("SEG02.Inventory")}
                </div>
                {stationTile("RCV", 2)}
              </div>
              {profile}
            </div>
            <div className="panel">
              <h2>First observation</h2>
              <p>
                {line
                  ? line.events[0]
                    ? line.events[0].at +
                      " s · " +
                      line.events[0].asset +
                      " · " +
                      line.events[0].text
                    : "No events yet"
                  : "See gateway journal and station age"}
              </p>
              {issues.map((a) => (
                <button
                  key={a.asset + a.id}
                  className="fault"
                  onClick={() => open(a.asset)}
                >
                  ▲ P{a.priority} · {a.asset} · {a.start} s
                </button>
              ))}
              <button onClick={() => go("Balance")}>Volume evidence →</button>
              <button onClick={() => go("Diagnostics")}>
                Source diagnostics →
              </button>
            </div>
          </div>
          {plot(defaultPens)}
        </>
      )}
      {page === "Profile" && profile}
      {station >= 0 && (
        <>
          <div className="panel">
            <h2>
              {names[station]} · {quality(stationId).status} ·{" "}
              {quality(stationId).age ?? "—"} s old
            </h2>
            <p>
              Sequence {read(stationId + ".Sequence")} ·{" "}
              {line ? "Source second" : "Gateway observation sequence"} ·{" "}
              {read(stationId + ".Flow")}
            </p>
            {tiles([
              stationId,
              stationId + ".XV01",
              stationId + ".XV02",
              ...(station !== 2
                ? [stationId + ".P01", stationId + ".P02"]
                : []),
              ...(station !== 1 ? [stationId + ".Meter"] : []),
            ])}
            {station === 2 && (
              <>
                <p>
                  Tank TK01 {read("RCV.TK01.Volume")} · meter{" "}
                  {read("RCV.Meter.Total")} · density{" "}
                  {read("RCV.Density.Reading")}
                </p>
                <button onClick={() => trend("RCV.Meter.Total")}>
                  Receipt trend →
                </button>
              </>
            )}
          </div>
        </>
      )}
      {page === "Inventory" &&
        tiles(["ORG.TK01", "ORG.TK02", "RCV.TK01", "RCV.TK02"])}
      {page === "Batch" && (
        <div className="panel">
          <h2>Injection · {read("Transfer.Phase")}</h2>
          {["Batch.Percent", "Batch.Front"].map((key) => (
            <div key={key}>
              {key === "Batch.Percent"
                ? "Injected"
                : "Estimated front · volume coordinate"}{" "}
              · {read(key)}
              <progress
                max="100"
                value={values[key] == null ? undefined : Number(values[key])}
              />
            </div>
          ))}
          <p>
            {read("Batch.Remaining")} remaining · ETA {read("Batch.Eta")} ·
            arrival unverified
          </p>
        </div>
      )}
      {page === "Balance" && (
        <>
          <div className="panel">
            <h2>
              60 s volume analysis ·{" "}
              {line?.reason ?? "Coherent interval unavailable"}
            </h2>
            <div className="grid">
              {[
                "Inlet",
                "Outlet",
                "InventoryChange",
                "Residual",
                "Coverage",
              ].map((key) => (
                <div key={key} className="tile">
                  {key}
                  <strong>{read("Balance." + key)}</strong>
                </div>
              ))}
            </div>
            <p>
              Inlet − outlet − inventory change. Positive residual is
              unexplained volume. Compare tank gain and meter epochs before
              drawing conclusions.
            </p>
            <p>
              Power {read("Summary.Power")} · specific energy{" "}
              {read("Summary.SpecificEnergy")}
            </p>
          </div>
          {plot([
            "ORG.Meter.Total",
            "RCV.Meter.Total",
            "SEG02.Inventory",
            "Balance.Residual",
          ])}
        </>
      )}
      {page === "Alarms" && line && (
        <div className="panel">
          <div className="actions">
            {["Active", "Acknowledged", "Returned", "Journal"].map((name) => (
              <button
                key={name}
                aria-pressed={filter === name}
                onClick={() => setFilter(name)}
              >
                {name}
              </button>
            ))}
          </div>
          {line.incidents
            .filter(
              (a) =>
                filter === "Journal" ||
                (filter === "Active"
                  ? a.end === undefined
                  : filter === "Returned"
                    ? a.end !== undefined
                    : a.ack !== undefined),
            )
            .map((a) => (
              <div className="panel" key={a.id + a.asset + a.start}>
                <b>
                  P{a.priority} · {a.asset} · {a.id} · {a.start} s ·{" "}
                  {a.end === undefined ? "Active" : "Returned " + a.end + " s"}
                </b>
                <p>
                  {a.hint} · {(a.end ?? line.t) - a.start} s elapsed
                </p>
                <div className="actions">
                  <button onClick={() => open(a.asset)}>
                    Inspect {a.asset}
                  </button>
                  <button
                    onClick={() =>
                      trend(
                        a.asset === "Balance"
                          ? "Balance.Residual"
                          : a.asset.includes("XV")
                            ? a.asset + ".OpenProof"
                            : a.asset.includes("TK")
                              ? a.asset + ".LevelValid"
                              : a.asset === "gateway"
                                ? "ORG.Sequence"
                                : a.asset + ".Sequence",
                        a.start,
                      )
                    }
                  >
                    Prior trend
                  </button>
                  <button
                    disabled={viewer || a.ack !== undefined}
                    onClick={() => {
                      line.acknowledge(a, !viewer);
                      training?.refresh();
                    }}
                  >
                    {a.ack === undefined
                      ? "Acknowledge"
                      : "Ack " + a.ack + " s"}
                  </button>
                </div>
              </div>
            ))}
          {journal}
        </div>
      )}
      {page === "Trends" && line && (
        <>
          <div className="actions">
            {pens.map((key) => (
              <button
                key={key}
                onClick={() => setPens(pens.filter((k) => k !== key))}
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
              <option disabled value="">
                Add pen
              </option>
              {points
                .filter((p) => !pens.includes(p.id))
                .map((p) => (
                  <option key={p.id}>{p.id}</option>
                ))}
            </select>
            <button onClick={() => setEnd(undefined)}>Follow live</button>
            {evidence}
          </div>
          {plot(pens, end)}
          {journal}
        </>
      )}
      {page === "Diagnostics" && (
        <div className="panel">
          <h2>
            Transport · {display.connected ? "Connected" : "Disconnected"}
          </h2>
          <p>
            Observed sequence age is independent of transport quality.{" "}
            {line
              ? "One simulated second per sample."
              : "Gateway timestamps only. Reconnect count unavailable."}
          </p>
          <input
            type="search"
            aria-label="Find point"
            placeholder="Filter symbols and points"
            value={search}
            onChange={(e) => query(e.target.value)}
          />
          <div className="journal">
            {points
              .filter((p) =>
                (p.id + " " + (p.symbol ?? ""))
                  .toLowerCase()
                  .includes(search.toLowerCase()),
              )
              .map((p) => (
                <div key={p.id}>
                  {p.id} · {read(p.id)} ·{" "}
                  {p.symbol
                    ? p.symbol +
                      " · raw " +
                      (display.boundValues[path(p.symbol)]?.quality ??
                        "missing") +
                      " · " +
                      quality(p.source).status
                    : "local"}
                </div>
              ))}
          </div>
        </div>
      )}
      {page === "Shift" && training && line && (
        <>
          <div className="panel">
            <div className="spread">
              <h2>Instructor · preview only</h2>
              <button aria-pressed={viewer} onClick={() => restrict(!viewer)}>
                {viewer ? "Viewer preview" : "Operator preview"}
              </button>
            </div>
            <button
              disabled={viewer}
              className="primary"
              onClick={() => training.start(1, 25)}
            >
              Investigate frozen receipt
            </button>
            <div className="grid">
              {scenarios.map((scenario, index) => (
                <button
                  key={scenario.id}
                  disabled={viewer}
                  aria-pressed={index === line.index}
                  onClick={() => training.start(index)}
                >
                  {scenario.id} · {scenario.title}
                </button>
              ))}
            </div>
            <div className="actions">
              {start}
              <button
                disabled={viewer}
                onClick={() => training.start(line.index)}
              >
                Replay
              </button>
              <button disabled={viewer} onClick={() => training.start(0)}>
                Reset
              </button>
            </div>
            <p>
              Run {line.run} · {issues.length} open · {read("Summary.Unacked")}{" "}
              unacknowledged
            </p>
            <textarea
              disabled={viewer}
              aria-label="Shift handover"
              value={note}
              onChange={(e) => edit(e.target.value)}
            />
            <div className="actions">
              <button
                disabled={viewer || !note.trim()}
                onClick={() => {
                  line.log("Handover", note);
                  edit("");
                  training.refresh();
                }}
              >
                Record note
              </button>
              {evidence}
            </div>
          </div>
          {journal}
        </>
      )}
      {!line && (
        <small>
          Read-only gateway · individual reads, no atomic scan guarantee.
          Preview calculations and instructor actions unavailable.
        </small>
      )}
      <dialog aria-label="Equipment" ref={face} onCancel={() => open("")}>
        <div className="spread">
          <h2>{asset}</h2>
          <button onClick={() => open("")}>Close ×</button>
        </div>
        <p>TRAINING • SYNTHETIC DATA · {caption}</p>
        <div className="grid">
          {points
            .filter(
              (p) =>
                p.id.startsWith(asset + ".") &&
                p.id.split(".").length === asset.split(".").length + 1,
            )
            .map((p) => (
              <button className="tile" key={p.id} onClick={() => trend(p.id)}>
                {p.label}
                <b>{read(p.id)}</b>
                <small>
                  {p.source} ·{" "}
                  {stations.includes(p.source)
                    ? quality(p.source).status +
                      " · " +
                      (quality(p.source).age ?? "—") +
                      " s old"
                    : "calculated"}
                </small>
              </button>
            ))}
        </div>
        <button onClick={() => go("Alarms")}>Alarm context →</button>
      </dialog>
    </Station>
  );
}
