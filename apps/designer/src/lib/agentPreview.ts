import { isView, type ComponentNode, type View } from "@openwebhmi/protocol";
import { projectPalettes } from "@openwebhmi/component-library";
import { validLogo } from "./machineProfile";
import { previewValue } from "./previewValue";
import { checkExtensions, checkPressureIdentity, extensionIssue, installedExtensions } from "./installedExtensions";

interface Signal {
  station: string;
  kind: "motor" | "vfd" | "cylinder" | "camera" | "sensor" | "valve";
  path: string;
  suggested_tag: string;
}
export interface Snapshot {
  pump?: boolean;
  packageFiles?: number;
  target?: { name: string; generation: number };
  revision?: string;
  review?: Review;
  view: View;
  signals: Signal[];
  faceplates?: Signal[];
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
  ["KpiCard", ["label", "unit"]],
  [
    "DeviceCard",
    [
      "simulationTag",
      "label",
      "healthyText",
      "faultText",
      "detailPage",
      "neutralWhenFalse",
    ],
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
        /^simulation\.(start|stop|auto|manual|single|device\.[a-z][a-z0-9_]{0,18}\.(on|off|low|high))$/.test(
          value,
        )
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
    typeof value.suggested_tag === "string" &&
    /^[a-zA-Z][a-zA-Z0-9_]{0,31}$/.test(value.suggested_tag) &&
    typeof value.station === "string" &&
    /^[a-z][a-z0-9_]{0,18}$/.test(value.station) &&
    typeof value.path === "string" &&
    /^cell\/device\/[a-z][a-z0-9_]{0,18}$/.test(value.path) &&
    (value.kind === "motor" ||
      value.kind === "vfd" ||
      value.kind === "cylinder" ||
      value.kind === "camera" ||
      value.kind === "sensor" ||
      value.kind === "valve")
  );
}
type Direction = "on" | "off" | "low" | "high";
function directions(signal: Signal): readonly Direction[] {
  switch (signal.kind) {
    case "vfd": return ["on", "off", "low", "high"];
    case "motor":
    case "valve":
    case "cylinder": return ["on", "off"];
    default: return [];
  }
}

function deviceId(signal: Signal) {
  return signal.path.slice("cell/device/".length);
}

function actionId(signal: Signal, direction: Direction) {
  return "device." + deviceId(signal) + "." + direction;
}

function frequencyPath(signal: Signal) {
  return "cell/" + deviceId(signal) + "/hz";
}

interface Review {
  base: string;
  id: string;
  files: string[];
  changes: { label: string; items: string[] }[];
}

function revision(value: unknown): string {
  if (typeof value !== "string" || !/^[-_a-zA-Z0-9]{43}$/.test(value))
    throw Error("Invalid project revision");
  return value;
}

function readReview(input: unknown, current: string | undefined): Review {
  if (!current || !record(input) || input.candidate_revision !== current)
    throw Error("Review does not match preview revision");
  const files = input.changed_files;
  const source = input.changes;
  if (
    !Array.isArray(files) ||
    files.length > 32 ||
    !files.every((name) => typeof name === "string" && name.length <= 100) ||
    !record(source)
  )
    throw Error("Invalid project comparison");
  const changes: Review["changes"] = [];
  for (const group of ["stations", "devices", "signals"]) {
    const rows = source[group];
    if (!record(rows)) throw Error("Missing comparison group");
    function describe(item: unknown): string {
      if (!record(item)) throw Error("Invalid comparison entry");
      const [name, id] =
        group === "signals"
          ? [item.suggested_tag, item.path]
          : [item.label, item.id];
      if (typeof name !== "string" || typeof id !== "string")
        throw Error("Missing comparison label");
      return name + " (" + id + ")";
    }
    for (const [kind, title] of [
      ["added", "Added"],
      ["removed", "Removed"],
      ["modified", "Modified"],
    ]) {
      const list = rows[kind];
      if (!Array.isArray(list) || list.length > 72)
        throw Error("Invalid comparison list");
      if (!list.length) continue;
      const items = list.map((item) => {
        if (kind !== "modified") return describe(item);
        if (!record(item)) throw Error("Invalid change");
        const before = describe(item.before),
          after = describe(item.after);
        return before === after
          ? before + " · see full diff"
          : before + " → " + after;
      });
      changes.push({ label: title + " " + group, items });
    }
  }
  if (source.settings !== undefined) {
    const settings = source.settings;
    if (
      !record(settings) ||
      !record(settings.before) ||
      !record(settings.after)
    )
      throw Error("Invalid settings comparison");
    const { before, after } = settings;
    const items = Object.keys(after)
      .filter(
        (key) => JSON.stringify(before[key]) !== JSON.stringify(after[key]),
      )
      .map((key) => key.replaceAll("_", " "));
    changes.push({ label: "Changed settings", items });
  }
  return {
    base: revision(input.base_revision),
    id: revision(input.review_id),
    files,
    changes,
  };
}

export function parseSnapshot(text: string): Snapshot {
  const data: unknown = JSON.parse(text);
  if (record(data) && "pump" in data) return pumpSnapshot(data);
  if (record(data) && "extensions" in data)
    throw Error("Unexpected machine preview extension requirements.");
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
  const drives = data.signals.filter(item => item.kind === "vfd");
  for (const drive of drives) {
    const path = frequencyPath(drive);
    if (paths.has(path)) throw Error("Duplicate drive frequency path");
    paths.add(path);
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
  const devices = new Map(
    data.signals.map((item) => [
      "device-" + deviceId(item),
      item,
    ]),
  );
  const manualCommands = new Set<ComponentNode>();
  const faceplates: Signal[] = [];
  function checkFaceplate(node: ComponentNode) {
    const device = devices.get(node.id);
    const feedback = node.bindings[0];
    if (
      !expanded ||
      !device ||
      !record(node.props) ||
      node.props.simulationTag !== device.suggested_tag ||
      feedback?.prop !== "healthy" ||
      feedback.source.kind !== "tag" ||
      feedback.source.path !== device.path ||
      node.children.length !== directions(device).length
    )
      throw Error("Faceplate does not match feedback");
    faceplates.push(device);
    node.children.forEach((child, index) => {
      const id = actionId(device, directions(device)[index]);
      if (
        child.kind !== "MachineCommand" ||
        child.id !== id ||
        child.children.length ||
        !record(child.props) ||
        child.props.action !== "simulation." + id ||
        child.bindings.length !== 2
      )
        throw Error("Unexpected faceplate command");
      for (const [prop, suffix] of [
        ["actual", "active"],
        ["permitted", "allowed"],
      ]) {
        const source = child.bindings.find(
          (binding) => binding.prop === prop,
        )?.source;
        const path = "cell/" + id + "/" + suffix;
        if (source?.kind !== "tag" || source.path !== path)
          throw Error("Unexpected faceplate binding");
        paths.add(path);
      }
      manualCommands.add(child);
    });
  }
  const ids = new Set<string>();
  function check(node: ComponentNode, depth: number) {
    if (depth > 3 || ids.size >= 272 + 2 * drives.length || ids.has(node.id) || !validProps(node))
      throw Error("Unsupported graphic or property");
    const device = devices.get(node.id);
    if (device?.kind === "vfd") {
      const [running, frequency] = node.bindings;
      if (node.kind !== "DeviceCard" || node.bindings.length !== 2 ||
          running.prop !== "healthy" || running.source.kind !== "tag" || running.source.path !== device.path ||
          frequency.prop !== "hz" || frequency.source.kind !== "tag" || frequency.source.path !== frequencyPath(device))
        throw Error("Drive frequency or running feedback does not match device");
    }
    if (
      node.kind === "IoMonitor" &&
      (!record(node.props) ||
        !Array.isArray(node.props.labels) ||
        node.props.labels.length !== feedback.length ||
        JSON.stringify(node.props.tagPaths) !== JSON.stringify(feedback))
    )
      throw Error("Unexpected monitor paths");
    if (
      node.kind === "DeviceCard" &&
      record(node.props) &&
      "simulationTag" in node.props
    )
      checkFaceplate(node);
    if (
      node.kind === "MachineCommand" &&
      record(node.props) &&
      typeof node.props.action === "string" &&
      node.props.action.startsWith("simulation.device.") &&
      !manualCommands.has(node)
    )
      throw Error("Device command outside faceplate");
    ids.add(node.id);
    for (const binding of node.bindings) {
      if (
        ![
          "value",
          "rows",
          "data",
          "healthy",
          "hz",
          "actual",
          "permitted",
          ...header,
        ].includes(binding.prop) ||
        (binding.prop === "hz" && device?.kind !== "vfd") ||
        binding.source.kind !== "tag" ||
        !paths.delete(binding.source.path)
      )
        throw Error("Unexpected simulation binding");
    }
    node.children.forEach((child) => check(child, depth + 1));
  }
  check(data.view.root, 0);
  if (paths.size || drives.some(drive => !ids.has("device-" + deviceId(drive))))
    throw Error("Missing simulation bindings");
  const current =
    data.revision === undefined ? undefined : revision(data.revision);
  return {
    target: readTarget(data, current),
    revision: current,
    review:
      data.review === undefined ? undefined : readReview(data.review, current),
    view: data.view,
    signals: data.signals,
    faceplates,
    palette: data.palette,
    mode: data.mode,
  };
}

function readTarget(data: Record<string, unknown>, current: string | undefined) {
  let target: Snapshot["target"];
  if (data.target !== undefined) {
    const status = data.target;
    if (
      !record(status) ||
      !current ||
      status.revision !== current ||
      status.simulation !== true ||
      typeof status.target !== "string" ||
      !status.target.trim() ||
      Array.from(status.target).length > 48 ||
      typeof status.generation !== "number" ||
      !Number.isSafeInteger(status.generation) ||
      status.generation < 1
    )
      throw Error("Invalid target revision or generation");
    target = { name: status.target, generation: status.generation };
  }
  return target;
}

const pumpSamples = {
  "tank/0/level": 72,
  "tank/1/level": 45,
  "header/pressure": 320,
  "header/flow": 85,
  "pump/0/running": true,
  "pump/0/fault": false,
  "pump/1/running": false,
  "pump/1/fault": false,
  "pump/2/running": false,
  "pump/2/fault": false,
};

function matches(actual: unknown, expected: unknown): boolean {
  if (Array.isArray(expected))
    return Array.isArray(actual) && actual.length === expected.length &&
      expected.every((item, index) => matches(actual[index], item));
  if (record(expected))
    return record(actual) && Object.keys(expected).length === Object.keys(actual).length &&
      Object.entries(expected).every(([key, value]) => matches(actual[key], value));
  return expected === actual;
}

function pumpSnapshot(data: Record<string, unknown>): Snapshot {
  checkExtensions(data.extensions);
  const { pump, view, signals } = data;
  const { version } = installedExtensions.PressureBadge;
  if (data.schema_version !== 1 || data.ok !== true || data.simulation !== true ||
    !record(pump) || pump.schema_version !== 1 || pump.pressure_binding !== "header/pressure" ||
    !record(pump.pressure_badge) ||
    !matches(pump.pressure_badge, { version, label: pump.pressure_badge.label }) ||
    !isView(view) || view.schema_version !== 1 || !Array.isArray(signals))
    throw Error("Expected a generated PressureBadge simulation with the installed version.");
  const tagPaths = Object.keys(pumpSamples);
  if (signals.length !== tagPaths.length || !signals.every((signal, index) =>
    record(signal) && typeof signal.label === "string" && signal.label.length <= 100 &&
    matches(signal, {
      path: tagPaths[index], access: "simulation", label: signal.label,
      type: index < 4 ? "real" : "bool",
    })))
    throw Error("Unexpected pump simulation signals.");
  const issue = extensionIssue(view.root);
  if (issue) throw Error(issue);
  if (!matches(view.root, {
    id: "maintenance", kind: "Container",
    props: { direction: "column", gap: 8, padding: 12, background: "#ffffff" },
    bindings: [],
    children: [
      {
        id: "pressure", kind: "PressureBadge",
        props: { packageVersion: version, label: pump.pressure_badge.label },
        bindings: [{ prop: "value", source: { kind: "tag", path: pump.pressure_binding } }],
        children: [],
      },
      {
        id: "signals", kind: "IoMonitor", bindings: [], children: [],
        props: { title: "Simulated inputs", tagPaths, labels: signals.map((signal) => signal.label) },
      },
    ],
  })) throw Error("Expected the generated PressureBadge view bound to header/pressure.");
  const current = revision(data.revision);
  return {
    pump: true, revision: current, target: readTarget(data, current),
    view, signals: [], palette: "OpenWebHMI", mode: "light",
  };
}

const packagePaths = [
  ".gitignore",
  "AGENTS.md",
  "alarm-proposal.json",
  "machine.spec.json",
  "mapping.json",
  "project.toml",
  "scripts/scripts.json",
  "scripts/summary.py",
  "theme/theme.json",
  "views/machine.json",
];
const pumpPackagePaths = [
  "AGENTS.md",
  "extensions/pressure-badge.json",
  "mapping.json",
  "pump.spec.json",
  "views/diagnostics.json",
];
const encoder = new TextEncoder();
async function checksum(bytes: Uint8Array<ArrayBuffer>) {
  if (!globalThis.crypto?.subtle)
    throw Error("Open Designer on localhost or HTTPS to check packages");
  const hash = await crypto.subtle.digest("SHA-256", bytes);
  return btoa(String.fromCharCode(...new Uint8Array(hash)))
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replace(/=+$/, "");
}

export async function parsePreviewFile(text: string): Promise<Snapshot> {
  const data: unknown = JSON.parse(text);
  if (record(data) && data.ok === false && typeof data.message === "string")
    throw Error(data.message.slice(0, 512));
  if (!record(data) || !("manifest" in data)) return parseSnapshot(text);
  const { manifest, files } = data;
  const pump = record(files) && Object.hasOwn(files, "pump.spec.json");
  const paths = pump ? pumpPackagePaths : packagePaths;
  if (
    !record(manifest) ||
    !record(files) ||
    manifest.format !== "openwebhmi.simulation" ||
    manifest.package_version !== 1 ||
    manifest.project_schema !== 1 ||
    manifest.simulation !== true ||
    !record(manifest.requirements) ||
    manifest.requirements.python !== false ||
    ![
      manifest.requirements.drivers,
      manifest.requirements.services,
      manifest.requirements.secret_refs,
    ].every((list) => Array.isArray(list) && !list.length) ||
    !Array.isArray(manifest.resources) ||
    manifest.resources.length !== paths.length ||
    Object.keys(files).length !== paths.length
  )
    throw Error("Unsupported simulation package");
  const contents: Record<string, string> = {};
  if (!pump && "extensions" in manifest.requirements)
    throw Error("Unexpected machine package extension requirements.");
  for (const [index, path] of paths.entries()) {
    const resource: unknown = manifest.resources[index];
    const source = files[path];
    if (
      !record(resource) ||
      resource.path !== path ||
      typeof source !== "string"
    )
      throw Error("Unexpected package resource");
    const bytes = encoder.encode(source);
    if (
      bytes.length !== resource.bytes ||
      (await checksum(bytes)) !== resource.sha256
    )
      throw Error("Damaged package resource " + path);
    contents[path] = source;
  }
  if (
    (await checksum(encoder.encode(JSON.stringify(contents)))) !==
    manifest.revision
  )
    throw Error("Package revision mismatch");
  if (pump) {
    const requirements = manifest.requirements;
    const identity = installedExtensions.PressureBadge;
    if (requirements.engine_version !== identity.engine_version ||
        requirements.component_version !== identity.renderer_version ||
        !matches(requirements.components, ["Container", "IoMonitor", "PressureBadge"]))
      throw Error("Incompatible PressureBadge engine, renderer or component requirements.");
    checkPressureIdentity(JSON.parse(contents["extensions/pressure-badge.json"]));
    const snapshot = pumpSnapshot({
      simulation: true, ok: true, schema_version: 1, revision: manifest.revision,
      extensions: requirements.extensions, pump: JSON.parse(contents["pump.spec.json"]),
      view: JSON.parse(contents["views/diagnostics.json"]),
      signals: JSON.parse(contents["mapping.json"]),
    });
    return { ...snapshot, packageFiles: paths.length };
  }
  const machine = JSON.parse(contents["machine.spec.json"]);
  const snapshot = parseSnapshot(
    JSON.stringify({
      simulation: true,
      ok: true,
      schema_version: 1,
      revision: manifest.revision,
      palette: machine.palette,
      mode: machine.mode,
      view: JSON.parse(contents["views/machine.json"]),
      signals: JSON.parse(contents["mapping.json"]),
    }),
  );
  return { ...snapshot, packageFiles: packagePaths.length };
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
  activeDevice: "",
  highSpeed: false,
  cycles: 0,
  manualCycles: 0,
  lastFault: 0,
  faults: 0,
  journal: [] as JournalRow[],
};
type Event =
  | { device: Signal; direction: Direction }
  | "start"
  | "stop"
  | "tick"
  | "fault"
  | "clear"
  | "auto"
  | "manual"
  | "single";
function deviceBlock(state: typeof initial, device: Signal, direction: Direction) {
  if (!directions(device).includes(direction)) return "Feedback only";
  if (state.fault) return "Clear fault first";
  if (!state.manual || state.running) return "Select Manual";
  if (state.activeDevice && state.activeDevice !== device.path)
    return "Stop other device first";
  if (direction === "low" || direction === "high") {
    if (!state.activeDevice) return "Run drive first";
    if (state.highSpeed === (direction === "high")) return "Current speed";
  } else if (Boolean(state.activeDevice) === (direction === "on")) return "Current state";
  return undefined;
}

export function transition(
  state: typeof initial,
  event: Event,
): typeof initial {
  if (typeof event !== "string") {
    if (deviceBlock(state, event.device, event.direction)) return state;
    return {
      ...state,
      activeDevice: event.direction === "off" ? "" : event.device.path,
      highSpeed: event.direction === "high",
    };
  }
  switch (event) {
    case "start":
      return state.fault || state.manual ? state : { ...state, running: true };
    case "stop":
      return { ...state, running: false, activeDevice: "", highSpeed: false };
    case "manual":
    case "auto":
      return state.running || state.fault
        ? state
        : { ...state, manual: event === "manual", activeDevice: "", highSpeed: false };
    case "single":
      return state.manual && !state.fault && !state.activeDevice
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
        activeDevice: "",
        highSpeed: false,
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

export function simulationActions(
  snapshot: Snapshot,
  state: typeof initial,
  send: (event: Event) => void,
) {
  const actions = new Map<
    string,
    { request: () => void; unavailable?: string }
  >();
  for (const name of ["auto", "manual", "start", "stop", "single"] as const) {
    actions.set("simulation." + name, {
      request: () => send(name),
      unavailable:
        name === "single" && state.activeDevice
          ? "Stop manual device first"
          : undefined,
    });
  }
  for (const device of snapshot.faceplates ?? []) {
    for (const direction of directions(device)) {
      const unavailable = deviceBlock(state, device, direction);
      actions.set("simulation." + actionId(device, direction), {
        request: () => send({ device, direction }),
        unavailable,
      });
    }
  }
  return actions;
}

export function values(snapshot: Snapshot, state: typeof initial) {
  if (snapshot.pump)
    return Object.fromEntries(
      Object.entries(pumpSamples).map(([path, value]) => [path, previewValue(value)]),
    );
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
    "cell/single/allowed": manual && !fault && !state.activeDevice,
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
    "cell/status": fault
      ? "Fault"
      : running
        ? "Running"
        : state.activeDevice
          ? "Manual active"
          : "Stopped",
    "cell/message": fault
      ? "Simulated station fault"
      : running
        ? "Advance a cycle to update equipment"
        : manual
          ? state.activeDevice
            ? "Manual output active · " +
              snapshot.signals.find((item) => item.path === state.activeDevice)
                ?.suggested_tag +
              " · Stop to release"
            : "Manual · ready for single cycle"
          : "Ready to start",
    "cell/alarms": fault ? "1" : "0",
    "cell/operator": "Demo operator",
    "cell/clock": "Manual cycle",
    "cell/cycles": cycles,
    "cell/start/allowed": !manual && !running && !fault,
    "cell/start/active": running,
    "cell/stop/allowed": running || Boolean(state.activeDevice),
    "cell/stop/active": !running && !state.activeDevice,
  };
  for (const item of snapshot.signals) {
    raw["cell/station/" + item.station] = !fault;
    raw[item.path] =
      item.kind === "camera"
        ? !fault
        : manual
          ? item.path === state.activeDevice
          : running && (item.kind === "motor" || item.kind === "vfd" || cycles % 2 === 1);
    const frequency = !raw[item.path] ? 0 : state.highSpeed ? 60 : 30;
    if (item.kind === "vfd") raw[frequencyPath(item)] = frequency;
    for (const direction of directions(item)) {
      const base = "cell/" + actionId(item, direction);
      raw[base + "/active"] = direction === "high" ? frequency === 60
        : direction === "low" ? frequency === 30 : raw[item.path] === (direction === "on");
      raw[base + "/allowed"] = !deviceBlock(state, item, direction);
    }
  }
  return Object.fromEntries(
    Object.entries(raw).map(([path, value]) => [path, previewValue(value)]),
  );
}
