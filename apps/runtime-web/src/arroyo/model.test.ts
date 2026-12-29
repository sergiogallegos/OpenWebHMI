import { expect, it } from "vitest";
import { decode, Line, valve } from "./model";

function at(index: number, seconds: number) {
  const line = new Line(index);
  line.advance(seconds);
  return line;
}
it("S05 integrates reduced transfer through proof delay", () => {
  const line = at(5, 15);
  expect(line.values).toMatchObject({
    "BST.P01.Available": false,
    "BST.P02.RunRequest": true,
    "BST.P02.RunProof": false,
    "ORG.Flow": 2160,
  });
  line.advance(5);
  expect(line.values["BST.P02.RunProof"]).toBe(true);
  expect(line.values["ORG.Meter.Total"]).toBeCloseTo(18);
  expect(line.values["RCV.TK01.Volume"]).toBeCloseTo(5018);
});
it("S06 separates unknown indication from recovery", () => {
  const line = at(6, 22);
  expect(valve(line.values, "RCV.XV01")).toBe("Unproven");
  line.advance(24);
  expect(line.incidents[0]).toMatchObject({ start: 24, end: 46 });
  expect(line.incidents[0].ack).toBeUndefined();
});
it("S07 preserves independent metering", () => {
  const line = at(7, 25);
  expect(line.values["RCV.TK01.LevelValid"]).toBe(false);
  expect(line.values["RCV.Meter.Total"]).toBe(25);
  expect(line.incidents.map((i) => i.id)).toEqual(["TANK_QUALITY"]);
});
it("S08 retains one incident across escalation and the shift note", () => {
  const line = at(8, 30);
  const issue = line.incidents[0];
  expect(line.incidents).toHaveLength(1);
  line.acknowledge(issue, false);
  expect(issue.ack).toBeUndefined();
  line.acknowledge(issue, true);
  expect(line.quality("BST")).toBe("BAD");
  line.advance(21);
  expect(issue).toMatchObject({ start: 12, ack: 30, end: 51 });
  expect(
    line.events.some((e) => e.at === 25 && e.text.includes("Shift note")),
  ).toBe(true);
});
it("S09 rejects disconnected evidence and waits for fresh frames", () => {
  const line = at(9, 35);
  expect(line.connected).toBe(false);
  expect(line.values["Summary.ServiceCode"]).toBe(0);
  expect(line.values["Batch.Front"]).toBeNull();
  line.advance(10);
  expect(line.eligible).toBe(false);
  line.advance();
  expect(line.eligible).toBe(true);
});
it("S10 holds the final injection snapshot without declaring arrival", () => {
  const line = at(10, 1250);
  expect(line.t).toBe(1200);
  expect(line.values["Batch.Percent"]).toBe(100);
  expect(line.values["Batch.Front"]).toBeCloseTo(100 / 3);
  expect(line.values["RCV.BatchCode"]).toBe(1);
});
it("S11 distinguishes contradictory proofs, missing and true zero", () => {
  const line = at(11, 12);
  expect(valve(line.values, "ORG.XV02")).toBe("Conflict");
  expect(valve({}, "ORG.XV02")).toBe("No data");
  expect(decode("RCV.Flow", 0)).toBe("0");
  expect(decode("RCV.Flow", null)).toBe("Unavailable");
  expect(decode("RCV.BatchCode", 8)).toContain("Unknown code");
  expect(line.incidents[0].start).toBe(12);
});
