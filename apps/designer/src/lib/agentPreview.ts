import { isView, type ComponentNode, type View } from "@openwebhmi/protocol";
import { projectPalettes } from "@openwebhmi/component-library";
import { previewValue } from "./previewValue";

interface Signal {
  station: string;
  kind: "motor" | "cylinder" | "camera";
  path: string;
}
export interface Snapshot {
  view: View;
  signals: Signal[];
  palette: string;
  mode: "light" | "dark";
}
const propsByKind = new Map([
  ["MachineLayout", ["title", "pages"]],
  ["Container", ["gap", "padding", "background"]],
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
    if (key === "pages")
      return (
        Array.isArray(value) &&
        value.length <= 7 &&
        value.every((item) => typeof item === "string" && item.length <= 96)
      );
    if (key === "background") return value === "transparent";
    if (key === "gap" || key === "padding") return value === 12;
    if (key === "neutralWhenFalse") return typeof value === "boolean";
    if (key === "action")
      return value === "simulation.start" || value === "simulation.stop";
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
      value.kind === "camera")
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
  const ids = new Set<string>();
  function check(node: ComponentNode, depth: number) {
    if (depth > 2 || ids.size >= 100 || ids.has(node.id) || !validProps(node))
      throw Error("Unsupported graphic or property");
    ids.add(node.id);
    for (const binding of node.bindings) {
      if (
        !["value", "healthy", "actual", "permitted", ...header].includes(
          binding.prop,
        ) ||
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

export const initial = { running: false, fault: false, cycles: 0 };
type Event = "start" | "stop" | "tick" | "fault" | "clear";
export function transition(state: typeof initial, event: Event) {
  switch (event) {
    case "start":
      return { ...state, running: !state.fault };
    case "stop":
      return { ...state, running: false };
    case "tick":
      return state.running ? { ...state, cycles: state.cycles + 1 } : state;
    case "fault":
      return { ...state, running: false, fault: true };
    case "clear":
      return { ...state, running: false, fault: false };
  }
}

export function values(
  snapshot: Snapshot,
  { running, fault, cycles }: typeof initial,
) {
  const raw: Record<string, string | number | boolean> = {
    "cell/status": fault ? "Fault" : running ? "Running" : "Stopped",
    "cell/message": fault
      ? "Simulated station fault"
      : running
        ? "Advance a cycle to update equipment"
        : "Ready to start",
    "cell/alarms": fault ? "1" : "0",
    "cell/operator": "Demo operator",
    "cell/clock": "Manual cycle",
    "cell/cycles": cycles,
    "cell/start/allowed": !running && !fault,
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
