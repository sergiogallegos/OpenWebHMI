import type { SessionIdentity, MachineAction } from "../types";
import {
  createContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import "./Station.css";

export const StationControls = createContext(false);

const localDate = new Intl.DateTimeFormat("en-US", {
  month: "short",
  day: "numeric",
  year: "numeric",
});
const localTime = new Intl.DateTimeFormat("en-US", {
  hourCycle: "h23",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
});

function LocalClock() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(timer);
  }, []);
  return (
    <time
      className="station-clock"
      title="Local date and time"
      dateTime={now.toISOString()}
    >
      <small>{localDate.format(now)}</small>
      {localTime.format(now)}
    </time>
  );
}

export const stationIcons: Record<string, string> = {
  History: "M3 12a9 9 0 1 1 3 6.7 M3 5v7h7 M12 7v5l4 2",
  Camera: "M3 7h4l2-3h6l2 3h4v13H3z M16 13a4 4 0 1 1-8 0 4 4 0 1 1 8 0",
  "Manual tools": "M14 6a5 5 0 0 1 6-4l-3 3 2 2 3-3a5 5 0 0 1-6 6L5 21a2 2 0 0 1-3-3L13 7ZM3 3l4 1 1 2-2 2-2-1ZM7 7l3 3M15 15l2-2 5 5-4 4-5-5Z",
  Quality: "M4 12l5 5L20 6M21 12a9 9 0 1 1-7-9",
  Configuration: "M3 6h6m4 0h8M3 18h10m4 0h4M9 4h4v4H9zM13 16h4v4h-4z",
  Overview: "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
  Sequence:
    "M3 3h7v6H3z M14 15h7v6h-7z M10 6h7v6m-3-3 3 3 3-3M14 18H7v-6m-3 3 3-3 3 3",
  OEE: "M3 19a10 10 0 1 1 18 0H3ZM12 15l5-6M5 13h1M12 6v1M18 13h1",
  Alarms: "M12 2 1.5 21h21L12 2ZM12 9v5m0 3v.2",
  Diagnostics: "M2 12h5l3-9 4 18 3-9h5",
  "I/O": "M3 6h6m4 0h8M3 18h10m4 0h4M9 4h4v4H9zM13 16h4v4h-4z",
};
const paths = {
  alarm: stationIcons.Alarms,
  user: "M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0ZM4 21v-2a8 5 0 0 1 16 0v2Z",
  exit: "M9 3H3v18h6M9 12h12m-5-5 5 5-5 5",
  auto:
    "M21 10a9 9 0 0 0-16-4L3 9m0-5v5h5M3 14a9 9 0 0 0 16 4l2-3m0 5v-5h-5",
  running: "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0ZM10 8l6 4-6 4Z",
  stopped: "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0ZM9 9h6v6H9Z",
  idle: "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0ZM12 6v6l4 2",
  unknown: "M2 12h5l3-7 4 14 3-7h5M3 3l18 18",
  brand: "M8 5H4v14h4M16 5h4v14h-4M11 12h2",
  manual:
    "M5 12V6a1.75 1.75 0 0 1 3.5 0v5-7a1.75 1.75 0 0 1 3.5 0v7-6a1.75 1.75 0 0 1 3.5 0v7-4a1.75 1.75 0 0 1 3.5 0v7a7 7 0 0 1-7 7h-1q-3 0-5-3l-4-6q-1-3 2-2l1 1Z",
  single: "M3 10a9 9 0 1 1 2 8M3 4v6h6m1 0 2-2v8m-2 0h4",
  reset: "M18 11V9a6 6 0 0 0-12 0v4l-3 4h8m-1 3q2 2 4 0m0-5 3 3 5-6",
};

function Icon({ name }: { name: keyof typeof paths }) {
  return (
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
      <path d={paths[name]} />
    </svg>
  );
}

export function StationWordmark() {
  return (
    <span className="station-wordmark">
      <Icon name="brand" /> OpenWebHMI
    </span>
  );
}

export const stationCommandIcons = new Map([
  ["machine.auto", <Icon name="auto" />],
  ["machine.manual", <Icon name="manual" />],
  ["machine.single-cycle", <Icon name="single" />],
  ["machine.reset", <Icon name="reset" />],
]);

const commands: Record<string, string> = {
  "machine.start": "Start",
  "machine.stop": "Stop",
  "machine.auto": "Auto",
  "machine.manual": "Manual",
  "machine.single-cycle": "Single cycle",
  "machine.reset": "Reset alarm",
};

export function uncertainCommandDetail(reason?: string): string {
  return reason === "gateway_interrupted"
    ? "Outcome unknown · Check actual state · Gateway interrupted"
    : "Check actual state";
}

export function observedDecision(status: NonNullable<MachineAction["observed"]>): string {
  return [
    status.outcome === "timeout" && uncertainCommandDetail(status.reason),
    `Observed ${status.outcome}`,
    status.request_id,
    status.requested !== undefined && `Requested ${status.requested} ${status.unit ?? ""}`,
    status.accepted !== undefined && `Accepted ${status.accepted} ${status.unit ?? ""}`,
    status.outcome !== "timeout" && status.reason.replace(/_/g, " "),
  ].filter(Boolean).join(" · ");
}

function controlStatus(
  connected: boolean,
  actions: ReadonlyMap<string, MachineAction>,
  available: string,
) {
  const entries = [...actions].reverse();
  if (!connected) {
    const interrupted = entries.find(([, action]) => action.result === "unknown");
    return interrupted
      ? `Gateway disconnected · ${interrupted[0]} · Request unknown · ${interrupted[1].requestId} · Check actual state`
      : "Gateway disconnected";
  }
  if (!actions.size) return "Read only · No controls authorized";
  const local = entries.find(([, action]) => action.result === "pending" || action.result === "unknown")
    ?? entries.find(([, action]) => action.result);
  const watched = entries.find(([, action]) => action.observed);
  const summary: string[] = [];
  if (local) {
    const [id, action] = local;
    const detail =
      action.result === "timeout" || action.result === "unknown"
        ? uncertainCommandDetail(action.detail)
        : action.detail?.replace(/_/g, " ");
    summary.push([commands[id] ?? id, "Request " + action.result, detail, action.requestId]
      .filter(Boolean)
      .join(" · "));
  }
  if (watched?.[1].observed) {
    summary.push([commands[watched[0]] ?? watched[0], observedDecision(watched[1].observed)].join(" · "));
  }
  if (summary.length) return summary.join(" • ");
  if (available) return "Available · " + available;
  return (
    Array.from(actions.values()).find((action) => action.unavailable)
      ?.unavailable ??
    "No commands available"
  );
}

export function ControlStatus({
  connected,
  actions,
}: {
  connected: boolean;
  actions: ReadonlyMap<string, MachineAction>;
}) {
  const status = useRef<HTMLDivElement>(null);
  const [available, setAvailable] = useState("");
  // Read the final enabled controls so mode interlocks and binding quality have one source of truth.
  useLayoutEffect(() => {
    const buttons = status.current?.parentElement?.querySelectorAll(
      "button[aria-pressed]:enabled",
    );
    setAvailable(
      Array.from(buttons ?? [], (button) =>
        button.getAttribute("aria-label"),
      ).join(", "),
    );
  });
  return (
    <div ref={status} className="control-status" role="status" style={{ overflowWrap: "anywhere" }}>
      <strong>Controls</strong> {controlStatus(connected, actions, available)}
    </div>
  );
}

interface StationHeaderProps {
  state: string;
  title: string;
  badge?: string;
  logo?: string;
  job?: string;
  mode?: string;
  line?: string;
  alarms: string;
  onAlarms?: () => void;
  session?: SessionIdentity;
  logout?: () => void;
}

function stationCondition(state: string) {
  switch (state) {
    case "Faulted":
      return { icon: "alarm", label: "Production fault" } as const;
    case "Running":
      return { icon: "running", label: "Production running" } as const;
    case "Stopped":
      return { icon: "stopped", label: "Production stopped" } as const;
    case "Idle":
      return { icon: "idle", label: state } as const;
    case "Manual":
      return { icon: "manual", label: state } as const;
    default:
      return { icon: "unknown", label: state && state !== "—" ? state : "Unavailable" } as const;
  }
}

export function StationHeader({
  state,
  title,
  badge,
  logo,
  job,
  mode,
  line,
  alarms,
  onAlarms,
  session,
  logout,
}: StationHeaderProps) {
  const { icon, label } = stationCondition(state);
  return (
    <div className="station-band" data-state={icon}>
      <div className="station-state">
        <Icon name={icon} />
        <div>
          <small>Operating state</small>
          {label}
        </div>
      </div>
      {job && (
        <div>
          <small>Current job</small>
          {job}
        </div>
      )}
      {mode && (
        <div>
          <small>Operating mode</small>
          {mode === "Auto" ? "Automatic" : mode}
        </div>
      )}
      {line && (
        <div className="station-line">
          <small>Line status</small>
          <i />
          {line}
        </div>
      )}
      {badge && <div className="station-badge">{badge}</div>}
      <div className="station-brand">
        {logo && (
          <img
            alt="Company logo"
            src={logo}
            style={{ maxWidth: 120, maxHeight: 28 }}
          />
        )}
        <h1>{title}</h1>
      </div>
      {onAlarms && (
        <button
          type="button"
          className="station-alarms"
          data-active={Number(alarms) > 0}
          aria-label={"View alarms · " + alarms}
          onClick={onAlarms}
        >
          <Icon name="alarm" />
          {alarms}
        </button>
      )}
      <LocalClock />
      {(session || logout) && (
        <div className="station-user">
          <Icon name="user" />
          <div>
            <small>{session?.roles.join(", ") || "Session"}</small>
            {session?.name ?? "Signed in"}
          </div>
        </div>
      )}
      {logout && (
        <button type="button" className="station-exit" onClick={logout}>
          <Icon name="exit" />
          Log out
        </button>
      )}
    </div>
  );
}
