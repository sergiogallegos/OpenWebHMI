import { sample, type Frame } from "./motion";

export type Axis = "X" | "Y" | "Z";
export type Mode = "AUTO" | "JOG" | "MDI";
export const home = { X: 80, Y: 40, Z: 5 };
export interface Controller {
  phase: number;
  running: boolean;
  parts: number;
  mode: Mode;
  position: Record<Axis, number>;
  alarm: string;
  dry: boolean;
  single: boolean;
  optional: boolean;
  coolant: boolean;
  feed: number;
  speed: number;
  spindle: number;
  radius: number;
  depth: number;
}
export const initial: Controller = {
  phase: 0,
  running: true,
  parts: 0,
  mode: "AUTO",
  position: home,
  alarm: "",
  dry: false,
  single: false,
  optional: false,
  coolant: false,
  feed: 100,
  speed: 100,
  spindle: 0,
  radius: 25,
  depth: 2,
};

export function reset(state: Controller): Controller {
  return {
    ...state,
    phase: 0,
    running: false,
    mode: "AUTO",
    alarm: "",
    position: { ...home, X: 55 + state.radius },
    spindle: 0,
    coolant: false,
  };
}
export function start(state: Controller): Controller {
  return state.alarm || state.mode !== "AUTO"
    ? state
    : { ...state, running: true };
}
export function advance(state: Controller, elapsed: number): Controller {
  if (!state.running || state.alarm || state.mode !== "AUTO" || elapsed <= 0)
    return state;
  let phase = state.phase;
  let parts = state.parts;
  while (elapsed > 0) {
    const next =
      phase < 2000
        ? 2000
        : phase < 4000
          ? 4000
          : phase < 16000
            ? 16000
            : phase < 18000
              ? 18000
              : 20000;
    const rate = phase >= 2000 && phase < 18000 ? state.feed / 100 : 1;
    const remaining = (next - phase) / rate;
    if (elapsed < remaining)
      return { ...state, phase: phase + elapsed * rate, parts };
    elapsed -= remaining;
    phase = next % 20000;
    if (!phase && !state.dry) parts++;
    if (state.single || (!phase && state.optional))
      return { ...state, parts, phase, running: false };
  }
  return { ...state, parts, phase };
}
export function display(state: Controller): Frame {
  const frame = sample(state.phase);
  if (state.mode !== "AUTO")
    return {
      ...frame,
      Block: 0,
      PhaseMs: 0,
      Xmm: state.position.X,
      Ymm: state.position.Y,
      Zmm: state.position.Z,
      Rpm: (Math.abs(state.spindle) * state.speed) / 100,
      Parts: state.parts,
    };
  const depth = state.dry ? -1 : state.depth;
  return {
    ...frame,
    Parts: state.parts,
    Xmm: 55 + ((frame.Xmm - 55) * state.radius) / 25,
    Ymm: 40 + ((frame.Ymm - 40) * state.radius) / 25,
    Zmm: 5 - ((5 - frame.Zmm) * (5 + depth)) / 7,
    Rpm: Math.round((frame.Rpm * state.speed) / 100),
  };
}
export function manual(
  state: Controller,
  axis: Axis,
  delta: number,
): Controller {
  if (state.mode === "AUTO" || state.running || state.alarm) return state;
  const value = state.position[axis] + delta;
  const [min, max] = { X: [0, 110], Y: [0, 80], Z: [-2, 30] }[axis];
  if (!Number.isFinite(value) || value < min || value > max)
    return {
      ...state,
      spindle: 0,
      coolant: false,
      alarm:
        "101 · " + axis + " travel exceeded (" + min + " to " + max + " mm)",
    };
  return {
    ...state,
    position: { ...state.position, [axis]: Math.round(value * 1000) / 1000 },
  };
}

export function mdi(state: Controller, line: string): Controller {
  if (state.mode !== "MDI" || state.alarm) return state;
  const text = line.trim().toUpperCase();
  const match = /^G0?0\s*([XYZ])\s*(-?\d+(?:\.\d{1,3})?)$/.exec(text);
  if (match) {
    const axis = match[1] as Axis;
    return manual(state, axis, Number(match[2]) - state.position[axis]);
  }
  if (text === "M03" || text === "M04" || text === "M05")
    return {
      ...state,
      spindle: text === "M03" ? 6000 : text === "M04" ? -6000 : 0,
    };
  if (text === "M08" || text === "M09")
    return { ...state, coolant: text === "M08" };
  return {
    ...state,
    spindle: 0,
    coolant: false,
    alarm: "102 · Unsupported MDI block. Try G00 X50 or M03.",
  };
}
