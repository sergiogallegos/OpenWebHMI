export const states = [
  "Undefined",
  "Clearing",
  "Stopped",
  "Starting",
  "Idle",
  "Suspended",
  "Execute",
  "Stopping",
  "Aborting",
  "Aborted",
  "Holding",
  "Held",
  "Unholding",
  "Suspending",
  "Unsuspending",
  "Resetting",
  "Completing",
  "Complete",
];
export const stations = [
  "Blank feed",
  "Carton form",
  "Product load",
  "Flap close",
  "Discharge",
];
export const tools = [
  "Pick head",
  "Forming mandrel",
  "Loading ram",
  "Closing platen",
  "Release plunger",
];
export const tags = [
  "signature",
  "state",
  "mode",
  "station",
  "phase",
  "accepted",
  "airFault",
  "lowStock",
  "lastRequest",
  "heartbeat",
  "requestAccepted",
  "feed",
  "track",
  "sortX",
  "sortY",
  "inspection",
  "rejected",
  "missingSeal",
  "indexing",
  "bright",
] as const;
export type Frame = Record<(typeof tags)[number], number>;
export type Action =
  | "Reset"
  | "Start"
  | "Hold"
  | "Unhold"
  | "Stop"
  | "Clear"
  | "Missing seal"
  | "Restore seal"
  | "Drop air"
  | "Restore air";
export const initial: Frame = {
  signature: 51002,
  state: 6,
  mode: 0,
  station: 1,
  phase: 0,
  accepted: 248,
  airFault: 0,
  lowStock: 0,
  lastRequest: 0,
  heartbeat: 0,
  requestAccepted: 0,
  feed: 0,
  track: 0,
  sortX: 0,
  sortY: 0,
  inspection: 0,
  rejected: 3,
  missingSeal: 0,
  indexing: 0,
  bright: 0,
};

export function decode(
  input: Partial<Frame> & { continuous?: number },
): Frame | null {
  if (!tags.every((tag) => Number.isInteger(input[tag]))) return null;
  const frame = input as Frame;
  if (
    frame.signature !== 51002 &&
    !(frame.signature === 51003 && input.continuous === 0)
  )
    return null;
  if (
    !states[frame.state] ||
    frame.station < 0 ||
    frame.station > 5 ||
    frame.phase < 0 ||
    frame.phase > 200 ||
    frame.inspection < 0 ||
    frame.inspection > 2 ||
    frame.bright < 0 ||
    frame.bright > 5 ||
    frame.accepted < 0 ||
    frame.rejected < 0
  )
    return null;
  if (
    [
      frame.mode,
      frame.airFault,
      frame.lowStock,
      frame.missingSeal,
      frame.requestAccepted,
      frame.indexing,
    ].some((value) => value !== 0 && value !== 1)
  )
    return null;
  return frame;
}
export function enabled(frame: Frame, action: Action) {
  switch (action) {
    case "Start":
      return frame.state === 4 && !frame.airFault;
    case "Reset":
      return [2, 17].includes(frame.state) && !frame.airFault;
    case "Clear":
      return frame.state === 9 && !frame.airFault;
    case "Hold":
      return frame.state === 6;
    case "Unhold":
      return frame.state === 11;
    case "Stop":
      return [3, 4, 6, 10, 11, 12].includes(frame.state);
    case "Missing seal":
      return !frame.missingSeal;
    case "Restore seal":
      return !!frame.missingSeal;
    case "Drop air":
      return !frame.airFault;
    case "Restore air":
      return !!frame.airFault;
  }
}
export function step(frame: Frame, action: Action | "tick"): Frame {
  if (action !== "tick" && !enabled(frame, action)) return frame;
  switch (action) {
    case "Start":
      return { ...frame, state: 3, station: 1 };
    case "Reset":
      return {
        ...initial,
        state: 15,
        station: 0,
        accepted: frame.accepted,
        rejected: frame.rejected,
        missingSeal: frame.missingSeal,
        heartbeat: frame.heartbeat,
      };
    case "Stop":
      return { ...frame, state: 7 };
    case "Hold":
      return { ...frame, state: 10 };
    case "Unhold":
      return { ...frame, state: 12 };
    case "Drop air":
      return { ...frame, state: 8, airFault: 1 };
    case "Restore air":
      return { ...frame, airFault: 0 };
    case "Clear":
      return { ...frame, state: 1 };
    case "Missing seal":
      return { ...frame, missingSeal: 1 };
    case "Restore seal":
      return { ...frame, missingSeal: 0 };
  }
  const updated = { ...frame, heartbeat: frame.heartbeat + 10 };
  const transitions: Record<number, number> = {
    1: 2,
    3: 6,
    7: 2,
    8: 9,
    10: 11,
    12: 6,
    15: 4,
    16: 17,
  };
  if (frame.state !== 6)
    return { ...updated, state: transitions[frame.state] ?? frame.state };
  const { phase, station } = frame;
  if (phase === 200) {
    if (station === 5)
      return {
        ...updated,
        state: 16,
        accepted: frame.accepted + Number(frame.inspection === 1),
        rejected: frame.rejected + Number(frame.inspection === 2),
      };
    const track = frame.track + 80;
    return track >= station * 560
      ? { ...updated, track, station: station + 1, indexing: 0, phase: 0 }
      : { ...updated, track, indexing: 1 };
  }
  updated.phase += 10;
  if (station === 1) updated.feed = Math.min(180, frame.feed + 20);
  if (station === 4 && updated.phase === 100) {
    updated.inspection = frame.missingSeal ? 2 : 1;
    updated.bright = frame.missingSeal ? 0 : 5;
  }
  if (station === 5) {
    updated.sortX = Math.min(frame.sortX + 20, 240);
    updated.sortY =
      (frame.inspection === 1 ? 1 : -1) *
      Math.min(Math.abs(frame.sortY) + 20, 120);
  }
  return updated;
}
