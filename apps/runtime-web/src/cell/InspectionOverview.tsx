import { useState } from "react";
import { RotorDrawing, EquipmentDrawing } from "./CellDrawings";
import {
  cycleSeconds,
  type initial,
} from "../../../../examples/projects/automated-cell-1/simulation";
import { InspectionFrame } from "./InspectionFrame";
import "./inspection.css";
import "./production.css";

const stationIcons = {
  Overview: "M2 20V4h20v16z M2 9h20M9 9v11M12 16l3-4 2 3 3-2",
  History: "M5 2h10l4 4v16H5z M9 9h6M9 13h6M9 17h4",
  Camera:
    "M3 8V3h5M16 3h5v5M21 16v5h-5M8 21H3v-5M7 12a5 5 0 1 0 10 0a5 5 0 1 0-10 0M12 10v4m-2-2h4",
  Diagnostics: "M2 20V4h20v16z M4 13h4l2-6 4 10 2-6h4",
  Configuration: "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 17h8m-4-4v8",
  Alarms: "M2 18h20M5 18v-7a7 7 0 0 1 14 0v7M9 21h6M12 7v5m0 2v2",
};
const analyticsIcons = {
  ...stationIcons,
  Overview:
    "M3 17a10 10 0 1 1 18 0M12 14l5-7M7 20h10M10 14a2 2 0 1 1 4 0a2 2 0 1 1-4 0",
  History: "M2 3v18h20M6 16v-5m5 5V6m5 10v-3m5 3V4",
  Configuration:
    "M5 3v7m0 4v7m7-18v11m0 4v3m7-18v4m0 4v10M2 10h6v4H2zm7 4h6v4H9zm7-7h6v4h-6z",
  Alarms: "M12 2L1 21h22z M12 8v6m0 2v2",
};
export function overviewIcons(palette: string) {
  return ["Tide", "Lime", "Fern", "Slate", "Sun"].includes(palette)
    ? analyticsIcons
    : stationIcons;
}

type CellState = typeof initial;
export const workspaceTitles: Record<string, string> = {
  Sky: "Rotor inspection / production",
  Lime: "Inspection dashboard",
  Steel: "Conveyor / process overview",
  Slate: "Production information",
  Glacier: "Inspection sequence",
  Harbor: "Inspection cell / visualization",
  Tide: "Rotor production / live overview",
  Reef: "Machine overview",
  Cobalt: "Station / visual inspection",
  Fern: "Production dashboard",
  Sun: "Shift performance",
};

const artwork = {
  cycle: "M12 2a10 10 0 1 0 .01 0M10 8l6 4-6 4z",
  pause: "M12 2a10 10 0 1 0 .01 0M9 9h6v6H9z",
  user: "M5 22v-3a7 7 0 0 1 14 0v3M8 7a4 4 0 1 0 8 0a4 4 0 1 0-8 0",
  cube: "M2 7l10-5 10 5v10l-10 5-10-5zM2 7l10 5 10-5M12 12v10",
  layers: "M2 7l10-5 10 5-10 5zM2 12l10 5 10-5M2 17l10 5 10-5",
  chart: "M3 3v18h19M8 16v-6m5 6V5m5 11v-8",
  clock: "M12 2a10 10 0 1 0 .01 0M12 6v6l4 2",
  check: "M4 12l5 5L20 6",
  view: "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
  motor: "M4 5h16v14H4zM1 12h3m16 0h3M7 10l3 5 3-6 4 5",
  station: "M6 9V3h12v6M3 9h18v9H3zM6 18v3m12-3v3M7 13h3",
  scan: "M3 11a8 8 0 1 0 16 0 8 8 0 1 0-16 0M17 17l5 5",
  alert: analyticsIcons.Alarms,
  list: stationIcons.History,
  camera: stationIcons.Camera,
};
function SymbolIcon({ name }: { name: keyof typeof artwork }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.65"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={artwork[name]} />
    </svg>
  );
}
export function ProductionHeader({
  state,
  onAlarms,
}: {
  state: CellState;
  onAlarms: () => void;
}) {
  const { running, fault, mode, records } = state;
  return (
    <div
      className="production-band"
      data-condition={fault ? "alarm" : running ? "run" : "stop"}
    >
      <div className="state-flag">
        <SymbolIcon name={fault ? "alert" : running ? "cycle" : "pause"} />
        <div>
          <small>Operating state</small>
          {fault
            ? "Production fault"
            : running
              ? "Production running"
              : "Production stopped"}
        </div>
      </div>
      <div className="job-field">
        <small>Current job</small>
        {records[0].model}
      </div>
      <div className="mode-field">
        <small>Operating mode</small>
        {mode === "Auto" ? "Automatic" : "Manual"}
      </div>
      <div className="run-field">
        <small>Line status</small>
        <i />
        {fault === "jam"
          ? "Outfeed blocked"
          : fault
            ? "Reset required"
            : running
              ? "Cycle active"
              : "Idle"}
      </div>
      <span className="sim-label">Offline simulation</span>
      <button
        className="alarm-link"
        aria-label={fault ? "View active alarm" : "View alarm list"}
        onClick={onAlarms}
      >
        <SymbolIcon name="alert" />
        {fault ? 1 : 0}
      </button>
      <time title="Last inspection">{records[0].time}</time>
      <SymbolIcon name="user" />
    </div>
  );
}

function Ring({ value, label }: { value: number; label: string }) {
  return (
    <svg
      className="ring"
      viewBox="0 0 120 120"
      aria-label={label + " " + value.toFixed(1) + "%"}
      role="img"
    >
      <circle
        cx="60"
        cy="60"
        r="51"
        fill="none"
        stroke="var(--track)"
        strokeWidth="10"
      />
      <circle
        cx="60"
        cy="60"
        r="51"
        fill="none"
        stroke="var(--instrument)"
        strokeWidth="10"
        pathLength="100"
        strokeDasharray={value + " 100"}
        transform="rotate(-90 60 60)"
      />
      <text
        x="60"
        y="62"
        textAnchor="middle"
        fill="currentColor"
        fontWeight="700"
        fontSize="21"
      >
        {value.toFixed(1)}%
      </text>
      <text x="60" y="79" textAnchor="middle" fill="currentColor" fontSize="11">
        {label}
      </text>
    </svg>
  );
}

function ModuleMap({ state, compact }: { state: CellState; compact: boolean }) {
  const [selected, setSelected] = useState(0);
  const checks: [keyof typeof artwork, string, string][] = [
    ["cube", "Infeed", "Ready"],
    ["motor", "Drive", state.running ? "Running" : "Stopped"],
    ["scan", "Vision head", "Online"],
    ["layers", "Model", state.records[0].model],
    ["check", "Inspection", state.records[0].result],
    ["list", "Part trace", state.records[0].part],
    ["station", "Outfeed", state.fault === "jam" ? "Blocked" : "Clear"],
    ["alert", "Alarms", state.fault ? "1 active" : "Clear"],
  ];
  const modules = compact ? checks.slice(0, 7) : checks;
  return (
    <>
      <div className="module-map">
        {modules.map(([icon, label, reading], index) => (
          <button
            type="button"
            key={label}
            aria-label={`ST 0${index + 1} ${label} ${reading}`}
            aria-pressed={selected === index}
            onClick={() => setSelected(index)}
            data-issue={["Blocked", "1 active", "Reject"].includes(reading)}
          >
            <small>ST 0{index + 1}</small>
            <SymbolIcon name={icon} />
            <b>{label}</b>
            <span>{reading}</span>
          </button>
        ))}
      </div>
      <div className="map-summary">
        <span>Cell signals</span>
        <b>
          {modules[selected][1]} · {modules[selected][2]}
        </b>
      </div>
    </>
  );
}

function InspectionGroups({ records }: { records: CellState["records"] }) {
  return (
    <div className="group-chart">
      {Array.from({ length: 5 }, (_, i) => {
        const group = records.slice(i * 7, i * 7 + 7);
        const count = group.filter((row) => row.result === "Pass").length;
        return (
          <div key={i}>
            <span>{count}/7</span>
            <div>
              <i
                style={{ height: (count * 100) / 7 + "%" }}
                data-loss={count < 7}
              />
            </div>
            <small>{i === 0 ? "Latest" : "−" + i}</small>
          </div>
        );
      })}
    </div>
  );
}

type Panel =
  | "rotor"
  | "model"
  | "recent"
  | "modules"
  | "distribution"
  | "performance"
  | "gauges"
  | "checks"
  | "counter"
  | "speed"
  | "profile"
  | "readings"
  | "rates"
  | "line"
  | "yield"
  | "quality"
  | "trace"
  | "vision"
  | "stations"
  | "shift"
  | "sequence";
const layouts: Record<string, Panel[]> = {
  Process: ["line", "stations", "shift", "quality"],
  Sky: ["checks", "rotor", "yield", "recent"],
  Lime: ["modules", "performance", "quality", "distribution", "shift"],
  Steel: ["line", "performance", "counter", "readings", "rates"],
  Slate: ["counter", "yield", "rates", "readings", "quality"],
  Glacier: ["modules", "shift", "gauges", "checks"],
  Harbor: ["model", "shift"],
  Tide: ["yield", "speed", "counter"],
  Reef: ["modules", "performance", "counter", "trace"],
  Cobalt: ["shift", "profile", "vision", "sequence"],
  Fern: ["yield", "stations", "quality", "trace", "shift"],
  Sun: ["trace", "quality", "shift", "stations"],
};

function QualityTrend({ records }: { records: CellState["records"] }) {
  const chronological = records.slice().reverse();
  const points = chronological.slice(9).map((_, index) => {
    const count = chronological
      .slice(index, index + 10)
      .filter((part) => part.result === "Pass").length;
    return {
      x: (index * 100) / (chronological.length - 10),
      y: 100 - count * 10,
    };
  });
  return (
    <div className="quality-plot">
      <div>
        {[100, 95, 90].map((value) => (
          <span key={value}>{value}%</span>
        ))}
      </div>
      <svg
        preserveAspectRatio="none"
        viewBox="0 -1 100 12"
        role="img"
        aria-label="Rolling yield over ten parts, 90 to 100 percent"
      >
        <path
          d="M0 0h100M0 5h100M0 10h100"
          stroke="var(--track)"
          strokeDasharray="4 3"
          vectorEffect="non-scaling-stroke"
        />
        <polygon
          points={
            "0,11 " + points.map((p) => p.x + "," + p.y).join(" ") + " 100,11"
          }
          fill="var(--tint)"
        />
        <polyline
          points={points.map((p) => p.x + "," + p.y).join(" ")}
          fill="none"
          stroke="var(--ink)"
          strokeWidth="2.5"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
    </div>
  );
}

function YieldDial({
  value,
  label = "Shift yield",
}: {
  value: number;
  label?: string;
}) {
  return (
    <svg viewBox="0 -11 240 190" aria-label={label + " dial"} role="img">
      <path
        d="M53 152A91 91 0 1 1 187 152"
        pathLength="100"
        stroke="var(--track)"
        strokeWidth="14"
        fill="none"
      />
      <path
        d="M53 152A91 91 0 1 1 187 152"
        pathLength="100"
        strokeWidth="14"
        fill="none"
        strokeDasharray={value + " 100"}
        style={{ stroke: "var(--dial-color, var(--ink))" }}
      />
      {Array.from({ length: 41 }, (_, i) => (
        <path
          key={i}
          transform={`rotate(${(i - 20) * 6.63} 120 91)`}
          d={i % 5 ? "M120 11v4" : "M120 11v9"}
          stroke="currentColor"
          opacity=".55"
        />
      ))}
      <text
        x="120"
        y="110"
        fontSize="34"
        fontWeight="650"
        textAnchor="middle"
        fill="var(--ink)"
      >
        {value.toFixed(1)}%
      </text>
      <text
        x="120"
        y="132"
        fontSize="12"
        textAnchor="middle"
        fill="currentColor"
      >
        {label.toUpperCase()}
      </text>
      <text x="26" y="171" fontSize="12" fill="currentColor">
        0
      </text>
      <text x="190" y="171" fontSize="12" fill="currentColor">
        100
      </text>
    </svg>
  );
}

const symbols = [
  "M2 12h20M2 17h20M5 14v1m5-1v1m5-1v1m4-1v1M7 5h8v7H7z",
  stationIcons.Camera,
  "M2 17h20M4 20v-3m16 3v-3M7 9h12m-4-4 4 4-4 4",
  "M2 9h3v6H2zm3-2h13v10H5zm13 3h4v4h-4M9 10v4m5-4v4",
];
function Line({ state }: { state: CellState }) {
  return (
    <svg
      viewBox="0 0 660 210"
      className="line-drawing"
      role="img"
      aria-label="Inspection line schematic"
    >
      <g stroke="currentColor" strokeWidth="1.6" fill="none">
        <path d="M42 128h576v35H42zM42 133h576M42 158h576M64 163v17m6-17v17m520-17v17m6-17v17M51 180h32m494 0h32M32 116h60l-8-6m8 6-8 6M560 116h62l-8-6m8 6-8 6" />
        {Array.from({ length: 24 }, (_, i) => (
          <circle
            key={i}
            cx={54 + i * 24}
            cy="145.5"
            r="8"
            fill="var(--track)"
          />
        ))}
        {[165, 330, 495].map((x) => (
          <g key={x} transform={`translate(${x} 0)`}>
            <path
              d="M-28 113h56v14h-56zM-20 116h40M-20 123h40"
              fill="var(--track)"
            />
          </g>
        ))}
        <path
          d="M251 128V38h158v90h-8V46H259v82M310 46h40v28h-40zm8 28h24v9h-24zM315 53h16"
          fill="var(--track)"
        />
        <path
          d="M318 83l-27 29h78l-27-29"
          strokeDasharray="5 3"
          fill="var(--tint)"
          stroke="var(--ink)"
        />
        {[115, 545].map((x, i) => (
          <g key={x} transform={`translate(${x} 0)`}>
            <path d="M-10 128V91h20v37M-15 91V77h30v14Z" fill="var(--track)" />
            <circle
              cy="84"
              r="4"
              fill={i && state.fault === "jam" ? "var(--error)" : "var(--ink)"}
            />
            <path d="M0 77V39" strokeDasharray="3 4" />
          </g>
        ))}
        <path d="M330 163v14h45" />
        <circle cx="389" cy="177" r="13" fill="var(--track)" />
      </g>
      <g fill="currentColor" textAnchor="middle" fontSize="14" fontWeight="600">
        <text x="115" y="25">
          PE-01 · Infeed
        </text>
        <text x="330" y="25">
          VS-01 · Vision
        </text>
        <text x="545" y="25">
          PE-02 · Outfeed
        </text>
        <text x="389" y="182">
          M
        </text>
        <text x="482" y="183">
          Drive · {state.running ? "Running" : "Stopped"}
        </text>
      </g>
    </svg>
  );
}

interface InspectionProps {
  palette: string;
  state: CellState;
  navigate: (page: "Camera" | "History" | "Diagnostics") => void;
}
export function InspectionOverview({
  palette,
  state,
  navigate,
}: InspectionProps) {
  const { records, total, failed, fault, running } = state;
  const latest = records[0];
  const yieldValue = ((total - failed) * 100) / total;
  const stations = [
    ["Infeed", "Ready"],
    ["Vision", "Online"],
    ["Outfeed", fault === "jam" ? "Blocked" : "Clear"],
    ["Drive", running ? "Running" : "Stopped"],
  ];
  const accepted = records.filter((row) => row.result === "Pass").length;
  const [schematic, setSchematic] = useState(false);
  const recentYield = (accepted * 100) / records.length;
  function windowYield(size: number) {
    const windowRecords = records.slice(0, size);
    return (
      (100 * windowRecords.filter((row) => row.result === "Pass").length) /
      windowRecords.length
    );
  }
  const panels = {
    rotor: (
      <>
        <h3>
          Current part <SymbolIcon name="cube" />
        </h3>
        <div className="plot">
          <RotorDrawing rejected={latest.result === "Reject"} />
        </div>
        <div className="part-details">
          {[
            ["Inspected", total],
            ["Accepted", total - failed],
            ["Rejected", failed],
          ].map(([label, value]) => (
            <div key={label}>
              <small>{label}</small>
              <b>{Number(value).toLocaleString("en-US")}</b> pcs
            </div>
          ))}
        </div>
      </>
    ),
    model: (
      <>
        <h3>
          Machine assembly <SymbolIcon name="station" />
        </h3>
        <div className="plot">
          {schematic ? (
            <Line state={state} />
          ) : (
            <EquipmentDrawing blocked={fault === "jam"} />
          )}
        </div>
        <div className="drawing-tools">
          <button aria-pressed={!schematic} onClick={() => setSchematic(false)}>
            <SymbolIcon name="cube" />
            Perspective
          </button>
          <button aria-pressed={schematic} onClick={() => setSchematic(true)}>
            <SymbolIcon name="layers" />
            Schematic
          </button>
          <button onClick={() => navigate("Diagnostics")}>
            <SymbolIcon name="motor" />
            Diagnostics
          </button>
        </div>
      </>
    ),
    recent: (
      <>
        <h3>
          Last 35 parts <SymbolIcon name="chart" />
        </h3>
        <div className="plot">
          <YieldDial label="Recent yield" value={recentYield} />
        </div>
      </>
    ),
    modules: (
      <>
        <h3>
          {palette === "Glacier" ? "Machine process chain" : "Cell modules"}
          <SymbolIcon name="view" />
        </h3>
        <ModuleMap
          key={palette}
          state={state}
          compact={palette === "Glacier"}
        />
      </>
    ),
    distribution: (
      <>
        <h3>
          Output by group <SymbolIcon name="chart" />
        </h3>
        <InspectionGroups records={records} />
        <p>Accepted parts per seven inspections</p>
      </>
    ),
    performance: (
      <>
        <h3>
          Shift performance <SymbolIcon name="chart" />
        </h3>
        <div className="performance-pair">
          <Ring value={yieldValue} label="Yield" />
          <div>
            <small>Cycle interval</small>
            <b>
              {cycleSeconds.toFixed(1)} <small>s</small>
            </b>
            <span>
              Accepted <strong>{total - failed}</strong>
            </span>
            <span>
              Rejected <strong>{failed}</strong>
            </span>
          </div>
        </div>
      </>
    ),
    gauges: (
      <>
        <h3>
          Quality monitoring <SymbolIcon name="chart" />
        </h3>
        <div className="gauge-grid">
          {[5, 10, 20, 35].map((size) => (
            <div key={size}>
              <YieldDial
                value={windowYield(size)}
                label={"Last " + size + " parts"}
              />
            </div>
          ))}
        </div>
      </>
    ),
    checks: (
      <>
        <h3>
          Inspection sequence <SymbolIcon name="list" />
        </h3>
        <ol className="checks">
          {[
            "Infeed ready",
            "Vision head online",
            "Part recorded",
            latest.result === "Pass" ? "Profile accepted" : "Profile rejected",
            fault === "jam" ? "Outfeed blocked" : "Outfeed clear",
            fault
              ? "Reset required"
              : running
                ? "Drive running"
                : "Drive stopped",
          ].map((step, index) => {
            const issue =
              (index === 3 && latest.result === "Reject") ||
              (index === 4 && fault === "jam") ||
              (index === 5 && !!fault);
            return (
              <li key={step} data-issue={issue} data-current={index === 5}>
                <span>{issue ? "!" : index === 5 ? "06" : "✓"}</span>
                {step}
              </li>
            );
          })}
        </ol>
        <div className="map-summary">
          Latest part <b>{latest.part}</b>
        </div>
      </>
    ),
    counter: (
      <>
        <h3>
          Production counter <SymbolIcon name="cube" />
        </h3>
        <div className="counter-value">
          <small>Parts inspected</small>
          <b>
            {total.toLocaleString("en-US")} <small>pcs</small>
          </b>
          <progress
            aria-label="Accepted share"
            value={total - failed}
            max={total}
          />
          <span>
            Accepted <strong>{total - failed}</strong>
          </span>
          <span>
            Rejected <strong>{failed}</strong>
          </span>
        </div>
      </>
    ),
    speed: (
      <>
        <h3>
          Recent quality <SymbolIcon name="chart" />
        </h3>
        <div className="performance-pair">
          <div className="plot">
            <YieldDial label="Last 35 parts" value={recentYield} />
          </div>
          <div>
            <small>Cycle interval</small>
            <b>
              {cycleSeconds.toFixed(1)} <small>s</small>
            </b>
            <span>
              Pass <strong>{accepted}</strong>
            </span>
            <span>
              Reject <strong>{records.length - accepted}</strong>
            </span>
          </div>
        </div>
      </>
    ),
    profile: (
      <>
        <h3>
          Part identification <SymbolIcon name="scan" />
        </h3>
        <div className="part-readout">
          <small>Latest part ID</small>
          <b>{latest.part}</b>
          <small>Vision result</small>
          <b data-result={latest.result}>
            {latest.result.toUpperCase()} · {latest.model}
          </b>
          <span>
            Captured {latest.time} · {latest.mode}
          </span>
          <button onClick={() => navigate("History")}>
            Inspection history →
          </button>
        </div>
      </>
    ),
    readings: (
      <>
        <h3>
          Process values <SymbolIcon name="motor" />
        </h3>
        <div className="counter-value">
          <small>Cycle interval</small>
          <b>
            {cycleSeconds} <small>s</small>
          </b>
          <span>
            Drive <strong>{running ? "Running" : "Stopped"}</strong>
          </span>
          <span>
            Outfeed <strong>{fault === "jam" ? "Blocked" : "Clear"}</strong>
          </span>
        </div>
      </>
    ),
    rates: (
      <>
        <h3>
          Pass rate by window <SymbolIcon name="chart" />
        </h3>
        <div className="rate-list">
          {[1, 5, 10, 15, 20, 25, 30, 35].map((size) => {
            const value = windowYield(size);
            return (
              <div key={size}>
                <small>Last {size}</small>
                <progress
                  aria-label={"Last " + size + " pass rate"}
                  value={value}
                  max={100}
                />
                <b>{value.toFixed(1)}%</b>
              </div>
            );
          })}
        </div>
      </>
    ),

    line: (
      <>
        <h3>
          Inspection line <small>CV-01 · Rotor R4</small>
        </h3>
        <div className="plot">
          <Line state={state} />
        </div>
      </>
    ),
    yield: (
      <>
        <h3>
          Shift yield <SymbolIcon name="chart" />
        </h3>
        <div className="plot">
          <YieldDial value={yieldValue} />
        </div>
      </>
    ),
    shift: (
      <>
        <h3>
          Shift totals <small>Shift A</small>
        </h3>
        <dl>
          {[
            ["Inspected", total],
            ["Accepted", total - failed],
            ["Rejected", failed],
            ["First-pass yield", yieldValue.toFixed(1) + "%"],
          ].map(([label, value]) => (
            <div key={label}>
              <dt>{label}</dt>
              <dd aria-label={String(label)}>{value}</dd>
            </div>
          ))}
        </dl>
      </>
    ),
    vision: (
      <>
        <h3>
          Vision station <small>VS-01 · Simulated</small>
        </h3>
        <div className="lens">
          <InspectionFrame rejected={latest.result === "Reject"} />
        </div>
        <p>
          <button onClick={() => navigate("Camera")}>
            Open inspection camera
          </button>{" "}
          <strong>{latest.time}</strong>
        </p>
      </>
    ),
    trace: (
      <>
        <h3>
          Part trace <small>Rotor R4</small>
        </h3>
        <table>
          <thead>
            <tr>
              <th>Time</th>
              <th>Part ID</th>
              <th>Result</th>
            </tr>
          </thead>
          <tbody>
            {records.slice(0, 5).map((row) => (
              <tr key={row.part}>
                <td>{row.time}</td>
                <td>{row.part}</td>
                <td>{row.result}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </>
    ),
    quality: (
      <>
        <h3>
          Rolling yield <small>10-part window</small>
        </h3>
        <QualityTrend records={records} />
        {palette !== "Process" && (
          <div className="time-axis">
            <span>{records[records.length - 10].time}</span>
            <span>{latest.time}</span>
          </div>
        )}
        <div className="inspection-bars">
          {records
            .slice()
            .reverse()
            .map((row) => (
              <span
                key={row.part}
                title={row.part + " · " + row.result}
                data-reject={row.result === "Reject"}
              >
                {row.result === "Reject" ? "×" : ""}
              </span>
            ))}
        </div>
        <p>
          {accepted} passed · {records.length - accepted} rejected{" "}
          <strong>{((100 * accepted) / records.length).toFixed(1)}%</strong>
        </p>
      </>
    ),
    stations: (
      <>
        <h3>
          Equipment status <small>4 signals</small>
        </h3>
        <ul>
          {stations.map(([label, status], index) => (
            <li key={label} data-blocked={status === "Blocked"}>
              <svg
                viewBox="0 0 24 24"
                strokeWidth="1.5"
                fill="none"
                stroke="currentColor"
                aria-hidden="true"
              >
                <path d={symbols[index]} />
              </svg>
              <span>{label}</span>
              <strong>{status}</strong>
            </li>
          ))}
        </ul>
      </>
    ),
    sequence: (
      <>
        <h3>Cycle checks</h3>
        <ol>
          {[
            ["Mode", state.mode],
            ["Inspection", latest.result],
            ["Outfeed", stations[2][1]],
            ["Drive", stations[3][1]],
            ["Cycle interval", cycleSeconds + " s"],
          ].map(([name, value], i) => (
            <li key={name}>
              <span>0{i + 1}</span>
              {name}
              <strong>{value}</strong>
            </li>
          ))}
        </ol>
      </>
    ),
  };
  return (
    <div className="inspection-workspace">
      {(layouts[palette] ?? layouts.Process).map((panel) => (
        <article
          key={panel}
          className={"instrument " + panel}
          style={{ gridArea: panel }}
        >
          {panels[panel]}
        </article>
      ))}
    </div>
  );
}
