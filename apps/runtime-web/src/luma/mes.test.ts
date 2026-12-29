import { it, expect } from "vitest";
import { replay } from "./replay";
import { validate } from "./mes";
import example from "../../../../examples/projects/luma-batch/Luma_Example_EBR.json";

it("keeps B11 pending, receiver commit, lost ACK and review separate", () => {
  const { frames, record } = replay("B11");
  expect(frames[165]).toMatchObject({
    "Batch.Done": true,
    "MES.QueueDepth": 94,
    "Quality.Status": "AWAITING_REVIEW",
  });
  expect(record(165).events.length).toBe(24);
  expect(record(165).report).toBeNull();
  expect(record(180).events.length).toBe(25);
  expect(frames[180]["MES.LastAck"]).toBe(24);
  expect(frames[181]["MES.DuplicateReceipts"]).toBe(1);
  expect(record(188)).toEqual(example);
});
it("validates every received prefix and repeat across 12 scenarios", () => {
  for (let index = 0; index < 12; index++) {
    const run = "B" + String(index).padStart(2, "0"),
      source = replay(run);
    for (const [t, frame] of source.frames.entries()) {
      const record = source.record(t);
      validate({ run, record });
      expect(record.events.length).toBe(frame["MES.Received"]);
      expect(record.events.every((event) => event.tick <= t)).toBe(true);
    }
    const final = { run, record: source.record(210) };
    expect(validate(final, final)).toBe(final);
  }
});
it("refuses cursor regression, conflicting payloads, foreign or repeated serials and disorder", () => {
  const source = replay("B11");
  const prior = { run: "1", record: source.record(180) };
  expect(() =>
    validate({ run: "1", record: source.record(165) }, prior),
  ).toThrow();
  for (const mutate of ["conflict", "foreign", "duplicate", "order"]) {
    const current = structuredClone(prior);
    const events = current.record.events;
    if (mutate === "conflict") events[0].tick = 2;
    if (mutate === "foreign") events[0].batch = "wrong";
    if (mutate === "duplicate") events[12].data.serial = events[11].data.serial;
    if (mutate === "order") events.reverse();
    expect(() =>
      validate(current, mutate === "conflict" ? prior : undefined),
    ).toThrow();
  }
});
it("rejects altered work orders, fabricated reports and inconsistent chronology", () => {
  for (const field of ["order", "report", "tick", "cursor", "id"]) {
    const record = structuredClone(example) as import("./mes").RecordFile;
    if (field === "order") record.order.product = "foreign";
    if (field === "report") record.report!.status = "foreign";
    if (field === "tick") record.events[12].tick = -1;
    if (field === "cursor") record.events = [];
    if (field === "id") record.events[12].id = "foreign";
    expect(() => validate({ run: "one", record }), field).toThrow();
  }
});
