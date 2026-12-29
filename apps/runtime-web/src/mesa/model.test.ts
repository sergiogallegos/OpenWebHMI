import { expect, it } from "vitest";
import { Plant, nominal, points } from "./model";

it("keeps recovered flow separate from redundancy", () => {
  const plant = new Plant(1);
  plant.advance(10);
  expect(plant.values["FWS.P01.Trip"]).toBe(true);
  plant.advance(2);
  expect(plant.values["FWS.P03.RunRequest"]).toBe(true);
  expect(plant.values["FWS.P03.RunProof"]).toBe(false);
  plant.advance(3);
  expect(plant.values["FWS.P03.RunProof"]).toBe(true);
  plant.advance(10);
  expect(plant.values["FWS.Flow"]).toBeCloseTo(nominal);
  expect(plant.values["Site.PumpReserve"]).toBe("NO_SPARE");
  plant.advance(19);
  expect(plant.values["FWS.P01.Available"]).toBe(false);
  plant.advance(1);
  expect(plant.values["Site.PumpReserve"]).toBe("N_PLUS_1");
  expect(plant.values["FWS.P01.RunProof"]).toBe(false);
});
it("conserves steady state over ten minutes", () => {
  const plant = new Plant(0);
  plant.advance(600);
  expect(points.length).toBe(353);
  expect(plant.values["Meters.FacilityEnergy"]).toBeCloseTo(300);
  expect(plant.values["Meters.ItEnergy"]).toBeCloseTo(1600 / 6);
  expect(plant.values["FWS.Supply"]).toBeCloseTo(20);
  expect(plant.interval(600)).toMatchObject({
    pue: expect.closeTo(1.125),
    wue: 0,
  });
  expect(plant.events).toHaveLength(0);
});

function run(scenario: number, seconds: number) {
  const plant = new Plant(scenario);
  plant.advance(seconds);
  expect(plant.dropped).toBe(0);
  return plant;
}
it("S02 and S03 distinguish failed proof from exclusion", () => {
  const plant = run(2, 17);
  expect(plant.alarms.some((a) => a.label === "P03 start failed")).toBe(false);
  plant.advance(3);
  expect(plant.alarms.find((a) => a.label === "P03 start failed")?.start).toBe(
    18,
  );
  expect(
    plant.alarms.find((a) => a.label === "Header flow deficit")?.start,
  ).toBe(20);
  expect(plant.unmetHeat).toBeGreaterThan(0);
  expect(plant.number("FWS.Supply")).toBeGreaterThan(20);
  const excluded = run(3, 5);
  expect(excluded.values["Site.PumpReserve"]).toBe("NO_SPARE");
  excluded.advance(30);
  expect(excluded.history["FWS.P03.RunRequest"].map((s) => s.value)).toEqual([
    false,
  ]);
});
it("S04 isolates a branch and S05 delays both transitions", () => {
  const branch = run(4, 80);
  expect(branch.number("H02.R08.LiquidReturn")).toBeCloseTo(42, 1);
  expect(branch.number("H02.R07.LiquidReturn")).toBeCloseTo(34);
  expect(run(5, 41).alarms[0]).toMatchObject({
    start: 20,
    end: 40,
    label: "H01 valve mismatch",
  });
});
it("S06 heats the loop and S07 heats the restricted hall", () => {
  const weather = run(6, 70);
  expect(weather.number("Weather.DryBulb")).toBe(35);
  expect(weather.values["FWS.DC01.FanSpeed"]).toBe(100);
  const before = weather.number("FWS.Supply");
  weather.advance();
  expect((weather.number("FWS.Supply") - before) * 42000).toBeCloseTo(
    weather.unmetHeat,
  );
  const fan = run(7, 80);
  expect(fan.number("H01.Air.AisleDeltaP")).toBeLessThan(9);
  expect(fan.number("H01.HottestInlet")).toBeGreaterThan(29);
  expect(fan.alarms.some((a) => a.label.endsWith("high inlet"))).toBe(true);
});
it("S08 separates UPS support from loss of output", () => {
  const battery = run(8, 12);
  expect(battery.number("Power.A.Battery")).toBeLessThan(100);
  expect(battery.number("Power.B.UpsOutput")).toBe(800);
  const lost = run(13, 12);
  expect(lost.number("Power.B.UpsOutput")).toBe(1600);
  expect(lost.number("H02.R08.FeedA")).toBe(0);
  expect(lost.unmetPower).toBe(0);
});
it("S09 acknowledgement cannot remove a leak", () => {
  const plant = run(9, 15),
    alarm = plant.alarms[0];
  plant.acknowledge(alarm, "Viewer");
  expect(alarm.ack).toBeUndefined();
  plant.acknowledge(alarm, "Operator");
  expect(alarm.ack).toBe(15);
  expect(plant.values["H02.R04.Leak"]).toBe(true);
  expect(plant.number("Site.ActiveAlarms")).toBe(1);
});
it("S10 freezes only the interrupted source and requires two fresh samples", () => {
  const plant = run(10, 13);
  const key = "H01.CDU.TcsFlow";
  expect(plant.samples[key]).toMatchObject({ sourceTime: 9, quality: "Stale" });
  expect(plant.samples["FWS.Flow"].quality).toBe("Good");
  plant.advance(17);
  expect(plant.samples[key].quality).toBe("Bad");
  expect(plant.interval(15).reason).toBe("Incomplete quality");
  plant.advance();
  expect(plant.samples[key].quality).toBe("Good");
  expect(plant.history[key].some((sample) => sample.quality === "Bad")).toBe(
    true,
  );
  expect(plant.alarms).toHaveLength(1);
});
it("S11 preserves uncertainty and S12 invalidates only affected windows", () => {
  const frozen = run(11, 32);
  expect(frozen.samples["H01.R01.Inlet"].quality).toBe("Uncertain");
  expect(frozen.samples["Site.HottestInlet"].quality).toBe("Uncertain");
  const meter = run(12, 32);
  expect(meter.interval(15).reason).toBe("Meter reset");
  meter.advance(15);
  expect(meter.interval(15).pue).toBeCloseTo(1.125);
});
