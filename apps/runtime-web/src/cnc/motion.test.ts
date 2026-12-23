import { expect, it } from "vitest";
import { sample, decode } from "./motion";
import {
  advance,
  initial,
  manual,
  mdi,
  start,
  reset,
  display,
} from "./controller";

it("holds at a block boundary, resumes at the selected feed and excludes dry runs", () => {
  const held = advance({ ...initial, single: true }, 2300);
  expect(held.running).toBe(false);
  expect(held.phase).toBe(2000);
  expect(advance(held, 900)).toEqual(held);
  expect(advance(start({ ...held, feed: 50 }), 500).phase).toBe(2250);
  const dry = { ...initial, dry: true, phase: 9500 };
  expect(display(dry).Zmm).toBeGreaterThan(0);
  expect(advance(dry, 10500).parts).toBe(0);
  expect(advance({ ...dry, dry: false }, 10500).parts).toBe(1);
});

it("limits manual moves to the virtual envelope and resets faults without losing counts", () => {
  const jog = { ...reset(initial), mode: "JOG" as const, parts: 12 };
  expect(manual(jog, "X", 10).position.X).toBe(90);
  const fault = manual(jog, "X", 999);
  expect(fault.alarm).toContain("travel");
  expect(fault.position.X).toBe(80);
  expect(start(fault).running).toBe(false);
  expect(reset(fault)).toMatchObject({ parts: 12, alarm: "", running: false });
  expect(manual(initial, "Y", 1)).toEqual(initial);
});

it("accepts only supported MDI blocks and leaves AUTO unaffected", () => {
  const state = { ...reset(initial), mode: "MDI" as const };
  expect(mdi(state, "G00 X50").position.X).toBe(50);
  expect(mdi(state, "M04").spindle).toBe(-6000);
  expect(mdi(state, "M08").coolant).toBe(true);
  expect(mdi(state, "G00 X50 Y20").alarm).toContain("Unsupported");
  expect(mdi(initial, "M04")).toBe(initial);
});

it("plunges, mills a 50 mm circle, retracts and counts a completed part", () => {
  expect(sample(0)).toMatchObject({ Rpm: 0, Zmm: 5, Block: 10 });
  expect(sample(3000).Zmm).toBe(1.5);
  for (const [index, [x, y]] of [
    [80, 40],
    [55, 65],
    [30, 40],
    [55, 15],
  ].entries()) {
    const frame = sample(4000 + index * 3000);
    expect(frame.Xmm).toBeCloseTo(x);
    expect(frame.Ymm).toBeCloseTo(y);
    expect(frame.Zmm).toBe(-2);
    expect(frame.Block).toBe(30);
  }
  expect(sample(17000).Zmm).toBe(1.5);
  expect(sample(19000).Rpm).toBe(3000);
  expect(sample(20000)).toEqual({ ...sample(0), Parts: 1 });
});

it("withholds incomplete, invalid or stale telemetry", () => {
  const frame = sample(8000);
  expect(decode(frame, 50)).toEqual(frame);
  expect(decode({ ...frame, Xmm: undefined }, 0)).toBeNull();
  expect(decode({ ...frame, Zmm: NaN }, 0)).toBeNull();
  expect(decode({ ...frame, Block: 60 }, 0)).toBeNull();
  expect(decode(frame, 2001)).toBeNull();
});
