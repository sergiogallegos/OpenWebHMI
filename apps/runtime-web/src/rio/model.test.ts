import { expect, it } from "vitest";
import { Water, decode, snapshot, remote, binding, points } from "./model";
import { frame, play } from "./replay";
function at(scenario: string, t: number) {
  const water = new Water();
  play(water, scenario, t + 1);
  return water;
}
it("W11 isolates the missing lift and waits for recovery", () => {
  const plant = at("W11", 50);
  expect(plant.values["WetWell.Discharge"]).toBeNull();
  expect(plant.raw["WetWell.Discharge"]).toBe(45);
  expect(plant.values["Headworks.Inflow"]).toBe(77);
  expect(plant.incidents).toHaveLength(1);
  expect(plant.incidents[0].start).toBe(32);
  play(plant, "W11", 10);
  expect(plant.values["Health.LIFT.QualityCode"]).toBe(3);
  play(plant, "W11", 1);
  expect(plant.incidents[0].end).toBe(61);
  expect(plant.values["WetWell.Discharge"]).toBe(77);
  expect(plant.values["KPI.WasteIntensity"]).toBeNull();
});
it("W00 matches energy and water accounting", () => {
  const water = at("W00", 120);
  expect(Object.keys(water.values).length).toBe(162);
  for (const [id, target] of Object.entries({
    WaterPower: 50,
    WastePower: 56,
    TotalPower: 106,
    WaterEnergy: 1.66667,
    WasteEnergy: 1.86667,
    WaterDelivered: 7.2,
    WasteTreated: 5.28,
    WaterIntensity: 0.23148,
    WasteIntensity: 0.353535,
    ReuseShare: 31.81818,
  }))
    expect(water.values["KPI." + id]).toBeCloseTo(target, 4);
});
it("W01 and W02 separate request, proof and storage", () => {
  const storm = at("W01", 37);
  expect(storm.values).toMatchObject({
    "Lift02.Request": true,
    "Lift02.RunProof": false,
  });
  play(storm, "W01", 63);
  expect(storm.values).toMatchObject({
    "WetWell.Volume": 13.28,
    "Equalization.Volume": 101.92,
  });
  play(storm, "W01", 40);
  expect(storm.values).toMatchObject({
    "WetWell.Volume": 12,
    "Equalization.Volume": 103.2,
  });
  const failed = at("W02", 100);
  expect(failed.values["WetWell.Volume"]).toBe(15.2);
  const alarm = failed.incidents[0];
  expect(alarm.start).toBe(43);
  failed.ack(alarm, false);
  expect(alarm.ack).toBeUndefined();
  failed.ack(alarm, true);
  expect(alarm.end).toBeUndefined();
  play(failed, "W02", 40);
  expect(alarm.end).toBe(140);
});
it("W03–W10 preserve independent evidence", () => {
  expect(at("W03", 40).values).toMatchObject({
    "FilterA.Turbidity": null,
    "Finished.Flow": 60,
  });
  expect(at("W04", 75).values["Aeration.DO"]).toBe(1.4);
  expect(at("W05", 61).incidents).toHaveLength(1);
  expect(at("W06", 80).values["Reservoir.Volume"]).toBe(298.5);
  expect(at("W07", 80).values["Reservoir.Volume"]).toBe(298.8);
  expect(at("W08", 100).incidents.map((i) => i.code)).toEqual([
    "PRESSURE_PAIR",
  ]);
  expect(at("W09", 80).values["Secondary.Blanket"]).toBe(1.45);
  const meter = at("W10", 120);
  expect(meter.values["KPI.WaterIntensity"]).toBeNull();
  expect(meter.partial.WaterDelivered).toBeCloseTo(5.4);
});
it("accepts only coherent read-only words, handles wrap and rejects late samples", () => {
  expect(points.every((p) => p.access === "read")).toBe(true);
  const samples = Object.fromEntries(
    remote.map((p) => [
      binding(p.id),
      {
        driver_ts_ms: 4,
        value: { type: "int" as const, value: p.initial_raw! },
        ts: 5,
        quality: "good" as const,
      },
    ]),
  );
  expect(snapshot(samples)?.values["Raw.Flow"]).toBe(62);
  samples[binding("Raw.Flow")].driver_ts_ms = 5;
  expect(snapshot(samples)).toBeUndefined();
  expect(decode("Unknown", 0)).toBeNull();
  expect(decode("Lift02.RunProof", 2)).toBeNull();
  expect(decode("Raw.Flow", 65536)).toBeNull();
  const plant = new Water();
  plant.ingest({ ...frame("W00", 0), "DIST.Sequence": 65535 }, 0, 10);
  plant.ingest({ ...frame("W00", 1), "DIST.Sequence": 0 }, 1, 11);
  expect(plant.values["Health.DIST.QualityCode"]).toBe(0);
  plant.lost();
  plant.ingest(frame("W00", 1), 1, 11);
  expect(plant.values).toEqual({});
  plant.ingest(frame("W00", 2), 2, 12);
  expect(plant.values["Health.DIST.QualityCode"]).toBe(3);
});
