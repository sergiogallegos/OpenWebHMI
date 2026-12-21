import { isView, type ComponentNode, type View } from "@openwebhmi/protocol";
import { projectPalettes } from "@openwebhmi/component-library";
import { validLogo } from "./machineProfile";
import { previewValue } from "./previewValue";

interface Signal {
  station: string;
  kind: "motor" | "cylinder" | "camera" | "sensor" | "valve";
  path: string;
}
export interface Snapshot {
  view: View;
  signals: Signal[];
  palette: string;
  mode: "light" | "dark";
}
const propsByKind = new Map([
  ["MachineLayout", ["title", "pages", "logo"]],
  ["ModeSelector", ["label"]],
  ["DataGrid", ["columns"]],
  ["BarChart", ["max"]],
  ["IoMonitor", ["title", "tagPaths", "labels"]],
  ["Label", ["text"]],
  ["Container", ["gap", "padding", "background", "direction"]],
  ["KpiCard", ["label"]],
  [
    "DeviceCard",
    ["label", "healthyText", "faultText", "detailPage", "neutralWhenFalse"],
  ],
  ["CommandBar", ["label"]],
  ["MachineCommand", ["label", "action", "appearance", "blockedReason"]],
]);

function validProps(node: ComponentNode) {
  const keys = propsByKind.get(node.kind);
  if (
    !keys ||
    !node.props ||
    typeof node.props !== "object" ||
    Array.isArray(node.props)
  )
    return false;
  return Object.entries(node.props).every(([key, value]) => {
    if (!keys.includes(key)) return false;
    if (key === "logo")
      return (
        typeof value === "string" &&
        value.startsWith("data:image/png;base64,") &&
        validLogo(value)
      );
    if (key === "max") return value === 100;
    if (key === "columns")
      return (
        Array.isArray(value) &&
        value.length === 3 &&
        value.every(
          (column) =>
            record(column) &&
            typeof column.label === "string" &&
            column.label.length < 64 &&
            (column.type === "number" || column.type === "string") &&
            (column.key === "event" ||
              column.key === "cycle" ||
              column.key === "state") &&
            Object.keys(column).length === 3,
        )
      );
    if (key === "tagPaths" || key === "labels")
      return (
        Array.isArray(value) &&
        value.length <= 72 &&
        value.every((item) => typeof item === "string" && item.length <= 232)
      );
    if (key === "pages")
      return (
        Array.isArray(value) &&
        value.length <= 11 &&
        value.every((item) => typeof item === "string" && item.length <= 96)
      );
    if (key === "direction") return value === "row";
    if (key === "background") return value === "transparent";
    if (key === "gap" || key === "padding") return value === 12;
    if (key === "neutralWhenFalse") return typeof value === "boolean";
    if (key === "action")
      return (
        typeof value === "string" &&
        /^simulation\.(start|stop|auto|manual|single)$/.test(value)
      );
    return typeof value === "string" && value.length <= 96;
  });
}

const header = ["status", "message", "alarms", "operator", "clock"];
const controls = [
  "start/allowed",
  "start/active",
  "stop/allowed",
  "stop/active",
];
function record(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === "object" && !Array.isArray(value);
}
function signal(value: unknown): value is Signal {
  return (
    record(value) &&
    typeof value.station === "string" &&
    /^[a-z][a-z0-9_]{0,18}$/.test(value.station) &&
    typeof value.path === "string" &&
    /^cell\/device\/[a-z][a-z0-9_]{0,18}$/.test(value.path) &&
    (value.kind === "motor" ||
      value.kind === "cylinder" ||
      value.kind === "camera" ||
      value.kind === "sensor" ||
      value.kind === "valve")
  );
}
export function parseSnapshot(text: string): Snapshot {
  const data: unknown = JSON.parse(text);
  if (
    !record(data) ||
    data.schema_version !== 1 ||
    data.ok !== true ||
    data.simulation !== true ||
    typeof data.palette !== "string" ||
    !Object.hasOwn(projectPalettes, data.palette) ||
    (data.mode !== "light" && data.mode !== "dark") ||
    !Array.isArray(data.signals) ||
    !data.signals.length ||
    data.signals.length > 72 ||
    !data.signals.every(signal) ||
    !isView(data.view) ||
    data.view.schema_version !== 1 ||
    data.view.root.kind !== "MachineLayout"
  )
    throw Error("Expected a simulation snapshot from owhmi project preview.");
  const paths = new Set(
    [...header, ...controls, "cycles"].map((name) => "cell/" + name),
  );
  for (const item of data.signals) {
    if (paths.has(item.path)) throw Error("Duplicate device signal");
    paths.add(item.path);
    paths.add("cell/station/" + item.station);
  }
  const expanded = data.view.root.children.some(
    (page) => page.id === "production",
  );
  if (expanded) {
    for (const name of [
      "accepted",
      "rejected",
      "yield",
      "trend",
      "journal",
      "active",
      "faults",
      "since",
      "manual-cycles",
    ])
      paths.add("cell/" + name);
    for (const action of ["manual", "auto", "single"]) {
      paths.add("cell/" + action + "/allowed");
      paths.add("cell/" + action + "/active");
    }
  }
  const feedback = data.signals.map((item) => item.path);
  const ids = new Set<string>();
  function check(node: ComponentNode, depth: number) {
    if (depth > 3 || ids.size >= 128 || ids.has(node.id) || !validProps(node))
      throw Error("Unsupported graphic or property");
    if (
      node.kind === "IoMonitor" &&
      (!record(node.props) ||
        !Array.isArray(node.props.labels) ||
        node.props.labels.length !== feedback.length ||
        JSON.stringify(node.props.tagPaths) !== JSON.stringify(feedback))
    )
      throw Error("Unexpected monitor paths");
    ids.add(node.id);
    for (const binding of node.bindings) {
      if (
        ![
          "value",
          "rows",
          "data",
          "healthy",
          "actual",
          "permitted",
          ...header,
        ].includes(binding.prop) ||
        binding.source.kind !== "tag" ||
        !paths.delete(binding.source.path)
      )
        throw Error("Unexpected simulation binding");
    }
    node.children.forEach((child) => check(child, depth + 1));
  }
  check(data.view.root, 0);
  if (paths.size) throw Error("Missing simulation bindings");
  return {
    view: data.view,
    signals: data.signals,
    palette: data.palette,
    mode: data.mode,
  };
}

interface JournalRow {
  event: number;
  cycle: number;
  state: string;
}
export const initial = {
  running: false,
  fault: false,
  manual: false,
  cycles: 0,
  manualCycles: 0,
  lastFault: 0,
  faults: 0,
  journal: [] as JournalRow[],
};
type Event =
  "start" | "stop" | "tick" | "fault" | "clear" | "auto" | "manual" | "single";
export function transition(
  state: typeof initial,
  event: Event,
): typeof initial {
  switch (event) {
    case "start":
      return state.fault || state.manual ? state : { ...state, running: true };
    case "stop":
      return { ...state, running: false };
    case "manual":
    case "auto":
      return state.running || state.fault
        ? state
        : { ...state, manual: event === "manual" };
    case "single":
      return state.manual && !state.fault
        ? {
            ...state,
            cycles: state.cycles + 1,
            manualCycles: state.manualCycles + 1,
          }
        : state;
    case "tick":
      return state.running ? { ...state, cycles: state.cycles + 1 } : state;
    case "fault":
    case "clear": {
      const fault = event === "fault";
      if (state.fault === fault) return state;
      const row = {
        event: state.faults * 2 + (fault ? 1 : 0),
        cycle: state.cycles,
        state: fault ? "Fault raised" : "Fault cleared",
      };
      return {
        ...state,
        running: false,
        fault,
        faults: state.faults + Number(fault),
        lastFault: fault ? state.cycles : state.lastFault,
        journal: [row, ...state.journal].slice(0, 100),
      };
    }
  }
}

function yieldPercent(cycles: number) {
  return cycles
    ? Math.round((100 * (cycles - Math.floor(cycles / 5))) / cycles)
    : 0;
}

export function values(snapshot: Snapshot, state: typeof initial) {
  const { running, fault, cycles, manual } = state;
  const rejected = Math.floor(cycles / 5);
  const trend = Array.from({ length: Math.min(8, cycles) }, (_, index) => {
    const cycle = Math.max(1, cycles - 7) + index;
    return { label: String(cycle), value: yieldPercent(cycle) };
  });
  const raw: Record<string, string | number | boolean> = {
    "cell/manual/allowed": !running && !fault && !manual,
    "cell/manual/active": manual,
    "cell/auto/allowed": !running && !fault && manual,
    "cell/auto/active": !manual,
    "cell/single/allowed": manual && !fault,
    "cell/single/active": false,
    "cell/rejected": rejected,
    "cell/accepted": cycles - rejected,
    "cell/yield": yieldPercent(cycles),
    "cell/trend": JSON.stringify(trend),
    "cell/journal": JSON.stringify(state.journal),
    "cell/active": Number(fault),
    "cell/faults": state.faults,
    "cell/since": cycles - state.lastFault,
    "cell/manual-cycles": state.manualCycles,
    "cell/status": fault ? "Fault" : running ? "Running" : "Stopped",
    "cell/message": fault
      ? "Simulated station fault"
      : running
        ? "Advance a cycle to update equipment"
        : manual
          ? "Manual · ready for single cycle"
          : "Ready to start",
    "cell/alarms": fault ? "1" : "0",
    "cell/operator": "Demo operator",
    "cell/clock": "Manual cycle",
    "cell/cycles": cycles,
    "cell/start/allowed": !manual && !running && !fault,
    "cell/start/active": running,
    "cell/stop/allowed": running,
    "cell/stop/active": !running,
  };
  for (const item of snapshot.signals) {
    raw["cell/station/" + item.station] = !fault;
    raw[item.path] =
      item.kind === "camera"
        ? !fault
        : running && (item.kind === "motor" || cycles % 2 === 1);
  }
  return Object.fromEntries(
    Object.entries(raw).map(([path, value]) => [path, previewValue(value)]),
  );
}
