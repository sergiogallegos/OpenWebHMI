import { expect, it } from "vitest";
import { append, initial, sample, tags, unavailable } from "./model";

it("keeps heat balance and exposes a high supply exercise", () => {
  const normal = sample(12, false);
  expect(Object.keys(normal)).toHaveLength(13);
  expect(normal.load).toBeCloseTo(
    normal.flow! * (normal.returnTemp! - normal.supply!) * 1.163,
  );
  expect(normal.supply).toBeLessThan(22);
  expect(sample(12, true).supply).toBeGreaterThan(22);
});
it("distinguishes missing quality from recovery, with no repeated events", () => {
  let state = initial(false, 0);
  expect(tags.every((key) => state.values[key] === null)).toBe(true);
  for (const [index, value] of [
    sample(0, true),
    sample(1, true),
    unavailable,
    sample(2, true),
    sample(3, false),
  ].entries())
    state = append(state, value, index + 1);
  expect(state.events.map((event) => event.text)).toEqual([
    "Supply returned to range",
    "Supply measurement restored",
    "Supply measurement unavailable",
    "Supply temperature high",
  ]);
  expect(state.history[2].values.supply).toBeNull();
});
it("limits recorded history to five minutes and retains the latest snapshot", () => {
  const state = append(initial(true, 0), sample(1, false), 301000);
  expect(state.history).toHaveLength(1);
  expect(state.values.pumpB).toBe(0);
});
it("does not report recovery before the first good measurement", () => {
  const waiting = append(initial(false, 0), unavailable, 100);
  const live = append(waiting, sample(1, false), 1100);
  expect(live.events).toEqual([]);
});
