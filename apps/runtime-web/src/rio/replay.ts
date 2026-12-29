import data from "../../../../examples/projects/rio-claro/traces.json";
import { remote, Water, type Values } from "./model";
const traces: Record<string, Record<string, (number | boolean)[]>> = data;
export function frame(scenario: string, time: number): Values {
  if (
    !Object.hasOwn(traces, scenario) ||
    !Number.isInteger(time) ||
    time < 0 ||
    time > 180
  )
    throw Error("Outside fixture");
  return Object.fromEntries(
    remote.map((p) => [p.id, traces[scenario][p.id]?.[time] ?? p.initial]),
  );
}
export function play(water: Water, scenario: string, seconds: number) {
  const end = Math.min(180, water.t + seconds);
  for (let step = water.t + 1; step <= end; step++)
    water.ingest(frame(scenario, step), step, step * 1000);
}
