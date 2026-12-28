import { useState, type CSSProperties, type ReactNode } from "react";
import { LegalSource } from "../modules/LegalSource";
import palettes from "../../../../packages/component-library/src/project-palettes.json";
import { Diagram } from "./Diagram";
import {
  instruments,
  limit,
  tags,
  type PlantState,
  type PlantTag,
} from "./model";
import "./plant.css";

const palette = palettes.Process.light;
const colors = Object.fromEntries(
  Object.entries(palette).map(([name, value]) => ["--process-" + name, value]),
) as CSSProperties;
const metrics: PlantTag[] = [
  "supply",
  "returnTemp",
  "flow",
  "pressure",
  "load",
];
const clock = (time: number) => new Date(time).toLocaleTimeString("en-GB");
const reading = (value: number | null, tag: PlantTag) =>
  value === null ? "—" : value.toFixed(instruments[tag][2] === "°C" ? 1 : 0);
function Trend({
  state,
  tag,
  small = false,
}: {
  state: PlantState;
  tag: PlantTag;
  small?: boolean;
}) {
  const points = state.history.flatMap(({ time, values }, index) =>
    values[tag] === null ? [] : [{ time, value: values[tag], index }],
  );
  const range = points.map((p) => p.value);
  if (!small && tag === "supply") range.push(limit);
  const low = Math.floor(Math.min(...range)),
    high = Math.max(low + 1, Math.ceil(Math.max(...range)));
  if (points.length < 2)
    return <span className="waiting">Collecting data</span>;
  const width = small ? 130 : 820,
    height = small ? 34 : 250;
  const x = (time: number) => width * (1 - (state.time - time) / 300000);
  const y = (value: number) => height - ((value - low) * height) / (high - low);
  const path = points
    .map(
      ({ time, value, index }, position) =>
        (position === 0 || index !== points[position - 1].index + 1 ||
          time - points[position - 1].time > 2000 ? "M" : "L") +
        x(time).toFixed(1) +
        " " +
        y(value).toFixed(1),
    )
    .join(" ");
  return (
    <svg
      viewBox={small ? "0 -2 130 38" : "-65 -20 910 310"}
      className={small ? "spark" : "plot"}
      role="img"
      aria-label={instruments[tag][1] + " · last five minutes"}
    >
      {!small &&
        [0, 1, 2, 3, 4].map((index) => (
          <g key={index}>
            <path
              d={"M0 " + (height * index) / 4 + "h" + width}
              stroke="#b7bec2"
            />
            <text x={-12} y={5 + (height * index) / 4} textAnchor="end">
              {(high - ((high - low) * index) / 4).toFixed(1)}
            </text>
            <text
              x={(width * index) / 4}
              y={height + 28}
              textAnchor={
                index === 0 ? "start" : index === 4 ? "end" : "middle"
              }
            >
              {clock(state.time - 300000 + 75000 * index)}
            </text>
          </g>
        ))}
      {!small && tag === "supply" && (
        <path
          d={"M0 " + y(limit) + "h" + width}
          stroke="#985600"
          strokeDasharray="7 4"
          strokeWidth="2"
        />
      )}
      <path
        d={path}
        stroke="currentColor"
        fill="none"
        strokeWidth={small ? 1.6 : 2.3}
        strokeLinejoin="round"
      />
    </svg>
  );
}
function exportHistory(state: PlantState) {
  const csv = [
    "Time (UTC)," + tags.map((tag) => instruments[tag].join(" ")).join(","),
    ...state.history.map(({ time, values }) =>
      [new Date(time).toISOString(), ...tags.map((tag) => values[tag])].join(
        ",",
      ),
    ),
  ].join("\r\n");
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([csv], { type: "text/csv" }));
  a.download = "north-loop-" + state.time + ".csv";
  a.click();
  URL.revokeObjectURL(a.href);
}
const pages = ["Overview", "Trends", "Instruments", "Events"] as const;
export function Plant({
  state,
  source,
  action,
  demo = false,
}: {
  state: PlantState;
  source: string;
  action: ReactNode;
  demo?: boolean;
}) {
  const [showDrawing, toggleDrawing] = useState(false);
  const [page, show] = useState<(typeof pages)[number]>("Overview");
  const [selected, choose] = useState<PlantTag>("supply");
  function select(tag: PlantTag) {
    choose(tag);
    show("Trends");
  }
  const current = state.values;
  const good = tags.filter((key) => current[key] !== null).length;
  const message =
    current.supply === null
      ? "Supply unavailable"
      : state.high
        ? "High supply · above 22 °C"
        : good < tags.length
          ? "Partial data"
          : "Within supply limit";
  return (
    <div className="cooling" style={colors}>
      <header>
        {demo && (
          <a
            href={location.protocol === "file:" ? "https://openwebhmi.com/" : "/"}
            aria-label="Back to OpenWebHMI"
          >
            ← OpenWebHMI
          </a>
        )}
        <svg
          width="34"
          height="34"
          viewBox="0 0 32 32"
          fill="none"
          stroke="currentColor"
          strokeWidth="2.3"
          aria-hidden="true"
        >
          <path d="M16 2v28M4 9l24 14M4 23L28 9M11 5l5 5 5-5M11 27l5-5 5 5M4 15l7-2-2-7M28 17l-7 2 2 7M4 17l7 2-2 7M28 15l-7-2 2-7" />
        </svg>
        <strong>North Loop</strong>
        <span>Data center cooling</span>
        <div className="source">{source}</div>
        {action}
        <time>{clock(state.time)}</time>
      </header>
      <nav aria-label="Plant views">
        {pages.map((name) => (
          <button
            key={name}
            aria-current={page === name ? "page" : undefined}
            onClick={() => show(name)}
          >
            {name}
            {name === "Events" && " · " + state.events.length}
          </button>
        ))}
        <button
          className="condition"
          data-alert={state.high || good < tags.length}
          onClick={() => show("Events")}
        >
          <span aria-live="polite">{message}</span>
        </button>
      </nav>
      <main>
        <div className="metrics">
          {metrics.map((tag) => (
            <button
              key={tag}
              data-tag={tag}
              onClick={() => select(tag)}
              data-high={tag === "supply" && current.supply !== null && state.high}
            >
              <span>{instruments[tag][1]}</span>
              <strong>
                {reading(current[tag], tag)}{" "}
                <small>{instruments[tag][2]}</small>
              </strong>
              <Trend small state={state} tag={tag} />
            </button>
          ))}
        </div>
        {page === "Overview" ? (
          <section className="schematic" data-drawing={showDrawing}>
            <button
              className="mobile-toggle"
              onClick={() => toggleDrawing(!showDrawing)}
            >
              {showDrawing ? "Show equipment list" : "Show process diagram"}
            </button>
            <div className="equipment">
              {tags.map((tag) => (
                <button key={tag} data-tag={tag} onClick={() => select(tag)}>
                  <span>
                    {instruments[tag][1]}
                    <small>{instruments[tag][0]}</small>
                  </span>
                  <Trend small state={state} tag={tag} />
                  <b>
                    {reading(current[tag], tag)} {instruments[tag][2]}
                  </b>
                </button>
              ))}
            </div>
            <div className="drawing">
              <Diagram values={current} onSelect={select} />
            </div>
          </section>
        ) : (
          <section className="detail">
            {page === "Trends" && (
              <>
                <div className="toolbar">
                  <label>
                    Instrument{" "}
                    <select
                      value={selected}
                      onChange={(event) =>
                        choose(event.target.value as PlantTag)
                      }
                    >
                      {tags.map((tag) => (
                        <option key={tag} value={tag}>
                          {instruments[tag][0]} · {instruments[tag][1]}
                        </option>
                      ))}
                    </select>
                  </label>
                  <strong>
                    {reading(current[selected], selected)}{" "}
                    {instruments[selected][2]}
                  </strong>
                  <button onClick={() => exportHistory(state)}>
                    Export all CSV
                  </button>
                </div>
                <Trend state={state} tag={selected} />
                <p>
                  Last 5 minutes · Local time · Gaps indicate missing
                  measurements.{" "}
                  {selected === "supply" &&
                    "The dashed line marks the 22 °C high limit."}
                </p>
              </>
            )}
            {page === "Instruments" && (
              <>
                <h2>Instrument index</h2>
                <div className="index">
                  {tags.map((tag) => (
                    <button key={tag} data-tag={tag} onClick={() => select(tag)}>
                      <b>{instruments[tag][0]}</b>
                      <span>
                        {instruments[tag][1]}
                        <small>plant/{tag}</small>
                      </span>
                      <strong>
                        {current[tag] === null
                          ? "Unavailable"
                          : reading(current[tag], tag) +
                            " " +
                            instruments[tag][2]}
                      </strong>
                    </button>
                  ))}
                </div>
              </>
            )}
            {page === "Events" && (
              <>
                <h2>Supply events</h2>
                <p>
                  TT-201 · High above {limit} °C · Last 100 changes observed in
                  this browser session.
                </p>
                {state.events.length === 0 ? (
                  <p>No changes recorded.</p>
                ) : (
                  <ol>
                    {state.events.map((event, index) => (
                      <li key={index}>
                        <time>{clock(event.time)}</time>
                        {event.text}
                        <strong>{reading(event.value, "supply")} °C</strong>
                      </li>
                    ))}
                  </ol>
                )}
              </>
            )}
          </section>
        )}
        <div className="status">
          <span>{good} / 13 measurements available</span>
          <span>
            {page === "Overview"
              ? "Select a reading to inspect its trend"
              : "North Loop · Hall 01"}
          </span>
          <b>OpenWebHMI</b>
        </div>
      </main>
      <LegalSource />
    </div>
  );
}
