export const cycleSeconds = 4;
type Mode = "Auto" | "Manual";
type Fault = "jam" | "cleared" | null;
interface State {
  running: boolean;
  mode: Mode;
  fault: Fault;
  total: number;
  failed: number;
  records: ReturnType<typeof record>[];
}
export type Command =
  | "Start"
  | "Stop"
  | "Reset"
  | "Auto"
  | "Manual"
  | "Single cycle"
  | "Simulate jam"
  | "Clear jam"
  | "tick";

function record(total: number, mode: Mode) {
  const seconds = 8 * 3600 + total * cycleSeconds;
  return {
    time: new Date(seconds * 1000).toISOString().slice(11, 19),
    part: "AC-" + total,
    model: "Rotor R4",
    mode,
    result: total % 53 === 0 ? "Reject" : "Pass",
  };
}
const initialTotal = 1284;
export const initial: State = {
  running: true,
  mode: "Auto",
  fault: null,
  total: initialTotal,
  failed: Math.floor(initialTotal / 53),
  records: Array.from({ length: 35 }, (_, index) =>
    record(initialTotal - index, "Auto"),
  ),
};

export function blockedReason(state: State, command: Command): string {
  switch (command) {
    case "Stop":
    case "tick":
      return state.running ? "" : "Drive already stopped";
    case "Clear jam":
      return state.fault === "jam" ? "" : "No jam to clear";
    case "Reset":
      return state.fault === "cleared"
        ? ""
        : state.fault
          ? "Clear the jam first"
          : "No fault to reset";
    case "Simulate jam":
      return state.fault ? "Fault already active" : "";
  }
  if (state.fault)
    return state.fault === "jam" ? "Outfeed blocked" : "Reset required";
  if (state.running)
    return command === "Start" ? "Already running" : "Stop the drive first";
  if (command === "Start")
    return state.mode === "Auto" ? "" : "Select Auto first";
  if (command === "Single cycle")
    return state.mode === "Manual" ? "" : "Select Manual first";
  return state.mode === command ? "Mode already selected" : "";
}
export function enabled(state: State, command: Command) {
  return blockedReason(state, command) === "";
}
export function transition(state: State, command: Command): State {
  if (!enabled(state, command)) return state;
  switch (command) {
    case "Start":
      return { ...state, running: true };
    case "Stop":
      return { ...state, running: false };
    case "Manual":
    case "Auto":
      return { ...state, mode: command };
    case "Simulate jam":
      return { ...state, running: false, fault: "jam" };
    case "Clear jam":
      return { ...state, fault: "cleared" };
    case "Reset":
      return { ...state, fault: null };
    case "tick":
    case "Single cycle": {
      const total = state.total + 1;
      const row = record(total, state.mode);
      return {
        ...state,
        total,
        failed: state.failed + Number(row.result === "Reject"),
        records: [row, ...state.records.slice(0, 34)],
      };
    }
  }
}

export function snapshot(state: State) {
  const { running, fault, mode, total, failed, records } = state;
  const status = fault ? "Faulted" : running ? "Running" : "Stopped";
  const message =
    fault === "jam"
      ? "Outfeed blocked. Clear the simulated jam."
      : fault
        ? "Path clear. Reset the fault before restarting."
        : running
          ? "Inspection in progress"
          : mode === "Auto"
            ? "Ready to start or select Manual"
            : "Ready for a single cycle";
  const values = {
    "cell/total": total,
    "cell/passed": total - failed,
    "cell/failed": failed,
    "cell/yield": ((total - failed) * 100) / total,
    "cell/records": JSON.stringify(records),
    "cell/singleAllowed": enabled(state, "Single cycle"),
    "cell/singleComplete": records[0].mode === "Manual",
    "cell/manual": mode === "Manual",
    "cell/manualAllowed": enabled(state, "Manual"),
    "cell/autoAllowed": enabled(state, "Auto"),
    "cell/part": records[0].part,
    "cell/result": records[0].result,
    "cell/faultMessage": fault ? message : "",
    "cell/infeed": true,
    "cell/vision": true,
    "cell/outfeedClear": fault !== "jam",
    "cell/auto": mode === "Auto",
    "cell/fault": Boolean(fault),
    "cell/clear": !fault,
    "cell/running": running,
    "cell/stopped": !running,
    "cell/startAllowed": enabled(state, "Start"),
    "cell/stopAllowed": enabled(state, "Stop"),
    "cell/message": message,
    "cell/state": status,
    "cell/alarms": fault ? 1 : 0,
    "cell/operator": "Demo operator",
    "cell/clock": records[0].time,
  };
  return { status, message, values };
}
