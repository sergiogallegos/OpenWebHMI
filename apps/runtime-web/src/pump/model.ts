export interface Specification {
  name: string;
  tanks: string[];
  pumps: string[];
  speed_pct: number;
  pressure_limit_kpa: number;
  pressure_binding: string;
}
interface Sample {
  minute: number;
  pressure: number | null;
  level: number | null;
}
export interface State {
  spec: Specification;
  minute: number;
  service: number;
  transferred: number;
  speed: number;
  automatic: boolean;
  filling: boolean;
  active: number | null;
  faults: boolean[];
  minutes: number[];
  loss: boolean;
  surge: boolean;
  history: Sample[];
  events: { minute: number; text: string }[];
}
type Command =
  | { type: "manual" | "auto" | "stop" | "pressure" | "loss" }
  | { type: "speed"; value: number }
  | { type: "start" | "fault"; index: number };

export function flow(state: State) {
  return state.loss ? null : state.active === null ? 0 : state.speed / 4;
}
export function pressure(state: State) {
  if (state.loss) return null;
  if (state.surge) return state.spec.pressure_limit_kpa + 40;
  return state.active === null ? 80 : 100 + state.speed * 2;
}
export function alarms(state: State) {
  if (state.loss) return ["Signal loss"];
  const active = state.spec.pumps
    .filter((_, index) => state.faults[index])
    .map((label) => label + " fault");
  if ((pressure(state) ?? 0) > state.spec.pressure_limit_kpa)
    active.push("High pressure");
  if (state.service <= 150) active.push("Low service level");
  if (state.service >= 900) active.push("High service level");
  return active;
}

function reconcile(previous: State, state: State): State {
  const next = { ...state };
  if (
    next.loss ||
    next.service >= 900 ||
    (next.active !== null && next.faults[next.active])
  )
    next.active = null;
  if (next.automatic && !next.loss) {
    // Preserve hysteresis through a signal outage or loss of all duty pumps.
    next.filling = next.service <= 350 || (next.filling && next.service < 750);
    if (!next.filling) next.active = null;
    else if (next.active === null) {
      const available = next.minutes
        .map((_, index) => index)
        .filter((index) => !next.faults[index]);
      next.active =
        available.sort(
          (left, right) => next.minutes[left] - next.minutes[right],
        )[0] ?? null;
    }
  }
  const before = alarms(previous),
    after = alarms(next);
  const changes = [
    ...after.filter((text) => !before.includes(text)),
    ...before
      .filter((text) => !after.includes(text))
      .map((text) => text + (next.loss ? " unavailable" : " cleared")),
  ];
  next.events = [
    ...changes.map((text) => ({ minute: next.minute, text })),
    ...previous.events,
  ].slice(0, 40);
  const sample = {
    minute: next.minute,
    pressure: pressure(next),
    level: next.loss ? null : next.service / 10,
  };
  next.history = [
    ...previous.history.filter((item) => item.minute < next.minute).slice(-60),
    sample,
  ];
  return next;
}

export function initial(spec: Specification): State {
  const state: State = {
    spec,
    minute: 0,
    service: 300,
    transferred: 0,
    speed: spec.speed_pct,
    automatic: true,
    filling: false,
    active: null,
    faults: spec.pumps.map(() => false),
    minutes: spec.pumps.map(() => 0),
    loss: false,
    surge: false,
    history: [],
    events: [],
  };
  return reconcile(state, state);
}
export function command(state: State, action: Command): State {
  const next = { ...state };
  switch (action.type) {
    case "auto":
    case "manual":
      if (state.automatic === (action.type === "auto")) return state;
      next.automatic = action.type === "auto";
      next.filling = next.active !== null;
      if (!next.automatic) next.active = null;
      break;
    case "speed":
      if (
        !state.loss &&
        Number.isInteger(action.value) &&
        action.value >= 40 &&
        action.value <= 100
      )
        next.speed = action.value;
      break;
    case "start":
      if (
        !state.automatic &&
        !state.loss &&
        state.active === null &&
        state.faults[action.index] === false &&
        state.service < 900
      )
        next.active = action.index;
      break;
    case "stop":
      if (!state.automatic) next.active = null;
      break;
    case "fault":
      next.faults = state.faults.map((fault, index) =>
        index === action.index ? !fault : fault,
      );
      break;
    case "pressure":
      next.surge = !next.surge;
      break;
    case "loss":
      next.loss = !next.loss;
      break;
  }
  return reconcile(state, next);
}

export function advance(state: State, count: number): State {
  for (let step = 0; step < count; step++) {
    // Two 1,000 L vessels share 1,000 L. Demand returns up to 15 L/min to the intake.
    const transfer = flow(state) ?? 0;
    const demand = state.loss ? 0 : Math.min(15, state.service);
    state = reconcile(state, {
      ...state,
      minute: state.minute + 1,
      service: state.service + transfer - demand,
      transferred: state.transferred + transfer,
      minutes: state.minutes.map(
        (minutes, index) => minutes + Number(index === state.active),
      ),
    });
  }
  return state;
}
