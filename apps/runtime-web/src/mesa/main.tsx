import { createRoot } from "react-dom/client";
import { useEffect, useRef, useState } from "react";
import tokens from "../../../../packages/component-library/src/station-tokens.json";
import {
  Plant,
  catalog,
  halls,
  nominal,
  points,
  pumps,
  racks,
  scenarios,
} from "./model";
import { Trend, clock, format } from "./Trend";
import { Instruments } from "./Instruments";
import "./mesa.css";
import { DemoHome } from "../kits/DemoHome";

const pages = [
  "Overview",
  "Cooling",
  "Halls",
  "Power",
  "Events",
  "Trends",
  "System",
];
const icons = [
  "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
  "M12 2C10 6 5 10 5 15a7 7 0 0 0 14 0c0-5-5-9-7-13ZM9 15q0 3 3 3",
  "M3 3h18v8H3zM3 13h18v8H3zM6 7h3M6 17h3",
  "M14 2 4 14h7l-1 8 10-13h-7z",
  "M12 3 2 21h20ZM12 9v5m0 2v2",
  "M3 3v18h18M5 15l5-6 4 4 7-9",
  "M2 4h20v16H2zM5 12h3l2-5 4 10 2-5h3",
];
const preset = [
  "FWS.P01.Trip",
  "FWS.P03.RunRequest",
  "FWS.P03.RunProof",
  "FWS.Flow",
  "FWS.DeltaP",
];
const modes = ["Facility", "CDU", "Air"];
const suffix = (key: string) => key.split(".").at(-1)!;
const asset = (key: string) => key.slice(0, key.lastIndexOf("."));
const issue = (text: string) => <strong className="issue">▲ {text}</strong>;
const symbol = (kind: string) => (
  <svg className="symbol" viewBox="0 0 44 44" aria-hidden="true">
    <circle cx="22" cy="22" r="17" />
    {kind === "pump" ? (
      <path d="M10 10L38 22 10 34Z" />
    ) : (
      <path d="M22 22Q5 23 12 12T22 22Q24 5 34 13T22 22Q39 24 31 34T22 22Q20 39 10 31T22 22Z" />
    )}
  </svg>
);
function download(name: string, data: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(
    new Blob([data], { type: "text/plain;charset=utf-8" }),
  );
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}
function Dashboard() {
  const [plant, setPlant] = useState(() => new Plant());
  const [paused, pause] = useState(false);
  const [, refresh] = useState(0);
  const update = () => refresh((value) => value + 1);
  const [page, setPage] = useState("Overview");
  const [hall, setHall] = useState("H01");
  const [detail, setDetail] = useState("Facility");
  const [layer, setLayer] = useState("Inlet");
  const [selected, select] = useState("");
  const dialog = useRef<HTMLDialogElement>(null);
  const [role, setRole] = useState("Operator");
  const [query, search] = useState("");
  const [notes, note] = useState("");
  const [filter, setFilter] = useState("All");
  const [priority, setPriority] = useState("All");
  const [since, setSince] = useState(0);
  const [pens, setPens] = useState(preset);
  const [range, setRange] = useState(60);
  const [end, setEnd] = useState<number>();
  const [compare, toggle] = useState(false);
  const [energyRange, setEnergyRange] = useState(60);
  const [speed, setSpeed] = useState(1);
  const viewer = role === "Viewer";
  const v = plant.values,
    time = plant.time;
  useEffect(() => {
    if (paused) return;
    let last = performance.now();
    const timer = window.setInterval(() => {
      const steps = Math.floor(((performance.now() - last) * speed) / 1000);
      if (steps > 0) {
        plant.advance(steps);
        last += (steps * 1000) / speed;
        update();
      }
    }, 200);
    return () => clearInterval(timer);
  }, [plant, paused, speed]);
  useEffect(() => {
    const pop = () => {
      setPage(location.hash.slice(1) || "Overview");
      select("");
    };
    window.addEventListener("popstate", pop);
    return () => window.removeEventListener("popstate", pop);
  }, []);
  useEffect(() => {
    if (selected) dialog.current?.showModal();
    else dialog.current?.close();
  }, [selected]);
  function go(name: string) {
    if (page !== name) history.pushState(null, "", "#" + name);
    setPage(name);
    select("");
    window.scrollTo(0, 0);
  }
  function start(index: number, jump = 0) {
    if (viewer) return;
    const next = new Plant(index);
    next.advance(jump);
    setPlant(next);
    pause(false);
    setEnd(undefined);
    note("");
    search("");
    setSince(0);
    setFilter("All");
    setPriority("All");
  }
  function trend(key: string, second?: number) {
    setPens(
      catalog.get(key)?.kind === "enum"
        ? preset
        : [key, ...preset.filter((p) => p !== key)],
    );
    setEnd(second);
    setRange(60);
    go("Trends");
  }
  function read(key: string) {
    const sample = plant.samples[key];
    if (!sample) return "Unavailable";
    const unit = catalog.get(key)?.unit.replace("degC", "°C") ?? "";
    return (
      format(sample.value) +
      " " +
      unit +
      (sample.quality === "Good"
        ? ""
        : " · " + sample.quality + " · " + (time - sample.sourceTime) + "s old")
    );
  }
  const spare = v["Site.PumpReserve"] === "N_PLUS_1";
  const flowOK = plant.number("FWS.Flow") >= 0.9 * nominal;
  const service =
    flowOK && !plant.unmetPower && plant.number("Site.CoolingMargin") >= 0;
  const quality =
    ["Bad", "Stale", "Uncertain"].find((q) =>
      Object.values(plant.samples).some((s) => s.quality === q),
    ) ?? "Good";
  const active = plant.alarms.filter((a) => a.end === undefined);
  const first = plant.first;
  const fields = (prefix: string) =>
    points.filter((p) => asset(p.key) === prefix);
  const metrics = (prefix: string) => (
    <div className="fields">
      {fields(prefix).map((p) => {
        const s = plant.samples[p.key];
        return (
          <button
            key={p.key}
            className={s.quality !== "Good" ? "unknown" : ""}
            onClick={() => trend(p.key)}
          >
            <span>{suffix(p.key)}</span>
            <b>{read(p.key)}</b>
            <small>
              {s.source} · {clock(s.sourceTime)} · {s.quality}
            </small>
          </button>
        );
      })}
    </div>
  );
  const selector = (
    <div className="row">
      {halls.map((id) => (
        <button key={id} aria-pressed={id === hall} onClick={() => setHall(id)}>
          {id}
        </button>
      ))}
    </div>
  );
  const pumpRow = (
    <div className="branches">
      {pumps.map((name) => {
        const key = "FWS." + name;
        const state = v[key + ".Trip"]
          ? "Tripped"
          : v[key + ".Maintenance"]
            ? "Maintenance"
            : v[key + ".RunProof"]
              ? "Running"
              : !v[key + ".Available"]
                ? "Unavailable"
                : v[key + ".RunRequest"]
                  ? "Requested"
                  : "Standby";
        return (
          <button
            key={name}
            className={"pump " + (!v[key + ".Available"] ? "fault" : "")}
            onClick={() => select(key)}
          >
            {symbol("pump")}
            <span>
              <b>
                {name} · {state}
              </b>
              <small>
                {read(key + ".Flow")} · {read(key + ".Speed")}
              </small>
            </span>
          </button>
        );
      })}
    </div>
  );
  const hallRow = (
    <div className="pair">
      {halls.map((id) => (
        <button
          key={id}
          className="hall"
          onClick={() => {
            setHall(id);
            go("Halls");
          }}
        >
          <span>
            <b>{id} · Data hall</b>
            <small>
              {read(id + ".ItPower")} · {read(id + ".HottestInlet")} max
            </small>
          </span>
          <span className="mini">
            {racks.map((rack) => (
              <i
                key={rack}
                className={v[id + "." + rack + ".Leak"] ? "fault" : ""}
              />
            ))}
          </span>
          {v[id + ".Telemetry"] !== "GOOD" && issue(read(id + ".Telemetry"))}
          {racks.some((r) => v[id + "." + r + ".Leak"]) && issue("Leak")}
        </button>
      ))}
    </div>
  );
  const feeds = (
    <div className="pair">
      {["A", "B"].map((id) => (
        <button
          key={id}
          onClick={() => select("Power." + id)}
          className={!v["Power." + id + ".PathAvailable"] ? "fault" : ""}
        >
          <b>Path {id}</b> · {read("Power." + id + ".Source")} → UPS →{" "}
          <b>{read("Power." + id + ".PduOutput")}</b>
        </button>
      ))}
    </div>
  );
  const overview = () => (
    <>
      <div className="kpis">
        {[
          [
            "IT load",
            (plant.number("Site.ItPower") / 1000).toFixed(3) + " MW",
            "Site",
          ],
          [
            "Facility",
            (plant.number("Site.FacilityPower") / 1000).toFixed(3) + " MW",
            "Meters",
          ],
          [
            "Hottest inlet",
            read("Site.HottestInlet"),
            String(v["Site.WorstRack"]),
          ],
          ["Thermal margin", read("Site.CoolingMargin"), "FWS"],
          ["Worst quality", quality, "Comms.CDU"],
        ].map(([title, value, key]) => (
          <button key={title} onClick={() => select(key)}>
            <small>{title}</small>
            <strong>{value}</strong>
          </button>
        ))}
      </div>
      <div className="overview">
        <section>
          <div className="between">
            <h2>Facility distribution</h2>
            <span>Dry bulb · {read("Weather.DryBulb")}</span>
          </div>
          {feeds}
          <div className="pipe">↓ Dual feeds · 16 rack loads ↓</div>
          {hallRow}
          <div className="pipe">
            ↑ Shared facility water · {read("FWS.Supply")} supply ↑
          </div>
          {pumpRow}
          <div className="between">
            <b>
              {read("FWS.Flow")} · {read("FWS.DeltaP")}
            </b>
            <button onClick={() => go("Cooling")}>Water schematic →</button>
          </div>
        </section>
        <section className="incident">
          <h2>Incident watch</h2>
          <div className="summary">
            {service ? (
              <b className="good">✓ Serving load</b>
            ) : (
              issue("Service at risk")
            )}
            {spare ? (
              <b className="good">✓ One spare</b>
            ) : (
              issue("Reserve lost · zero spare")
            )}
          </div>
          <small>FIRST OBSERVED · SIMULATED</small>
          <h3>
            {first
              ? clock(first.time) + " · " + first.key
              : "No events this run"}
          </h3>
          <p>
            {first
              ? format(first.previous) + " → " + format(first.value)
              : "Can cooling survive a pump trip? Follow request, proof and recovery."}
          </p>
          {active.slice(0, 2).map((a) => (
            <button
              key={a.label}
              className="fault"
              onClick={() => select(asset(a.key))}
            >
              P{a.priority} · {a.label} →
            </button>
          ))}
          {!plant.scenario ? (
            <button
              className="primary"
              disabled={viewer}
              onClick={() => start(1, 10)}
            >
              ▶ Pump failover
            </button>
          ) : (
            <button className="primary" onClick={() => go("Events")}>
              Incident timeline →
            </button>
          )}
        </section>
      </div>
      <div className="pair">
        {[
          ["Thermal", "FWS.Supply", "FWS.Return"],
          ["Electrical", "Site.ItPower", "Site.FacilityPower"],
        ].map(([name, ...keys]) => (
          <section key={name}>
            <div className="between">
              <h2>{name}</h2>
              <small>10 min · simulation</small>
            </div>
            <Trend plant={plant} pens={keys} seconds={600} compact />
          </section>
        ))}
      </div>
    </>
  );
  const cooling = () => (
    <>
      <section>
        <div className="between">
          <div className="row">
            {modes.map((name) => (
              <button
                key={name}
                aria-pressed={detail === name}
                onClick={() => setDetail(name)}
              >
                {name}
              </button>
            ))}
          </div>
          {detail !== "Facility" && selector}
        </div>
        {detail === "Facility" ? (
          <>
            <h2>Closed facility water loop</h2>
            <div className="pipe warm">
              ↑ Return header · {read("FWS.Return")} · rejected{" "}
              {read("FWS.RejectedHeat")} ↑
            </div>
            <div className="branches">
              {["DC01", "DC02", "DC03"].map((id) => (
                <button
                  key={id}
                  className="pump"
                  onClick={() => select("FWS." + id)}
                >
                  {symbol("fan")}
                  <span>
                    <b>
                      {id} · {read("FWS." + id + ".FanSpeed")}
                    </b>
                    <small>{read("FWS." + id + ".Heat")} rejected</small>
                  </span>
                </button>
              ))}
            </div>
            <div className="pipe">
              ↓ Supply header · {read("FWS.Supply")} · target{" "}
              {read("FWS.TempSet")} ↓
            </div>
            {pumpRow}
            <div className="pipe">
              ↓ {read("FWS.Flow")} · {read("FWS.DeltaP")} /{" "}
              {read("FWS.DeltaPSet")} requested ↓
            </div>
            <div className="pair">
              {halls.map((id) => (
                <button
                  key={id}
                  onClick={() => {
                    setHall(id);
                    setDetail("CDU");
                  }}
                >
                  {id} → CDU · {read(id + ".CDU.FwsFlow")} + air coil ↗
                </button>
              ))}
            </div>
            <div className="pipe warm">
              ↩ Return to dry coolers · outdoor {read("Weather.DryBulb")}
            </div>
            <h3>
              Available {read("FWS.AvailableCapacity")} · margin{" "}
              {read("Site.CoolingMargin")} · unmet {format(plant.unmetHeat)} kW
            </h3>
            {metrics("FWS")}
          </>
        ) : detail === "CDU" ? (
          <>
            <h2>{hall} · Coolant distribution unit</h2>
            <div className="pair">
              <div className="pipe">
                FWS → {read(hall + ".CDU.FwsIn")} ⇢ HX →{" "}
                {read(hall + ".CDU.FwsOut")}
              </div>
              <div className="pipe warm">
                TCS → {read(hall + ".CDU.TcsReturn")} ⇢ HX →{" "}
                {read(hall + ".CDU.TcsSupply")}
              </div>
            </div>
            <p>
              Plate exchanger · isolated circuits · approach{" "}
              {v[hall + ".Telemetry"] === "GOOD"
                ? format(
                    plant.number(hall + ".CDU.TcsSupply") -
                      plant.number(hall + ".CDU.FwsIn"),
                  ) + " K"
                : "unavailable"}
            </p>
            {metrics(hall + ".CDU")}
          </>
        ) : (
          <>
            <h2>{hall} · Recirculating air</h2>
            <div className="pipe">
              Coil → fan wall → {read(hall + ".Air.Supply")} → racks ·{" "}
              {read(hall + ".ItPower")} → {read(hall + ".Air.Return")} ↩
            </div>
            <p>Hottest inlet {read(hall + ".HottestInlet")}</p>
            {metrics(hall + ".Air")}
            <Trend
              plant={plant}
              pens={[hall + ".ItPower", hall + ".HottestInlet"]}
              seconds={600}
            />
          </>
        )}
      </section>
    </>
  );
  const hallPage = () => (
    <section>
      <div className="between">
        {selector}
        <div className="row">
          {["Inlet", "ItPower", "CoolantFlow", "Quality"].map((name) => (
            <button
              key={name}
              aria-pressed={layer === name}
              onClick={() => setLayer(name)}
            >
              {name}
            </button>
          ))}
        </div>
      </div>
      <h2>
        {hall} · {read(hall + ".ItPower")} · {read(hall + ".HottestInlet")} peak
      </h2>
      <div className="pipe warm">Hot aisle · exhaust ↑</div>
      {[0, 4].map((offset) => (
        <div key={offset}>
          <div className="racks">
            {racks.slice(offset, offset + 4).map((id) => {
              const key = hall + "." + id;
              const signal =
                key + "." + (layer === "Quality" ? "Inlet" : layer);
              const sample = plant.samples[signal];
              return (
                <button
                  key={id}
                  className={
                    sample.quality !== "Good"
                      ? "unknown"
                      : v[key + ".Leak"] || plant.number(key + ".Inlet") > 29
                        ? "fault"
                        : ""
                  }
                  style={
                    layer === "Inlet" &&
                    sample.quality === "Good" &&
                    !v[key + ".Leak"] &&
                    Number(sample.value) <= 29
                      ? {
                          backgroundColor:
                            "hsl(201 43% " +
                            (98 -
                              Math.min(
                                24,
                                Math.max(0, Number(sample.value) - 22) * 3,
                              )) +
                            "%)",
                        }
                      : {}
                  }
                  onClick={() => select(key)}
                >
                  <small>
                    {key} · {sample.quality}
                  </small>
                  <strong>
                    {layer === "Quality" ? sample.quality : read(signal)}
                  </strong>
                  {v[key + ".Leak"] && issue("Leak")}
                </button>
              );
            })}
          </div>
          <div className={"pipe " + (offset ? "warm" : "")}>
            {offset ? "Hot aisle · exhaust ↓" : "Cold aisle · ↑ supply ↓"}
          </div>
        </div>
      ))}
      <p>
        Inlet shading 22–29 °C · hatch indicates degraded data · select any rack
        to inspect both feeds.
      </p>
      <div className="row">
        {["CDU", "Air"].map((name) => (
          <button
            key={name}
            onClick={() => {
              setDetail(name);
              go("Cooling");
            }}
          >
            {hall} {name} →
          </button>
        ))}
      </div>
    </section>
  );
  const power = () => (
    <>
      <section>
        <h2>Electrical paths · read only</h2>
        {feeds}
        <div className="pair">
          {["A", "B"].map((id) => {
            const key = "Power." + id;
            return (
              <div key={id}>
                <div className="pipe">
                  {id} · {read(key + ".Breaker")} → {read(key + ".Bus")} →{" "}
                  {read(key + ".UpsMode")} → PDU
                </div>
                <p>
                  UPS rating 2,000 kW · generator {read(key + ".Generator")} ·
                  battery {read(key + ".Battery")}
                </p>
                <button onClick={() => select(key)}>
                  UPS {id} · {read(key + ".UpsLoad")} · inspect
                </button>
              </div>
            );
          })}
        </div>
        <p>
          Unserved IT {format(plant.unmetPower)} kW · {read("H01.R01.FeedA")} /{" "}
          {read("H01.R01.FeedB")} per rack
        </p>
      </section>
      <section>
        <div className="between">
          <h2>Energy &amp; water · training estimates</h2>
          <select
            aria-label="Energy window"
            value={energyRange}
            onChange={(e) => setEnergyRange(+e.target.value)}
          >
            {[15, 60, 300, 600].map((n) => (
              <option key={n} value={n}>
                {n} seconds
              </option>
            ))}
          </select>
        </div>
        <div className="stack">
          {[
            "Site.ItPower",
            "Meters.Cooling",
            "Meters.ElectricalLosses",
            "Meters.Other",
          ].map((key, index) => (
            <i
              key={key}
              style={{
                flex: plant.number(key),
                background: ["#31495e", "#2476a3", "#519d9a", "#889baa"][index],
              }}
            />
          ))}
        </div>
        <p>
          IT {read("Site.ItPower")} · cooling {read("Meters.Cooling")} · losses{" "}
          {read("Meters.ElectricalLosses")} · other {read("Meters.Other")}
        </p>
        <p>
          Instantaneous power ratio {plant.number("Site.PowerRatio").toFixed(3)}{" "}
          · outdoor {read("Weather.DryBulb")} · site consumption excludes
          circulation.
        </p>
        <div className="pair">
          {[0, energyRange].map((offset) => {
            const window = plant.interval(energyRange, offset);
            return (
              <article key={offset}>
                <b>
                  {offset ? "Previous" : "Current"} {energyRange} s
                </b>
                {window.pue === undefined ? (
                  <p>{window.reason}</p>
                ) : (
                  <>
                    <h3>
                      PUE {window.pue.toFixed(3)} · WUE {format(window.wue)}{" "}
                      L/kWh
                    </h3>
                    <small>
                      Facility {format(window.facility)} / IT{" "}
                      {format(window.it)} kWh · 100% coverage
                    </small>
                  </>
                )}
              </article>
            );
          })}
        </div>
        {metrics("Meters")}
      </section>
    </>
  );
  const matches = (key: string) =>
    key.toLowerCase().includes(query.toLowerCase());
  const events = () => (
    <>
      <section>
        <div className="between">
          <h2>Alarm console · simulated</h2>
          <b>
            {active.length} active · {read("Site.UnackedAlarms")} unacknowledged
          </b>
        </div>
        <div className="row">
          <select
            aria-label="Lifecycle"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
          >
            {["All", "Active", "Returned", "Unacknowledged"].map((name) => (
              <option key={name}>{name}</option>
            ))}
          </select>
          <select
            aria-label="Priority"
            value={priority}
            onChange={(e) => setPriority(e.target.value)}
          >
            {["All", "P1", "P2", "P3"].map((name) => (
              <option key={name}>{name}</option>
            ))}
          </select>
          <input
            type="search"
            aria-label="Filter alarms"
            placeholder="Hall, asset or alarm"
            value={query}
            onChange={(e) => search(e.target.value)}
          />
          <label>
            From s{" "}
            <input
              aria-label="From second"
              type="number"
              min="0"
              max={time}
              value={since}
              onChange={(e) => setSince(+e.target.value)}
            />
          </label>
        </div>
        {plant.alarms
          .filter(
            (a) =>
              matches(a.key + " " + a.label) &&
              a.start >= since &&
              (priority === "All" || priority === "P" + a.priority) &&
              (filter === "All" ||
                (filter === "Active" && a.end === undefined) ||
                (filter === "Returned" && a.end !== undefined) ||
                (filter === "Unacknowledged" && a.ack === undefined)),
          )
          .map((a) => (
            <article className="between" key={a.label + a.start}>
              <div>
                <b>
                  {clock(a.start)} · P{a.priority} · {a.label}
                </b>
                <p>
                  {a.end !== undefined
                    ? "Returned " + clock(a.end)
                    : issue("Active")}{" "}
                  · {a.note}
                </p>
              </div>
              <div className="row">
                <button onClick={() => select(asset(a.key))}>
                  {asset(a.key)}
                </button>
                <button onClick={() => trend(a.key, a.start)}>
                  Prior trend
                </button>
                <button
                  disabled={viewer || a.ack !== undefined}
                  onClick={() => {
                    plant.acknowledge(a, role);
                    update();
                  }}
                >
                  {a.ack !== undefined ? "Ack " + clock(a.ack) : "Acknowledge"}
                </button>
              </div>
            </article>
          ))}
        {!plant.alarms.length && <p>No alarms recorded.</p>}
      </section>
      <section>
        <div className="between">
          <h2>Incident timeline</h2>
          <button
            onClick={() =>
              download(
                plant.run + ".csv",
                [
                  "run,sequence,source_s,receive_s,source,asset,old,new,quality",
                  ...plant.events.map((e) =>
                    [
                      e.incident,
                      e.sequence,
                      e.sourceTime,
                      e.receipt,
                      e.source,
                      e.key,
                      e.previous,
                      e.value,
                      e.quality,
                    ].join(","),
                  ),
                ].join("\n"),
              )
            }
          >
            Export CSV ↓
          </button>
        </div>
        <p>
          Run {plant.run} · first observed {first?.key ?? "—"} · cause
          unconfirmed
        </p>
        <div className="scroll">
          <table>
            <thead>
              <tr>
                {[
                  "Seq",
                  "Source s",
                  "Receipt s",
                  "Asset / event",
                  "Previous",
                  "New",
                  "Quality",
                ].map((name) => (
                  <th key={name}>{name}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {plant.events.map((e) => (
                <tr key={e.sequence}>
                  <td>{e.sequence}</td>
                  <td>{e.sourceTime}</td>
                  <td>{e.receipt.toFixed(2)}</td>
                  <td>{e.key}</td>
                  <td>{format(e.previous)}</td>
                  <td>{format(e.value)}</td>
                  <td>{e.quality}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </>
  );
  const trends = () => (
    <section>
      <div className="between">
        <h2>Simulation history · {pens.length}/6 pens</h2>
        <div className="row">
          <button
            onClick={() => {
              setPens(preset);
              setEnd(undefined);
            }}
          >
            Pump incident
          </button>
          {[30, 60, 300, 600, 1800].map((n) => (
            <button
              key={n}
              aria-pressed={range === n}
              onClick={() => setRange(n)}
            >
              {n}s
            </button>
          ))}
        </div>
      </div>
      <div className="row">
        <button onClick={() => setEnd(undefined)}>
          {end === undefined ? "Following live" : "Resume live"}
        </button>
        <button aria-pressed={compare} onClick={() => toggle(!compare)}>
          Previous window
        </button>
        <select
          value=""
          aria-label="Add pen"
          disabled={pens.length === 6}
          onChange={(e) => setPens([...pens, e.target.value])}
        >
          <option value="" disabled>
            Add pen
          </option>
          {points
            .filter((p) => p.kind !== "enum" && !pens.includes(p.key))
            .map((p) => (
              <option key={p.key}>{p.key}</option>
            ))}
        </select>
        {pens.map((key) => (
          <button
            key={key}
            onClick={() => setPens(pens.filter((p) => p !== key))}
          >
            {key} ×
          </button>
        ))}
      </div>
      <p>
        Individual axes · dashed event markers · quality gaps ·{" "}
        {compare ? "dashed comparison" : "5 s analog samples"}
      </p>
      {(end ?? time) < time - 1800 ? (
        <p>Outside retained history</p>
      ) : (
        <Trend
          plant={plant}
          pens={pens}
          end={end}
          seconds={range}
          compare={compare}
        />
      )}
    </section>
  );
  const system = () => (
    <>
      <section>
        <h2>Training &amp; shift log</h2>
        <p>
          Preview role only · each scenario creates a new run. Export notes
          before resetting.
        </p>
        <div className="fields">
          {scenarios.map((name, index) => (
            <button
              key={name}
              disabled={viewer}
              aria-pressed={plant.scenario === index}
              onClick={() => start(index)}
            >
              {index === 13
                ? "S08b"
                : index
                  ? "S" + String(index).padStart(2, "0")
                  : "Reset"}{" "}
              · {name}
            </button>
          ))}
        </div>
        <div className="row">
          <button disabled={viewer} onClick={() => start(plant.scenario)}>
            Replay
          </button>
          <select
            aria-label="Speed"
            disabled={viewer}
            value={speed}
            onChange={(e) => setSpeed(+e.target.value)}
          >
            {[1, 5, 10].map((n) => (
              <option value={n} key={n}>
                {n}×
              </option>
            ))}
          </select>
          <button
            onClick={() =>
              download(
                plant.run + ".json",
                JSON.stringify(
                  {
                    simulation: "MC01",
                    scenario: scenarios[plant.scenario],
                    run: plant.run,
                    time,
                    notes,
                    first,
                    alarms: plant.alarms,
                    events: plant.events,
                    excluded: pumps.filter(
                      (name) => v["FWS." + name + ".Maintenance"],
                    ),
                    reserve: v["Site.PumpReserve"],
                    quality,
                  },
                  null,
                  2,
                ),
              )
            }
          >
            Export summary ↓
          </button>
        </div>
        <textarea
          aria-label="Shift notes"
          disabled={viewer}
          placeholder="Operator notes · open risks"
          value={notes}
          onChange={(e) => note(e.target.value)}
        />
        <p>
          Excluded for maintenance ·{" "}
          {pumps
            .filter((name) => v["FWS." + name + ".Maintenance"])
            .join(", ") || "None"}{" "}
          · {active.length} open alarms
        </p>
      </section>
      <section>
        <h2>Point browser · synthetic diagnostics</h2>
        <p>
          {points.length} points ·{" "}
          {points.filter((p) => !plant.samples[p.key]).length} unmapped ·{" "}
          {plant.dropped} events evicted
        </p>
        <div className="row">
          {["BMS", "CDU", "EPMS", "RACK", "METER"].map((id) => (
            <button key={id} onClick={() => select("Comms." + id)}>
              {id} · {read("Comms." + id + ".Status")}
            </button>
          ))}
        </div>
        <div className="row">
          <input
            aria-label="Point search"
            type="search"
            placeholder="Point or asset ID"
            value={query}
            onChange={(e) => search(e.target.value)}
          />
          <select
            aria-label="Equipment tree"
            value=""
            onChange={(e) => search(e.target.value)}
          >
            <option value="">Equipment tree</option>
            {[...new Set(points.map((p) => asset(p.key)))]
              .sort()
              .map((name) => (
                <option key={name}>{name}</option>
              ))}
          </select>
        </div>
        <div className="scroll">
          <table>
            <thead>
              <tr>
                {[
                  "Signal",
                  "Reading",
                  "Quality",
                  "Age",
                  "Last good",
                  "Samples",
                ].map((text) => (
                  <th key={text}>{text}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {points
                .filter((p) => matches(p.id))
                .map(({ key }) => {
                  const sample = plant.samples[key];
                  const good =
                    sample.quality === "Good"
                      ? sample
                      : [...plant.history[key]]
                          .reverse()
                          .find((s) => s.quality === "Good");
                  return (
                    <tr key={key}>
                      <td>
                        <button onClick={() => select(asset(key))}>
                          {key}
                        </button>
                      </td>
                      <td>{read(key)}</td>
                      <td>{sample.quality}</td>
                      <td>{time - sample.sourceTime}s</td>
                      <td>
                        {good
                          ? format(good.value) + " @ " + clock(good.sourceTime)
                          : "—"}
                      </td>
                      <td>{plant.history[key].length}</td>
                    </tr>
                  );
                })}
            </tbody>
          </table>
        </div>
      </section>
    </>
  );
  return (
    <div className="station" style={{ fontFamily: tokens.fontFamily }}>
      <header>
        <div className="demo-heading">
          <DemoHome />
          <div>
            <small>SIMULATION • MC01</small>
            <h1>Mesa Compute</h1>
          </div>
        </div>
        <div className="mode">
          <b>{scenarios[plant.scenario]}</b>
          <small>
            {paused ? "Paused" : "Sim " + speed + "×"} · {clock(time)} ·{" "}
            {quality}
          </small>
        </div>
        <div className="row">
          <button
            className={active.length ? "fault" : ""}
            onClick={() => go("Events")}
          >
            {active.length} alarms
          </button>
          <button disabled={viewer} onClick={() => pause(!paused)}>
            {paused ? "Resume" : "Pause"}
          </button>
          <button
            disabled={viewer}
            onClick={() => {
              pause(true);
              plant.advance();
              update();
            }}
          >
            +1 s
          </button>
          <select
            aria-label="Preview role"
            value={role}
            onChange={(e) => setRole(e.target.value)}
          >
            <option value="Operator">Operator · preview</option>
            <option value="Viewer">Viewer · preview</option>
          </select>
        </div>
      </header>
      <nav>
        {pages.map((name, index) => (
          <button
            key={name}
            aria-current={page === name ? "page" : undefined}
            onClick={() => go(name)}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d={icons[index]} />
            </svg>
            {name}
          </button>
        ))}
      </nav>
      <main>
        <div className="between title">
          <h2>{page === "Overview" ? "Data center operations" : page}</h2>
          <div className="row">
            {!spare && issue("Reserve lost")}
            {quality !== "Good" && issue(quality + " data")}
            {plant.scenario !== 0 && (
              <button disabled={viewer} onClick={() => start(0)}>
                Reset simulation
              </button>
            )}
          </div>
        </div>
        {(
          {
            Overview: overview,
            Cooling: cooling,
            Halls: hallPage,
            Power: power,
            Events: events,
            Trends: trends,
            System: system,
          } as Record<string, () => React.ReactNode>
        )[page]?.()}
        <Instruments
          plant={plant}
          group={
            (
              {
                Overview: "Site",
                Cooling: detail === "Facility" ? "FWS" : hall,
                Halls: hall,
                Power: "Power",
                System: "Comms",
              } as Record<string, string>
            )[page]
          }
        />
        <footer>
          OpenWebHMI · MC01 synthetic training · local history ·{" "}
          <a href="./legal/LICENSE">AGPL-3.0</a> ·{" "}
          <a href="./legal/THIRD_PARTY_NOTICES.md">Notices</a> · Source in Mesa
          ZIP
        </footer>
      </main>
      <dialog
        ref={dialog}
        onCancel={() => select("")}
        aria-label="Equipment faceplate"
      >
        <div className="between">
          <div>
            <small>SIMULATION • MC01 · READ ONLY</small>
            <h2>{selected}</h2>
          </div>
          <button onClick={() => select("")}>Close ×</button>
        </div>
        <p>
          {active
            .filter((a) => asset(a.key) === selected)
            .map((a) => a.label)
            .join(" · ") || "No active local alarms"}{" "}
          · select a measurement for history
        </p>
        {metrics(selected)}
        {selected.startsWith("FWS.P") && (
          <div className="row">
            <button
              onClick={() => {
                setDetail("Facility");
                go("Cooling");
              }}
            >
              Water schematic
            </button>
            <button onClick={() => trend(selected + ".Flow")}>
              Pump trend →
            </button>
          </div>
        )}
      </dialog>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<Dashboard />);
