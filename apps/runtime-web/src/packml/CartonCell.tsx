import { useEffect, useReducer, useState, type CSSProperties } from "react";
import {
  MachineFrame,
  StationHeader,
  projectPalettes,
  stationIcons,
} from "@openwebhmi/component-library";
import { themeProperties } from "@openwebhmi/protocol";
import { LegalSource } from "../modules/LegalSource";
import { Line } from "./Line";
import {
  states,
  stations,
  tools,
  step,
  initial,
  enabled,
  tags,
  type Frame,
  type Action,
} from "./model";
import "./packml.css";

const pages = [
  "Overview",
  "Sequence",
  "PackML",
  "Quality",
  "Alarms",
  "Diagnostics",
];
const icons = {
  ...stationIcons,
  PackML: "M12 3a9 9 0 1 0 9 9M12 3l-3 3m3-3L9 0M9 9l6 3-6 3Z",
};
const symbols: Record<Action, string> = {
  Reset: "M4 10a8 8 0 1 1 2 8M4 4v6h6",
  Start: "M6 3l14 9-14 9Z",
  Hold: "M6 4h4v16H6zM14 4h4v16h-4z",
  Unhold: "M4 4l12 8-12 8ZM20 4v16",
  Stop: "M5 5h14v14H5z",
  Clear: "M3 12l6 6L21 6",
  "Missing seal": "M3 7l9-4 9 4v10l-9 4-9-4ZM3 7l9 4 9-4M12 11v10M8 5l9 4v5",
  "Restore seal": "M4 12l5 5 11-11",
  "Drop air": "M4 17a9 9 0 1 1 16 0H4Zm8-4L7 9M12 6v2",
  "Restore air": "M4 17a9 9 0 1 1 16 0H4Zm8-4 5-4M12 6v2",
};
const appearance = themeProperties(
  projectPalettes.OpenWebHMI.light,
) as CSSProperties;
const inspection = ["Pending", "Pass", "Reject"];
function status(frame: Frame) {
  if (frame.airFault || [8, 9].includes(frame.state)) return "Faulted";
  if (frame.state === 6) return "Running";
  if ([4, 17].includes(frame.state)) return "Idle";
  if ([2, 5, 11].includes(frame.state)) return "Stopped";
  return states[frame.state];
}
function hint(f: Frame, offline: boolean) {
  if (f.airFault)
    return offline
      ? "Restore air before clearing the abort."
      : "Air pressure fault · F01";
  if (!offline && f.state === 2) return "Cell stopped";
  if (!offline)
    return f.indexing
      ? "Carrier indexing"
      : (tools[f.station - 1] ?? "Monitoring the controller");
  if (f.state === 9) return "Clear the abort, then reset the cell.";
  if (f.state === 11)
    return "Cycle held. Unhold to resume at the same position.";
  if (f.state === 2) return "Reset the cell to prepare a carton.";
  if (f.state === 4) return "Ready for Start.";
  if (f.state === 17)
    return (
      (f.inspection === 2 ? "Carton rejected. " : "Carton accepted. ") +
      "Reset to prepare the next carton."
    );
  if (f.indexing) return "Carrier indexing to " + stations[f.station];
  if (f.state !== 6) return "Transition in progress";
  return [
    "Metering a blank from the magazine",
    "Forming the carton around the mandrel",
    "Placing product into the open carton",
    "Closing flaps and checking the seal",
    "Routing carton to the " +
      (f.inspection === 1 ? "accept" : "reject") +
      " lane",
  ][f.station - 1];
}
function metrics(items: Record<string, string | number>) {
  return (
    <div className="pc-metrics">
      {Object.entries(items).map(([label, value]) => (
        <div key={label} data-metric={label}>
          <span>{label}</span>
          <strong>{value}</strong>
        </div>
      ))}
    </div>
  );
}
function Details({ frame: f, page }: { frame: Frame; page: string }) {
  const stroke = Math.min(f.phase, 200 - f.phase);
  const total = f.accepted + f.rejected;
  const track = stations[f.station - 1] ?? "Home";
  const phase = f.state === 2
    ? "Stopped"
    : !f.station
    ? "Home"
    : f.indexing
      ? "Indexing"
      : f.phase === 200
        ? "Retracted"
        : f.phase === 100
          ? "Extended"
          : f.phase < 100
            ? "Extending"
            : "Retracting";
  const primary = metrics({
    "Cartons sorted": total,
    Accepted: f.accepted,
    Rejected: f.rejected,
    "First pass yield": total
      ? ((100 * f.accepted) / total).toFixed(1) + "%"
      : "—",
  });
  const summary = metrics({
    "Feed axis": f.feed + " mm",
    "Carrier position": f.track + " mm",
    "Seal inspection": inspection[f.inspection],
    "Sorter X / Y": f.sortX + " / " + f.sortY + " mm",
  });
  const line = (
    <div className="pc-panel">
      <h3>
        Carton transport{" "}
        <span>
          {track} · {phase}
        </span>
      </h3>
      <Line frame={f} />
    </div>
  );
  switch (page) {
    case "Overview":
      return (
        <>
          {primary}
          {line}
          {summary}
        </>
      );
    case "Sequence":
      return (
        <>
          {line}
          <div className="pc-steps">
            {stations.map((station, i) => {
              const current = f.station === i + 1;
              const done = f.station > i + 1 || (current && f.phase === 200);
              return (
                <div key={station} data-active={current}>
                  <span>Station 0{i + 1}</span>
                  <strong>{station}</strong>
                  {tools[i]}
                  <progress
                    aria-label={station + " position"}
                    value={current ? stroke : 0}
                    max={100}
                  />
                  <b>
                    {current
                      ? phase + " · " + stroke + "%"
                      : f.mode
                        ? "Inactive"
                        : done
                          ? "Complete"
                          : "Waiting"}
                  </b>
                </div>
              );
            })}
          </div>
        </>
      );
    case "PackML":
      return (
        <div className="pc-panel">
          <h3>
            Unit lifecycle{" "}
            <span>
              State {f.state} · {states[f.state]}
            </span>
          </h3>
          {Object.entries({
            Production: [2, 15, 4, 3, 6, 16, 17],
            "Hold and resume": [6, 10, 11, 12, 6],
            "External suspension": [6, 13, 5, 14, 6],
            "Controlled stop": [7, 2],
            "Abort and recovery": [8, 9, 1, 2],
          }).map(([name, chain]) => (
            <div key={name} className="pc-route">
              <strong>{name}</strong>
              {chain.map((state, index) => (
                <span key={index} data-active={state === f.state}>
                  {states[state]}
                </span>
              ))}
            </div>
          ))}
        </div>
      );
    case "Quality":
      return (
        <>
          {primary}
          <div className="pc-panel">
            <h3>
              Seal inspection <span>{inspection[f.inspection]}</span>
            </h3>
            <p>
              Station 04 samples the seal at full extension. At least four of
              five bright samples select the accept lane. The result stays with
              this carton until reset.
            </p>
            <div className="pc-samples">
              {Array.from({ length: 5 }, (_, i) => (
                <span
                  key={i}
                  data-active={f.inspection !== 0 && i < f.bright}
                />
              ))}
            </div>
            <p>
              {f.inspection
                ? f.bright +
                  " of 5 bright samples · " +
                  (f.inspection === 1
                    ? "Accept lane (+120 mm)"
                    : "Reject lane (−120 mm)")
                : "Waiting for the closing platen."}
            </p>
            <p>Missing seal input · {f.missingSeal ? "Active" : "Off"}</p>
          </div>
        </>
      );
    case "Alarms":
      return (
        <div className="pc-panel">
          <h3>
            Active conditions <span>{f.airFault + f.lowStock} active</span>
          </h3>
          <p>
            <strong>F01 · Air pressure</strong> —{" "}
            {f.airFault
              ? "Active · Restore pressure before clearing the abort."
              : "Normal"}
          </p>
          <p>
            <strong>W01 · Blank magazine</strong> —{" "}
            {f.lowStock ? "Low stock · Refill the magazine." : "Normal"}
          </p>
          <p>Seal rejects are recorded under Quality.</p>
        </div>
      );
    default:
      return (
        <div className="pc-panel">
          <h3>
            Status words <span>Protocol {f.signature} · DINT</span>
          </h3>
          <div className="pc-registers">
            {tags.map((tag, index) => (
              <div key={tag}>
                <span>
                  {String(index).padStart(2, "0")} · cell/{tag}
                </span>
                <strong>{f[tag]}</strong>
              </div>
            ))}
          </div>
        </div>
      );
  }
}
interface CellProps {
  frame: Frame | null;
  source: string;
  user?: string;
  logout?: () => void;
  send?: (command: Action) => void;
}
export function CartonCell({ frame, source, user, logout, send }: CellProps) {
  const [page, select] = useState(0);
  const condition = frame ? status(frame) : "Unavailable";
  const alarms = frame ? String(frame.airFault + frame.lowStock) : "—";
  const mode = frame ? (frame.mode ? "Manual" : "Auto") : "—";
  const actions: Action[] = frame
    ? [
        frame.state === 9 ? "Clear" : "Reset",
        "Start",
        frame.state === 11 ? "Unhold" : "Hold",
        "Stop",
        frame.missingSeal ? "Restore seal" : "Missing seal",
        frame.airFault ? "Restore air" : "Drop air",
      ]
    : [];
  const state = frame ? states[frame.state] : "Unavailable";
  const home = location.protocol === "file:" ? "https://openwebhmi.com/" : "/";
  return (
    <main
      className="packml-cell"
      data-project-theme="OpenWebHMI"
      data-theme="light"
      style={appearance}
    >
      {send && (
        <header className="pc-tools">
          <a href={home} target="_top" aria-label="Back to OpenWebHMI">
            ← OpenWebHMI
          </a>
          <strong>Packaging machine</strong>
          <span>{source}</span>
        </header>
      )}
      <section>
        <MachineFrame
          title="PackML Carton Cell"
          badge={source}
          pages={pages}
          active={page}
          onSelect={select}
          icons={icons}
          alarms={alarms}
          status={condition}
          message={
            frame
              ? hint(frame, !!send)
              : "Waiting for valid status words and a changing heartbeat."
          }
          indicators={
            <>
              <span className="pill" data-state={condition}>
                {state}
              </span>
              <span role="status">
                {frame
                  ? hint(frame, !!send)
                  : "Waiting for valid status words and a changing heartbeat."}
              </span>
            </>
          }
          statusBar={
            <StationHeader
              title="PackML Carton Cell"
              state={condition}
              job="Folding carton"
              mode={mode}
              line={state}
              alarms={alarms}
              onAlarms={() => select(pages.indexOf("Alarms"))}
              badge={send ? undefined : source}
              session={user ? { name: user, roles: ["Viewer"] } : undefined}
              logout={logout}
            />
          }
          commands={
            send && frame ? (
              <>
                <div className="control-status">
                  <strong>Simulation controls</strong> ·{" "}
                  {frame.missingSeal
                    ? "Missing seal selected"
                    : "Standard seal selected"}
                </div>
                {actions.map((action) => (
                  <button
                    type="button"
                    key={action}
                    className={
                      "command-" + action.toLowerCase().replace(" ", "-")
                    }
                    disabled={!enabled(frame, action)}
                    onClick={() => send(action)}
                  >
                    <span className="ow-command-label">
                      <svg
                        aria-hidden="true"
                        viewBox="0 0 24 24"
                        width="24"
                        height="24"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="1.8"
                        strokeLinejoin="round"
                        strokeLinecap="round"
                      >
                        <path d={symbols[action]} />
                      </svg>
                      {action}
                    </span>
                  </button>
                ))}
              </>
            ) : (
              <span>Read-only monitoring · Machine commands unavailable</span>
            )
          }
          footer={
            <>
              <span>{source}</span>
              <span>{mode}</span>
              <span>{alarms} active alarms</span>
              {frame && <span>Protocol {frame.signature}</span>}
            </>
          }
        >
          {frame ? (
            <Details frame={frame} page={pages[page]} />
          ) : (
            <div className="pc-panel">
              <h3>Machine data unavailable</h3>
              <p>
                Check the gateway connection, the ADS mapping and the
                single-carton profile.
              </p>
            </div>
          )}
        </MachineFrame>
      </section>
      <LegalSource />
    </main>
  );
}
export function Preview() {
  const [frame, send] = useReducer(step, initial);
  useEffect(() => {
    const id = window.setInterval(() => send("tick"), 100);
    return () => window.clearInterval(id);
  }, []);
  return <CartonCell frame={frame} send={send} source="Browser simulation" />;
}
