import {
  cycleSeconds,
  type initial,
} from "../../../../examples/projects/automated-cell-1/simulation";
import { InspectionFrame } from "./InspectionFrame";
import "./inspection.css";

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
type Panel =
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
  Sky: ["sequence", "vision", "yield", "shift"],
  Lime: ["stations", "yield", "quality", "shift"],
  Steel: ["line", "shift", "yield", "stations"],
  Slate: ["yield", "shift", "trace", "quality", "stations"],
  Glacier: ["stations", "sequence", "yield", "shift"],
  Harbor: ["line", "trace", "shift"],
  Tide: ["yield", "shift", "quality"],
  Reef: ["stations", "yield", "shift", "trace"],
  Cobalt: ["shift", "trace", "vision", "sequence"],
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

function YieldDial({ value }: { value: number }) {
  return (
    <svg viewBox="0 0 240 176" aria-label="Shift yield dial" role="img">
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
        style={{ stroke: "var(--ink)" }}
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
        fontSize="37"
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
        FIRST PASS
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
}
export function InspectionOverview({ palette, state }: InspectionProps) {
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
  const panels = {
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
        <h3>Shift performance</h3>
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
          Last inspection <strong>{latest.part}</strong> · {latest.result}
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
