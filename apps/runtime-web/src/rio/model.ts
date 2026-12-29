import input from "../../../../examples/projects/rio-claro/Rio_Claro_Points.json" with { type: "json" };
import type { HistoryFrame, Inputs } from "../kits/Station";
export const { points, scenarios, alarms } = input;
export const groups = input.modbus.blocks.map((block) => block.group);
export const remote = points.filter((p) => p.offset !== undefined);
export const map = new Map(points.map((p) => [p.id, p]));
export const binding = (id: string) => "rio/" + id.replaceAll(".", "_");
export type Values = HistoryFrame["values"];
export const quality = ["Fresh", "Stale", "Bad", "Recovering"];
export const unit = (key: string) =>
  map.get(key)?.unit.replace("m3", "m³") ?? "";
export const group = (key: string) => map.get(key)?.group ?? "LOCAL";
const flags: Record<string, string> = {
  "Raw.Turbidity": "Raw.AnalyzerValid",
  "Raw.PH": "Raw.AnalyzerValid",
  "FilterA.Turbidity": "FilterA.QualityValid",
  "FilterB.Turbidity": "FilterB.QualityValid",
  "Finished.Turbidity": "Finished.AnalyzerValid",
  "Finished.PH": "Finished.AnalyzerValid",
  "Aeration.DO": "Aeration.ProbeValid",
  "Zone.Flow": "Zone.MeterValid",
  "Secondary.Blanket": "Secondary.BlanketValid",
  "Reuse.Flow": "Reuse.MeterValid",
  "Effluent.Turbidity": "Effluent.AnalyzerValid",
  "WetWell.Level": "WetWell.LevelValid",
  "WetWell.Volume": "WetWell.LevelValid",
  "Reservoir.Level": "Reservoir.LevelValid",
  "Reservoir.Volume": "Reservoir.LevelValid",
};
export function decode(key: string, value: unknown) {
  const point = map.get(key);
  if (
    !point?.divisor ||
    typeof value !== "number" ||
    !Number.isInteger(value) ||
    value < 0 ||
    value > 65535
  )
    return null;
  return point.kind === "bool"
    ? value > 1
      ? null
      : value === 1
    : value / point.divisor;
}
export function snapshot(samples: Inputs) {
  let stamp: number | undefined;
  const values: Values = {};
  for (const point of remote) {
    const sample = samples[binding(point.id)];
    if (
      !sample ||
      sample.quality !== "good" ||
      !("driver_ts_ms" in sample) ||
      typeof sample.driver_ts_ms !== "number"
    )
      return;
    stamp ??= sample.driver_ts_ms;
    if (stamp !== sample.driver_ts_ms) return;
    values[point.id] = decode(point.id, sample.value.value);
  }
  return { stamp: stamp!, values };
}
interface Issue {
  key: string;
  code: string;
  start: number;
  end?: number;
  ack?: number;
  age: number;
  priority: string;
}
export class Water {
  run = crypto.randomUUID();
  values: Values = {};
  raw: Values = {};
  history: HistoryFrame[] = [];
  incidents: Issue[] = [];
  events: {
    t: number;
    key: string;
    message: string;
    sequence: number | boolean | null;
    receipt: number;
  }[] = [];
  private last: Record<string, number> = {};
  private initial: Values = {};
  private timers = new Map<string, number>();
  incomplete = new Set<string>();
  partial: Record<string, number> = {
    WaterEnergy: 0,
    WasteEnergy: 0,
    WaterDelivered: 0,
    WasteTreated: 0,
  };
  receipt = -1;
  t = -1;
  private started = 0;
  private offline = false;
  lost() {
    if (this.offline || this.t < 0) return;
    this.offline = true;
    this.incomplete = new Set(Object.keys(this.partial));
    this.log("Session", "Unavailable");
    this.values = {};
    this.timers.clear();
  }
  log(key: string, message: string) {
    this.events.push({
      t: this.t,
      key,
      message,
      sequence: this.raw[group(key) + ".Sequence"] ?? null,
      receipt: this.receipt,
    });
    if (this.events.length > 5000) this.events.shift();
  }
  ack(issue: Issue, permitted: boolean) {
    if (
      !permitted ||
      issue.ack !== undefined ||
      !this.incidents.includes(issue)
    )
      return;
    issue.ack = this.t;
    this.log(issue.key, "Acknowledged");
  }
  private condition(
    code: string,
    key: string,
    on: boolean,
    off: boolean,
    delay = 0,
    hold = 0,
  ) {
    const token = code + key;
    const current = this.incidents.find(
      (i) => i.code === code && i.key === key && i.end === undefined,
    );
    if (!(current ? off : on)) {
      this.timers.delete(token);
      return;
    }
    const since = this.timers.get(token) ?? this.t;
    this.timers.set(token, since);
    if (this.t - since < (current ? hold : delay)) return;
    if (current) current.end = this.t;
    else
      this.incidents.unshift({
        code,
        key,
        start: this.t,
        age: Number(this.values["Health." + group(key) + ".Age"]),
        priority: alarms.find((a) => a.code === code)!.priority,
      });
    this.log(key, code + (current ? " returned" : " active"));
    this.timers.delete(token);
  }
  ingest(raw: Values, elapsed: number, receipt: number) {
    if (receipt <= this.receipt) return;
    const previous = this.values,
      prior = this.raw;
    const dt = this.t < 0 ? 0 : elapsed - this.t;
    if (this.t < 0) this.started = elapsed;
    this.t = elapsed;
    this.receipt = receipt;
    this.raw = raw;
    const v: Values = { ...raw };
    this.values = v;
    const invalid: string[] = [];
    for (const name of groups) {
      const key = name + ".Sequence",
        health = "Health." + name + ".";
      const advanced = raw[key] !== prior[key];
      const reset =
        advanced &&
        Number(raw[key]) < Number(prior[key]) &&
        !(prior[key] === 65535 && raw[key] === 0);
      if (advanced || this.last[name] === undefined) this.last[name] = elapsed;
      const age = Math.max(0, elapsed - this.last[name]);
      const old = Number(previous[health + "QualityCode"] ?? 0);
      const state =
        raw[name + ".SourceValid"] !== true || raw[key] == null || age >= 10
          ? 2
          : age >= 3
            ? 1
            : this.offline ||
                reset ||
                ((old === 1 || old === 2) && advanced) ||
                (!advanced && old === 3)
              ? 3
              : 0;
      v[health + "Age"] = age;
      v[health + "QualityCode"] = state;
      if (state || (!advanced && this.history.length)) invalid.push(name);
      if (state === 2 && old === 1) this.log(key, "Escalation · Bad");
      this.condition(
        "DATA_AGE",
        key,
        state === 1 || state === 2,
        state === 0 && advanced,
      );
      if (name === "LIFT" && prior[key] != null && !advanced && age === 1)
        this.log(key, "Awaiting new lift sequence");
    }
    this.offline = false;
    for (const p of remote)
      if (
        invalid.includes(p.group) ||
        (flags[p.id] && raw[flags[p.id]] !== true)
      )
        v[p.id] = null;
    for (const key of [
      "WetWell.Inflow",
      "Lift02.Request",
      "Lift02.RunProof",
      "FilterA.WashActive",
      "Blower01.Speed",
    ]) {
      if (previous[key] != null && v[key] != null && previous[key] !== v[key])
        this.log(key, String(previous[key]) + " → " + v[key]);
    }
    const compute = (
      key: string,
      keys: string[],
      fn: (...args: number[]) => number | null,
    ) => {
      v["KPI." + key] = keys.every((name) => typeof v[name] === "number")
        ? fn(...keys.map((name) => Number(v[name])))
        : null;
    };
    const sum = (...numbers: number[]) => numbers.reduce((a, b) => a + b, 0);
    compute(
      "WaterPower",
      [
        "Intake01.Power",
        "Intake02.Power",
        "HighLift01.Power",
        "HighLift02.Power",
      ],
      sum,
    );
    compute(
      "WastePower",
      ["Lift01.Power", "Lift02.Power", "Blower01.Power", "Blower02.Power"],
      sum,
    );
    compute("TotalPower", ["KPI.WaterPower", "KPI.WastePower"], sum);
    compute("ReuseShare", ["Reuse.Flow", "Effluent.Flow"], (reuse, total) =>
      total > 0 ? (100 * reuse) / total : null,
    );
    compute(
      "PressureDifference",
      ["Zone.Pressure", "Zone.ReferencePressure"],
      (a, b) => Math.abs(a - b),
    );
    compute("FilteredFlow", ["FilterA.Flow", "FilterB.Flow"], sum);
    for (const [tank, name] of [
      ["WetWell", "Wet"],
      ["Equalization", "Eq"],
      ["Reservoir", "Water"],
    ]) {
      const key = tank + ".Volume";
      if (v[key] != null) this.initial[key] ??= v[key];
      compute(
        name + "StorageChange",
        [key],
        (volume) => volume - Number(this.initial[key]),
      );
    }
    for (const [name, key, scale] of [
      ["WaterEnergy", "KPI.WaterPower", 3600],
      ["WasteEnergy", "KPI.WastePower", 3600],
      ["WaterDelivered", "Zone.Flow", 1000],
      ["WasteTreated", "Effluent.Flow", 1000],
    ] as const) {
      if (elapsed !== this.started) {
        if (
          previous[key] == null ||
          dt <= 0 ||
          dt > 1.75 ||
          (v[key] == null && key !== "Zone.Flow")
        )
          this.incomplete.add(name);
        else this.partial[name] += (Number(previous[key]) * dt) / scale;
      }
      if (v[key] == null) this.incomplete.add(name);
      v["KPI." + name] = this.incomplete.has(name) ? null : this.partial[name];
    }
    for (const [name, volume] of [
      ["Water", "WaterDelivered"],
      ["Waste", "WasteTreated"],
    ])
      compute(
        name + "Intensity",
        ["KPI." + name + "Energy", "KPI." + volume],
        (energy, amount) => (amount > 0 ? energy / amount : null),
      );
    const request = v["Lift02.Request"],
      proof = v["Lift02.RunProof"];
    this.condition(
      "MISSING_PROOF",
      "Lift02.RunProof",
      request === true && proof === false,
      request === false || proof === true,
      6,
    );
    const difference = v["KPI.PressureDifference"];
    this.condition(
      "PRESSURE_PAIR",
      "Zone.Pressure",
      difference != null && Number(difference) > 25,
      difference != null && Number(difference) < 10,
      5,
      5,
    );
    for (const flag of new Set(Object.values(flags))) {
      if (flag.includes("Level") || flag.includes("Blanket")) continue;
      this.condition(
        flag.includes("Meter") ? "METER_GAP" : "INVALID_ANALYZER",
        flag,
        v[flag] === false,
        v[flag] === true,
        0,
        1,
      );
    }
    this.history.push({ time: elapsed, values: v, invalid });
    if (this.history.length > 1801) this.history.shift();
  }
}
