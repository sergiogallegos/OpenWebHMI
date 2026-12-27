import { expect, it } from "vitest";
import spec from "../../../../examples/authoring/pump.json";
import { initial, advance, pressure, flow, command, alarms } from "./model";

it("balances the two tanks and rotates duty across a deterministic day", () => {
  const start = initial(spec);
  expect(start.active).toBe(0);
  const day = advance(start, 1440);
  expect(day).toEqual(advance(advance(start, 720), 720));
  expect(day.minutes.every((value) => value > 0)).toBe(true);
  expect(day.transferred).toBe(
    day.minutes.reduce((sum, count) => sum + count, 0) * 20,
  );
  expect(day.service).toBeGreaterThanOrEqual(320);
  expect(day.service).toBeLessThanOrEqual(760);
  expect(day.history).toHaveLength(61);
  expect(start.minute).toBe(0);
});
it("isolates a failed pump, switches to reserve and enforces manual stops", () => {
  const start = initial(spec);
  const failed = command(start, { type: "fault", index: 0 });
  expect(failed.active).toBe(1);
  expect(alarms(failed)).toContain("P-101 fault");
  const manual = command(failed, { type: "manual" });
  expect(command(manual, { type: "start", index: 0 }).active).toBeNull();
  const running = command(manual, { type: "start", index: 2 });
  expect(command(running, { type: "start", index: 1 }).active).toBe(2);
  expect(command(running, { type: "stop" }).active).toBeNull();
  expect(advance(running, 200).active).toBeNull();
  expect(command(start, { type: "stop" }).active).toBe(0);
});
it("invalidates stale readings, records recovery and avoids false totals", () => {
  const start = command(initial(spec), { type: "pressure" });
  expect(pressure(start)).toBeGreaterThan(spec.pressure_limit_kpa);
  const stale = advance(command(start, { type: "loss" }), 10);
  expect(stale.active).toBeNull();
  expect(pressure(stale)).toBeNull();
  expect(flow(stale)).toBeNull();
  expect(stale.transferred).toBe(0);
  expect(stale.history.at(-1)?.pressure).toBeNull();
  const normal = command(command(stale, { type: "loss" }), {
    type: "pressure",
  });
  expect(alarms(normal)).toEqual([]);
  expect(
    normal.events.some((event) => event.text === "Signal loss cleared"),
  ).toBe(true);
  expect(normal.active).toBe(0);
});

it("keeps a filling request across loss above the start threshold", () => {
  const filling = advance(initial(spec), 15);
  expect(filling.service).toBe(375);
  const interrupted = command(filling, { type: "loss" });
  expect(command(interrupted, { type: "loss" }).active).toBe(1);
  const allFaulted = [0, 1, 2].reduce(
    (state, index) => command(state, { type: "fault", index }),
    filling,
  );
  expect(allFaulted.active).toBeNull();
  expect(command(allFaulted, { type: "fault", index: 2 }).active).toBe(2);
});

it("does not stop a manual pump when reselecting manual mode", () => {
  const manual = command(initial(spec), { type: "manual" });
  const running = command(manual, { type: "start", index: 1 });
  expect(command(running, { type: "manual" }).active).toBe(1);
});
