import {
  catalogProfile,
  starterFilename,
} from "../../../../examples/machine-profiles/catalog";
import { useState, useEffect, useReducer } from "react";
import type { CSSProperties, ReactNode } from "react";
import {
  themeProperties,
  type ThemeMode,
  type ComponentNode,
  type View,
} from "@openwebhmi/protocol";
import {
  MachineFrame,
  StationControls,
  StationHeader,
  stationIcons,
  ControlStatus,
  projectPalettes,
  MachineCommand,
  type BoundValue,
} from "@openwebhmi/component-library";
import diagnostics from "../../../../examples/projects/automated-cell-1/views/diagnostics.json";
import machine from "../../../../examples/projects/automated-cell-1/views/machine.json";
import home from "../../../../examples/projects/automated-cell-1/views/home.json";
import history from "../../../../examples/projects/automated-cell-1/views/history.json";
import { ViewRenderer } from "../ViewRenderer";
import { LegalSource } from "../modules/LegalSource";
import {
  InspectionOverview,
  overviewIcons,
  ProductionHeader,
  workspaceTitles,
} from "./InspectionOverview";
import { Performance, startRun, trackRun, type Run } from "./Performance";
import { ManualTools, StationSequence } from "./ManualTools";
import { InspectionFrame } from "./InspectionFrame";
import { Configuration, defaultProfile, feedback } from "./Configuration";
import "./alarms.css";

import {
  alarmHistoryLimit,
  demoOperator,
  initial,
  snapshot,
  transition,
  enabled,
  blockedReason,
  type Command,
} from "../../../../examples/projects/automated-cell-1/simulation";

const localAlarmTime = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hourCycle: "h23",
});

function AlarmTime({ time }: { time: number }) {
  return (
    <time dateTime={new Date(time).toISOString()}>
      {localAlarmTime.format(time)}
    </time>
  );
}

function SimulationAlarms({
  state,
  message,
  canOperate,
  acknowledge,
}: {
  state: typeof initial;
  message: string;
  canOperate: boolean;
  acknowledge: () => void;
}) {
  const { fault, alarmHistory, acknowledged } = state;
  const activation = alarmHistory.find(
    (event) => event.transition === "Activated",
  );
  return (
    <>
      <article className="cell-alarms">
        <h3>
          Active alarms <small>{fault ? "1 active" : "0 active"}</small>
        </h3>
        {fault && activation ? (
          <div className="alarm-current">
            <div>
              <strong>A01 · Outfeed obstruction</strong>
              <span>
                Since <AlarmTime time={activation.time} /> ·{" "}
                {acknowledged ? "Acknowledged" : "Unacknowledged"}
              </span>
              <span>{message}</span>
            </div>
            <button
              type="button"
              disabled={!canOperate || !enabled(state, "Acknowledge")}
              onClick={acknowledge}
            >
              Acknowledge
            </button>
          </div>
        ) : (
          <p>
            No active alarms. Use Simulate jam to exercise the fault sequence.
          </p>
        )}
      </article>
      <article className="cell-alarms">
        <h3>
          Alarm history{" "}
          <small>Latest {alarmHistoryLimit} events · This session</small>
        </h3>
        {alarmHistory.length ? (
          <div className="alarm-events">
            <table aria-label="Alarm history">
              <thead>
                <tr>
                  <th>Local time</th>
                  <th>Event</th>
                  <th>Alarm</th>
                  <th>Part</th>
                  <th>Source</th>
                </tr>
              </thead>
              <tbody>
                {alarmHistory.map((event, index) => (
                  <tr key={index}>
                    <td>
                      <AlarmTime time={event.time} />
                    </td>
                    <th scope="row">{event.transition}</th>
                    <td>Outfeed obstruction</td>
                    <td>{event.part}</td>
                    <td>
                      {event.transition === "Activated"
                        ? "Simulation"
                        : demoOperator}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        ) : (
          <p>No alarm events this session.</p>
        )}
      </article>
    </>
  );
}

function section(id: string, title: string): View {
  const view = machine as View;
  const pending: ComponentNode[] = [view.root];
  for (const node of pending) {
    if (node.id === id) return { ...view, id, title, root: node };
    pending.push(...node.children);
  }
  throw new Error("Missing machine section " + id);
}
const operator = section("operator", "Instructions");
const controls = section("controls", "Command controls");
const session = section("session", "Operator");
const monitor = section("monitor", "Signals");
const camera = section("camera", "Camera image");
const equipment = section("equipment", "Equipment");
const result = section("result", "Inspection result");

const icons = {
  Overview: "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
  "Manual tools": stationIcons["Manual tools"],
  Performance: "M3 3v18h18 M7 16v-4m5 4V6m5 10V9",
  History: "M3 12a9 9 0 1 1 3 6.7 M3 5v7h7 M12 7v5l4 2",
  Camera: "M3 7h4l2-3h6l2 3h4v13H3z M16 13a4 4 0 1 1-8 0 4 4 0 1 1 8 0",
  Diagnostics: "M2 12h5l3-8 4 16 3-8h5",
  Configuration:
    "M3 6h6m4 0h8M3 12h11m4 0h3M3 18h3m4 0h11 M13 6a2 2 0 1 1-4 0 2 2 0 1 1 4 0 M18 12a2 2 0 1 1-4 0 2 2 0 1 1 4 0 M10 18a2 2 0 1 1-4 0 2 2 0 1 1 4 0",
  Alarms: "M4 17h16l-2-4V9a6 6 0 0 0-12 0v4z M10 20q2 2 4 0",
};
type Page = keyof typeof icons;
function actionId(name: string) {
  return "machine." + name.toLowerCase().replace(" ", "-");
}
function bound(value: string | number): BoundValue {
  return {
    value:
      typeof value === "string"
        ? { type: "string", value }
        : { type: "real", value },
    quality: "good",
    ts: Date.now(),
  };
}
function RecentQuality({ records }: { records: typeof initial.records }) {
  const accepted = records.filter((record) => record.result === "Pass").length;
  const lastReject = records.findIndex((record) => record.result === "Reject");
  const streak = lastReject === -1 ? records.length : lastReject;
  return (
    <section className="recent-quality" aria-label="Recent quality">
      <div className="quality-summary">
        <div>
          <span>Recent yield</span>
          <strong>{((100 * accepted) / records.length).toFixed(1)}%</strong>
        </div>
        <div>
          <span>Passed</span>
          <strong>{accepted}</strong>
        </div>
        <div>
          <span>Rejects</span>
          <strong>{records.length - accepted}</strong>
        </div>
      </div>
      <div>
        <div className="quality-label">
          <b>Last {records.length} inspections</b>
          <span>Newest →</span>
        </div>
        <div
          className="quality-strip"
          role="img"
          aria-label={
            lastReject === -1
              ? "All parts passed"
              : "Rejected parts: " +
                records
                  .filter((record) => record.result === "Reject")
                  .map((record) => record.part)
                  .join(", ")
          }
        >
          {records
            .slice()
            .reverse()
            .map((record) => (
              <span
                key={record.part}
                title={
                  record.part + " · " + record.result + " · " + record.time
                }
                data-result={record.result}
              >
                {record.result === "Reject" ? "×" : ""}
              </span>
            ))}
        </div>
        <div className="quality-label">
          <span>
            {streak} consecutive {streak === 1 ? "pass" : "passes"}
          </span>
          <span>
            {lastReject === -1
              ? "No rejects in window"
              : "Last reject · " + records[lastReject].part}
          </span>
        </div>
      </div>
    </section>
  );
}

interface DemoPreviewProps {
  children: ReactNode;
  name: string;
  setName: (name: string) => void;
}
function DemoPreview({ children, name, setName }: DemoPreviewProps) {
  const [mode, setMode] = useState<ThemeMode>(() => {
    const mode = new URLSearchParams(location.search).get("mode");
    return mode === "light" || mode === "dark"
      ? mode
      : projectPalettes[name].mode;
  });
  const [fullscreenDenied, setFullscreenDenied] = useState(false);
  const theme = projectPalettes[name];
  const home = location.protocol === "file:" ? "https://openwebhmi.com/" : "/";
  return (
    <main
      className="demo-preview"
      data-project-theme={name}
      data-theme={mode}
      style={themeProperties(theme[mode]) as CSSProperties}
    >
      <div
        className="demo-tools"
        role="group"
        aria-label="Demo navigation and appearance"
      >
        <a href={home} aria-label="Back to OpenWebHMI">
          ← <span>OpenWebHMI</span>
          <span>Home</span>
        </a>
        <label>
          <span>Theme</span>
          <select
            aria-label="Project theme"
            value={name}
            onChange={(event) => setName(event.currentTarget.value)}
          >
            {Object.keys(projectPalettes).map((key) => (
              <option key={key} value={key}>
                {key}
              </option>
            ))}
          </select>
        </label>
        <select
          aria-label="Theme mode"
          value={mode}
          onChange={(event) =>
            setMode(event.currentTarget.value === "dark" ? "dark" : "light")
          }
        >
          <option value="light">Light</option>
          <option value="dark">Dark</option>
        </select>
        {location.pathname === "/play/" &&
          /^https?:$/.test(location.protocol) && (
            <a
              className="starter-download"
              aria-label="Download offline demo ZIP"
              href="/OpenWebHMI-demo.zip"
              download
            >
              ZIP
            </a>
          )}
        <a
          className="starter-download"
          aria-label="Download Designer starter"
          title="Import in Designer → New machine → Identity → Use a custom profile"
          download={starterFilename(name, mode)}
          href={
            "data:application/json;charset=utf-8," +
            encodeURIComponent(
              JSON.stringify(catalogProfile(name, mode), null, 2),
            )
          }
        >
          <svg
            width="18"
            height="18"
            viewBox="0 0 24 24"
            aria-hidden="true"
            stroke="currentColor"
            strokeWidth="2"
            fill="none"
          >
            <path d="M12 2v13m-6-6 6 6 6-6M4 15v6h16v-6" />
          </svg>
          <span>Designer profile JSON</span>
        </a>
        {document.fullscreenEnabled && (
          <button
            className="enter-fullscreen"
            onClick={(event) => {
              const preview = event.currentTarget.closest("main");
              setFullscreenDenied(false);
              preview
                ?.requestFullscreen()
                .catch(() => setFullscreenDenied(true));
            }}
          >
            Full screen
          </button>
        )}
        {fullscreenDenied && <span role="status">Full screen unavailable</span>}
      </div>
      {children}
      <button
        className="exit-fullscreen"
        onClick={() => document.exitFullscreen()}
      >
        Exit full screen
      </button>
    </main>
  );
}

interface CellProps {
  local?: boolean;
}
export function Cell({ local = false }: CellProps) {
  const [palette, setPalette] = useState(() => {
    const requested = new URLSearchParams(location.search).get("theme");
    return requested && Object.hasOwn(projectPalettes, requested)
      ? requested
      : "OpenWebHMI";
  });
  const [profile, setProfile] = useState(defaultProfile);
  const [role, setRole] = useState<"Operator" | "Viewer" | null>("Operator");
  const canOperate = role === "Operator";
  const [{ state, capturedAt, run }, dispatch] = useReducer(
    (
      previous: { state: typeof initial; capturedAt: number; run: Run },
      event: { name: Command | "refresh"; time: number },
    ) => {
      if (event.name === "refresh")
        return { ...previous, capturedAt: event.time };
      const state = transition(previous.state, event.name, event.time);
      return {
        state,
        run: trackRun(previous.run, previous.state, state, event.time),
        capturedAt:
          state.records === previous.state.records
            ? previous.capturedAt
            : event.time,
      };
    },
    initial,
    (state) => ({ state, capturedAt: Date.now(), run: startRun(Date.now()) }),
  );
  const send = (name: Command | "refresh") => {
    if (
      canOperate ||
      name === "advance" ||
      name === "vision timeout" ||
      name === "refresh"
    )
      dispatch({ name, time: Date.now() });
  };
  const [page, setPage] = useState<Page>(
    () =>
      (Object.keys(icons) as Page[]).find(
        (name) =>
          name.toLowerCase().replace(" ", "-") ===
          new URLSearchParams(window.location.search).get("screen"),
      ) ?? "Overview",
  );
  const { running, fault, mode, records } = state;
  useEffect(() => {
    if (!running) return;
    const timer = window.setInterval(() => send("advance"), 1000);
    return () => window.clearInterval(timer);
  }, [running]);
  useEffect(() => {
    if (!state.devices.vision) return;
    const timer = window.setTimeout(() => send("vision timeout"), 2000);
    return () => window.clearTimeout(timer);
  }, [state.devices.vision]);
  const { status, message, values } = snapshot(state);
  const signal = (value: boolean): BoundValue => ({
    value: { type: "bool", value },
    quality: "good",
    ts: Date.now(),
  });
  const actions = new Map(
    (["Start", "Stop", "Manual", "Auto", "Single cycle", "Reset"] as const).map(
      (name) => [actionId(name), { request: () => send(name) }],
    ),
  );
  if (!canOperate) actions.clear();
  if (!role)
    return (
      <main className="demo-login">
        <section>
          <h1>Automated Cell 1</h1>
          <p>Choose a simulation role. The cycle continues while signed out.</p>
          <button onClick={() => setRole("Viewer")}>Sign in as Viewer</button>
          <button onClick={() => setRole("Operator")}>
            Sign in as Operator
          </button>
          <p>
            Viewer can inspect and report. Operator can also control the
            simulation. Real accounts require the gateway.
          </p>
        </section>
      </main>
    );
  const runtime = {
    projectTheme: palette,
    projectId: "automated-cell-1",
    simulation: true,
    operatorSession: {
      name: canOperate ? demoOperator : "Demo viewer",
      roles: [role],
    },
    cameras: new Map([
      [
        "inspection",
        {
          frame: {
            capturedAt,
            part: records[0].part,
            result: records[0].result,
            image: (
              <InspectionFrame rejected={records[0].result === "Reject"} />
            ),
          },
          refresh: () => send("refresh"),
        },
      ],
    ]),
    connected: true,
    machineActions: actions,
    boundValues: Object.fromEntries(
      Object.entries(values).map(([path, value]) => [
        path,
        typeof value === "boolean" ? signal(value) : bound(value),
      ]),
    ),
    onWriteTag: () => {},
    onReadHistory: async () => [],
    onSubscribeAlarms: () => () => {},
    onAckAlarm: () => {},
  };
  if (new URLSearchParams(window.location.search).get("screen") === "layout") {
    return (
      <DemoPreview name={palette} setName={setPalette}>
        <ViewRenderer {...runtime} view={machine as View} />
        <LegalSource />
      </DemoPreview>
    );
  }
  const scenario = fault === "jam" ? "Clear jam" : "Simulate jam";
  const latest = records[0];
  const pages = Object.keys(icons) as Page[];
  const styled = palette !== "OpenWebHMI" && palette !== "Process";
  const station = palette === "OpenWebHMI";
  return (
    <DemoPreview name={palette} setName={setPalette}>
      <section className="cell-simulation">
        <MachineFrame
          title="Automated Cell 1"
          statusBar={
            station ? (
              <StationHeader
                state={status}
                title="Offline simulation"
                job={latest.model}
                mode={mode}
                line={
                  fault === "jam"
                    ? "Outfeed blocked"
                    : fault
                      ? "Reset required"
                      : running
                        ? "Cycle active"
                        : "Idle"
                }
                alarms={fault ? "1" : "0"}
                onAlarms={() => setPage("Alarms")}
                session={runtime.operatorSession}
                logout={() => setRole(null)}
              />
            ) : styled ? (
              <ProductionHeader
                state={state}
                onAlarms={() => setPage("Alarms")}
              />
            ) : undefined
          }
          pageTitle={
            styled ? (
              <>
                <small>Automated Cell 1 · Shift A / {page}</small>
                {page === "Overview" ? workspaceTitles[palette] : page}
              </>
            ) : undefined
          }
          badge="Offline simulation"
          shift="Shift A"
          clock={latest.time}
          pages={pages}
          icons={station ? icons : { ...icons, ...overviewIcons(palette) }}
          active={pages.indexOf(page)}
          onSelect={(index) => setPage(pages[index])}
          alarms={fault ? "1" : "0"}
          status={status}
          message={message}
          indicators={
            styled ? (
              <span role={fault ? "alert" : "status"} className="line-note">
                {message}
              </span>
            ) : (
              <ViewRenderer {...runtime} view={operator} />
            )
          }
          commands={
            <StationControls.Provider value={station}>
              {station && <ControlStatus connected actions={actions} />}
              <ViewRenderer {...runtime} view={controls} />
              <MachineCommand.Render
                props={{
                  ...MachineCommand.defaultProps,
                  label: "Reset",
                  action: actionId("Reset"),
                  blockedReason: blockedReason(state, "Reset"),
                }}
                bindings={{
                  permitted: signal(enabled(state, "Reset")),
                  actual: signal(false),
                }}
                context={{
                  mode: "runtime",
                  connected: true,
                  machineActions: actions,
                  onWriteTag: runtime.onWriteTag,
                }}
              />
              <i />
              <button
                className="scenario"
                disabled={!canOperate || !enabled(state, scenario)}
                onClick={() => send(scenario)}
              >
                <span className="ow-command-label">
                  {station && (
                    <svg
                      aria-hidden="true"
                      width="22"
                      height="22"
                      viewBox="0 0 24 24"
                      fill="none"
                      stroke="currentColor"
                      strokeWidth="1.8"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                    >
                      <path
                        d={
                          fault === "jam"
                            ? "M4 12l5 5L20 6"
                            : stationIcons.Alarms
                        }
                      />
                    </svg>
                  )}
                  {scenario}
                </span>
              </button>
            </StationControls.Provider>
          }
          footer={
            <>
              <span className="healthy">Local simulator</span>
              <span>Mode · {mode}</span>
              <span>{fault ? "1 active alarm" : "No active alarms"}</span>
              <a
                className="cell-feedback"
                href={feedback}
                target="_blank"
                rel="noreferrer"
              >
                Give feedback ↗
              </a>
              {!station && (
                <button onClick={() => setRole(null)}>Log out</button>
              )}
              <ViewRenderer {...runtime} view={session} />
            </>
          }
          extra={
            <details>
              <summary>License and source</summary>
              <LegalSource />
            </details>
          }
        >
          {page === "Overview" && palette !== "OpenWebHMI" && (
            <InspectionOverview
              palette={palette}
              state={state}
              navigate={setPage}
            />
          )}
          {((page === "Overview" && palette === "OpenWebHMI") ||
            page === "History") && (
            <div className={page === "Overview" ? "metrics" : "records"}>
              <ViewRenderer
                {...runtime}
                view={(page === "Overview" ? home : history) as View}
              />
            </div>
          )}
          {page === "Manual tools" && (
            <ManualTools state={state} send={send} canOperate={canOperate} />
          )}
          {page === "Overview" && station && (
            <StationSequence
              state={state}
              open={() => setPage("Manual tools")}
            />
          )}
          {page === "Overview" && palette === "OpenWebHMI" && (
            <div className="layout">
              <article>
                <h3>
                  Inspection quality <small>Rotor R4</small>
                </h3>
                <RecentQuality records={records} />
                <ViewRenderer {...runtime} view={result} />
              </article>
              <article>
                <h3>Equipment</h3>
                <ViewRenderer {...runtime} view={equipment} />
                <button
                  className="details"
                  onClick={() => setPage("Diagnostics")}
                >
                  View diagnostics →
                </button>
              </article>
            </div>
          )}
          {page === "Performance" && (
            <Performance run={run} running={running} />
          )}
          {page === "History" && (
            <p>
              Last 35 simulated inspections · Select a column to sort. Reload to
              restore the sample shift.
            </p>
          )}
          {page === "Camera" && <ViewRenderer {...runtime} view={camera} />}
          {page === "Diagnostics" && (
            <>
              <ViewRenderer {...runtime} view={diagnostics as View} />
              <ViewRenderer {...runtime} view={monitor} />
            </>
          )}
          {page === "Configuration" && (
            <Configuration
              local={local}
              profile={profile}
              update={setProfile}
            />
          )}
          {page === "Alarms" && (
            <SimulationAlarms
              state={state}
              message={message}
              canOperate={canOperate}
              acknowledge={() => send("Acknowledge")}
            />
          )}
        </MachineFrame>
      </section>
    </DemoPreview>
  );
}
