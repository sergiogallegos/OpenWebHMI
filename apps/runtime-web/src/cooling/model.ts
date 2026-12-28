export const instruments = {
  supply: ["TT-201", "Supply temperature", "°C"],
  returnTemp: ["TT-202", "Return temperature", "°C"],
  primaryIn: ["TT-101", "Chilled water in", "°C"],
  primaryOut: ["TT-102", "Chilled water out", "°C"],
  flow: ["FT-201", "Loop flow", "m³/h"],
  pressure: ["PT-201", "Header pressure", "kPa"],
  level: ["LT-101", "Tank level", "%"],
  valve: ["CV-101", "Valve position", "%"],
  pumpA: ["P-201A", "Pump A speed", "rpm"],
  pumpB: ["P-201B", "Pump B speed", "rpm"],
  load: ["Q-201", "Cooling load", "kW"],
  power: ["PWR-101", "Chiller power", "kW"],
  ambient: ["TT-001", "Outdoor air", "°C"],
} as const;
export type PlantTag = keyof typeof instruments;
export type PlantValues = Record<PlantTag, number | null>;
export const tags = Object.keys(instruments) as PlantTag[];
export const unavailable = Object.fromEntries(
  tags.map((tag) => [tag, null]),
) as PlantValues;
export const limit = 22;
export function sample(seconds: number, incident: boolean): PlantValues {
  const wave = Math.sin(seconds / 19) + 0.4 * Math.cos(seconds / 7);
  const flow = 180 + 4 * wave + 2 * Math.cos(seconds / 5);
  const supply = 18 + 0.31 * wave + (incident ? 6 : 0);
  const delta = 6 + 0.23 * Math.sin(seconds / 13);
  const load = flow * delta * 1.163;
  return {
    supply,
    returnTemp: supply + delta,
    primaryIn: supply - 5,
    primaryOut: supply - 5 + delta,
    flow,
    pressure: 255 + wave * 6,
    level: 68 + 1.7 * Math.sin(seconds / 23),
    valve: incident ? 98 : 62 + wave * 3,
    pumpA: 1450 + wave * 21,
    pumpB: 0,
    load,
    power: load / (incident ? 3.1 : 4),
    ambient: 28 + Math.sin(seconds / 90),
  };
}
export interface Snapshot {
  time: number;
  values: PlantValues;
  gap?: boolean;
}
interface Event {
  time: number;
  text: string;
  value: number | null;
}
export interface PlantState extends Snapshot {
  history: Snapshot[];
  events: Event[];
  high: boolean;
  seenSupply: boolean;
}
export function initial(offline: boolean, time: number): PlantState {
  const history = offline
    ? Array.from({ length: 301 }, (_, index) => ({
        time: time + (index - 300) * 1000,
        values: sample(index - 300, false),
      }))
    : [];
  return {
    time,
    history,
    values: history.at(-1)?.values ?? unavailable,
    events: [],
    high: false,
    seenSupply: offline,
  };
}
export function append(
  state: PlantState,
  values: PlantValues,
  time: number,
  gap = false,
): PlantState {
  const events = [...state.events];
  function record(text: string) {
    events.unshift({ time, text, value: values.supply });
  }
  if (
    state.seenSupply &&
    (state.values.supply === null) !== (values.supply === null)
  )
    record(
      values.supply === null
        ? "Supply measurement unavailable"
        : "Supply measurement restored",
    );
  const high = values.supply === null ? state.high : values.supply > limit;
  if (high !== state.high)
    record(high ? "Supply temperature high" : "Supply returned to range");
  // Keep a gap even when recovery lands on the same millisecond. At most
  // one accumulated gap and one regular reading per second over five minutes.
  const history = state.history.filter(
    (point) => point.time >= time - 300000 && point.time <= time,
  );
  if (gap && history.at(-1)?.gap) history.pop();
  history.push({ time, values, gap });
  return {
    time,
    values,
    history: history.slice(-2 * 301),
    events: events.slice(0, 100),
    high,
    seenSupply: state.seenSupply || values.supply !== null,
  };
}
