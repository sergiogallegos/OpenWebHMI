import { Children, isValidElement, useEffect, useState } from "react";
import type { ComponentDefinition } from "../types";
import { MachineCommand } from "./MachineCommand";
import { ModeSelector } from "./Industrial";
import { DataGrid } from "./DataGrid";
import { tagValueToText } from "./shared";
import "./Operations.css";

interface BarProps {
  label: string;
  gap: number;
}
export const CommandBar: ComponentDefinition<BarProps> = {
  kind: "CommandBar",
  defaultProps: { label: "Machine commands", gap: 12 },
  propsSchema: {
    label: { type: "string", label: "Group name" },
    gap: { type: "number", label: "Button spacing" },
  },
  bindableProps: [],
  Render({ props, children, context }) {
    const items = Children.toArray(children);
    if (
      !items.length ||
      items.some(
        (item) =>
          !isValidElement(item) ||
          (item.type !== MachineCommand.Render &&
            item.type !== ModeSelector.Render),
      )
    )
      return <span>Add MachineCommand or ModeSelector controls.</span>;
    return (
      <div
        className={
          context.mode === "runtime" && context.simulation
            ? "ow-bar"
            : "ow-bar ow-command-grid"
        }
        role="group"
        aria-label={props.label}
        style={{ gap: Math.max(0, props.gap) }}
      >
        {items}
      </div>
    );
  },
};

export const OperatorSession: ComponentDefinition<{ showRoles: boolean }> = {
  kind: "OperatorSession",
  defaultProps: { showRoles: true },
  propsSchema: { showRoles: { type: "boolean", label: "Show roles at login" } },
  bindableProps: [],
  Render({ context, props }) {
    const session =
      context.mode === "runtime" && context.connected === true
        ? context.operatorSession
        : undefined;
    if (!session) return <span>Session unavailable</span>;
    return (
      <span className="ow-session">
        {context.mode === "runtime" && context.simulation ? "Simulated · " : ""}
        {session.name}
        {props.showRoles &&
          session.roles.length > 0 &&
          " · " + session.roles.join(", ")}
      </span>
    );
  },
};

function useClock() {
  const [, setTick] = useState(0);
  useEffect(() => {
    const timer = window.setInterval(() => setTick((tick) => tick + 1), 1000);
    return () => window.clearInterval(timer);
  }, []);
  return Date.now();
}
interface MonitorProps {
  tagPaths: string[];
  labels: string[];
  title: string;
}
export const IoMonitor: ComponentDefinition<MonitorProps> = {
  kind: "IoMonitor",
  defaultProps: { title: "I/O monitor", tagPaths: [], labels: [] },
  propsSchema: {
    title: { type: "string", label: "Title" },
    tagPaths: { type: "stringList", label: "Tag paths" },
    labels: { type: "stringList", label: "Channel names (in order)" },
  },
  bindableProps: [],
  Render({ props, context }) {
    const now = useClock();
    const paths = Array.isArray(props.tagPaths)
      ? props.tagPaths.filter((path) => typeof path === "string" && path.trim())
      : [];
    const offline = context.mode !== "runtime" || context.connected === false;
    if (!paths.length) return <span>Add I/O tag paths.</span>;
    return (
      <div className="ow-monitor">
        <table>
          <caption>{props.title}</caption>
          <thead>
            <tr>
              <th>Signal</th>
              <th>Value</th>
              <th>Quality</th>
              <th>Age</th>
            </tr>
          </thead>
          <tbody>
            {paths.map((path, index) => {
              const reading = offline ? undefined : context.liveValues?.[path];
              const quality = offline
                ? "offline"
                : (reading?.quality ?? "missing");
              const label = props.labels?.[index];
              return (
                <tr key={index}>
                  <th scope="row" title={path}>
                    {typeof label === "string" && label.trim() ? label : path}
                  </th>
                  <td>
                    {reading?.quality === "good"
                      ? tagValueToText(reading.value)
                      : "—"}
                  </td>
                  <td data-quality={quality}>{quality}</td>
                  <td>
                    {reading && reading.ts > 0 && reading.ts <= now
                      ? Math.floor((now - reading.ts) / 1000) + " s"
                      : "—"}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    );
  },
};

interface CameraProps {
  source: string;
  title: string;
  maxAgeSeconds: number;
  part?: string;
}
export const CameraViewer: ComponentDefinition<CameraProps> = {
  kind: "CameraViewer",
  defaultProps: {
    source: "inspection",
    title: "Inspection camera",
    maxAgeSeconds: 15,
  },
  propsSchema: {
    source: { type: "string", label: "Host camera ID" },
    title: { type: "string", label: "Camera name" },
    maxAgeSeconds: { type: "number", label: "Maximum frame age (seconds)" },
    part: { type: "string", label: "Expected part ID" },
  },
  bindableProps: ["part"],
  Render({ context, props, bindings }) {
    const now = useClock();
    const camera =
      context.mode === "runtime" && context.connected === true
        ? context.cameras?.get(props.source)
        : undefined;
    const frame = camera?.frame;
    const part = bindings.part;
    const expected =
      part?.quality === "good" && part.value.type === "string"
        ? part.value.value.trim()
        : undefined;
    const age = frame ? now - frame.capturedAt : NaN;
    const limit = props.maxAgeSeconds * 1000;
    function problem() {
      if (
        !frame ||
        !Number.isFinite(age) ||
        age < 0 ||
        !Number.isFinite(limit) ||
        limit <= 0
      )
        return "Camera unavailable";
      if (age >= limit) return "Stale frame";
      if ("part" in bindings) {
        if (!expected) return "Part unavailable";
        if (expected !== frame.part) return "Part mismatch";
      }
      return "";
    }
    const error = problem();
    return (
      <figure className="ow-camera">
        <figcaption>
          {props.title}
          {context.mode === "runtime" && context.simulation && " · Simulated"}
          {camera?.refresh && (
            <button type="button" onClick={camera.refresh}>
              Refresh
            </button>
          )}
        </figcaption>
        {error || !frame ? (
          <div role="status">{error}</div>
        ) : (
          <>
            <div role="img" aria-label={props.title + " · " + frame.part}>
              {frame.image}
            </div>
            <footer>
              {frame.part} · {Math.floor(age / 1000)} s ago{" "}
              <strong>Device result · {frame.result ?? "Unavailable"}</strong>
            </footer>
          </>
        )}
      </figure>
    );
  },
};

const results = ["Pass", "Reject", "Fail", "Pending"];
function parseRecords(value: string) {
  try {
    const rows: unknown = JSON.parse(value);
    if (
      Array.isArray(rows) &&
      rows.every(
        (row) =>
          row &&
          ["time", "part", "model", "mode", "result"].every(
            (key) => typeof row[key] === "string" && row[key].trim(),
          ) &&
          results.includes(row.result),
      )
    )
      return rows as Record<string, string>[];
  } catch {
    return undefined;
  }
}
interface InspectionProps {
  rows?: string;
  pageSize: number;
  showFilters: boolean;
}
export const InspectionTable: ComponentDefinition<InspectionProps> = {
  kind: "InspectionTable",
  defaultProps: { pageSize: 7, showFilters: true },
  propsSchema: {
    rows: { type: "string", label: "Inspection records (JSON binding)" },
    pageSize: { type: "number", label: "Rows per page" },
    showFilters: { type: "boolean", label: "Show filters and counts" },
  },
  bindableProps: ["rows"],
  Render({ props, bindings, context }) {
    const [result, setResult] = useState("");
    const [part, setPart] = useState("");
    const source = bindings.rows;
    const records =
      context.mode === "runtime" &&
      context.connected !== false &&
      source?.quality === "good" &&
      source.value.type === "string"
        ? parseRecords(source.value.value)
        : undefined;
    if (!records)
      return <div role="status">Inspection records unavailable</div>;
    const rows = props.showFilters
      ? records.filter(
          (row) =>
            (!result || row.result === result) &&
            row.part.toLowerCase().includes(part.trim().toLowerCase()),
        )
      : records;
    const passed = rows.filter((row) => row.result === "Pass").length;
    const pending = rows.filter((row) => row.result === "Pending").length;
    return (
      <div className="ow-inspections">
        {props.showFilters && (
          <div className="ow-filters">
            <input
              type="search"
              aria-label="Find part"
              placeholder="Find part"
              value={part}
              onChange={(event) => setPart(event.target.value)}
            />
            <select
              aria-label="Filter result"
              value={result}
              onChange={(event) => setResult(event.target.value)}
            >
              <option value="">All results</option>
              {results.map((name) => (
                <option key={name}>{name}</option>
              ))}
            </select>
            <span role="status">
              {rows.length} records · {passed} passed ·{" "}
              {rows.length - passed - pending} failed · {pending} pending
            </span>
          </div>
        )}
        <DataGrid.Render
          key={JSON.stringify([part, result, rows.length, props.pageSize])}
          context={context}
          bindings={{}}
          props={{
            rows,
            pageSize: Math.max(1, Math.floor(props.pageSize)),
            sortDirection: "asc",
            columns: [
              { key: "time", label: "Cell time", type: "string" },
              { key: "part", label: "Part ID", type: "string" },
              { key: "model", label: "Product", type: "string" },
              { key: "mode", label: "Mode", type: "string" },
              { key: "result", label: "Result", type: "string" },
            ],
          }}
        />
      </div>
    );
  },
};
