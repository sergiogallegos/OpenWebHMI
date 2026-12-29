import fixture from "../../../../examples/projects/arroyo-link/Arroyo_Link_Points.json" with { type: "json" };

export const { points, scenarios, alarms } = fixture;
export const stations = ["ORG", "BST", "RCV"];
export const tags = points.filter((point) => point.symbol);
export const path = (symbol: string) => "arroyo/" + symbol;
export const contract = new Map(points.map((point) => [point.id, point]));
export type Values = Record<string, number | boolean | null>;
const seed: Values = Object.fromEntries(
  points.map((point) => [point.id, point.initial]),
);
export function decode(id: string, value: number | boolean | null | undefined) {
  if (value == null) return "Unavailable";
  if (typeof value === "boolean") return value ? "Yes" : "No";
  const field = id.split(".").at(-1)!;
  const domain = (fixture.enum as Record<string, Record<number, string>>)[
    field
  ];
  return domain
    ? (domain[value] ?? "Unknown code " + value)
    : value.toLocaleString("en-US", { maximumFractionDigits: 4 });
}
export function valve(values: Values, key: string) {
  const open = values[key + ".OpenProof"],
    closed = values[key + ".ClosedProof"];
  if (open == null || closed == null || values[key + ".Traveling"] == null)
    return "No data";
  if (open && closed) return "Conflict";
  if (values[key + ".Traveling"]) return "Traveling";
  return open ? "Open" : closed ? "Closed" : "Unproven";
}
interface Incident {
  id: string;
  asset: string;
  priority: number;
  start: number;
  ack?: number;
  end?: number;
  hint: string;
}
interface Frame {
  time: number;
  values: Values;
  invalid: string[];
}
export class Line {
  t = 0;
  run = crypto.randomUUID();
  index: number;
  values: Values = {};
  history: Frame[] = [];
  incidents: Incident[] = [];
  events: { at: number; index: number; asset: string; text: string }[] = [];
  eligible = false;
  reason = "Collecting history";
  private source = { ...seed };
  private previousGap = new Set<string>();
  private counters = new Map<string, number>();
  private window: Values[] = [];
  private serial = 0;
  connected = true;
  constructor(index: number) {
    this.index = index;
    this.publish();
  }
  quality(station: string) {
    return fixture.enum.QualityCode[
      Number(this.values["Health." + station + ".QualityCode"])
    ];
  }
  fresh(station: string) {
    return (
      this.connected &&
      this.quality(station) === "GOOD" &&
      this.values["Health." + station + ".Age"] === 0
    );
  }
  log(asset: string, text: string) {
    this.events.push({ at: this.t, index: ++this.serial, asset, text });
    if (this.events.length > 5000) this.events.shift();
  }
  acknowledge(incident: Incident, operator: boolean) {
    if (
      !operator ||
      incident.ack !== undefined ||
      !this.incidents.includes(incident)
    )
      return;
    incident.ack = this.t;
    this.log(incident.asset, incident.id + " acknowledged");
    this.count();
  }
  private count() {
    this.values["Summary.ActiveAlarms"] = this.incidents.filter(
      (a) => a.end === undefined,
    ).length;
    this.values["Summary.Unacked"] = this.incidents.filter(
      (a) => a.ack === undefined,
    ).length;
  }
  private rule(
    id: string,
    asset: string,
    activate: boolean,
    clear: boolean,
    delay = 1,
    hold = 1,
  ) {
    const active = this.incidents.find(
      (a) => a.id === id && a.asset === asset && a.end === undefined,
    );
    const key = id + asset;
    const count = (active ? clear : activate)
      ? (this.counters.get(key) ?? 0) + 1
      : 0;
    if (count < (active ? hold : delay)) {
      this.counters.set(key, count);
      return;
    }
    this.counters.delete(key);
    const definition = alarms.find((item) => item.id === id)!;
    if (active) active.end = this.t;
    else
      this.incidents.unshift({
        id,
        asset,
        start: this.t,
        priority: definition.priority,
        hint: definition.detail,
      });
    this.log(asset, id + (active ? " returned" : " active"));
  }
  private publish() {
    const t = this.t,
      s = this.source;
    const actions = scenarios[this.index].stimuli.filter(
      (row) => Number(row[0]) <= t && Number(row[1]) > t,
    );
    const find = (name: string) => actions.find((row) => row[2] === name);
    this.connected = !find("mock_session_loss");
    const change = find("mock_duty_transition");
    const proof = !!change && t >= Number(change[0]) + 5;
    const flow = Number(seed["ORG.Flow"]) * (change && !proof ? 0.6 : 1);
    const delivery = flow * Number(find("delivery_factor")?.[4] ?? 1);
    const apparent = delivery * Number(find("meter_factor")?.[4] ?? 1);
    for (const station of stations) {
      s[station + ".Sequence"] = t;
      s[station + ".Flow"] = station === "RCV" ? delivery : flow;
    }
    for (const name of ["BST.P01", "BST.P02"]) {
      const first = name === "BST.P01";
      const running = first ? !change : proof;
      s[name + ".Available"] = !(first && change);
      s[name + ".RunRequest"] = first ? !change : !!change;
      s[name + ".RunProof"] = running;
      s[name + ".Speed"] = running ? 72 : 0;
      s[name + ".Power"] = running ? 80 : 0;
    }
    if (change && t === change[0])
      this.log("BST.P02", "Request on · proof pending");
    if (proof && t === Number(change?.[0]) + 5)
      this.log("BST.P02", "Run proof received");
    s["RCV.XV01.OpenProof"] = !find("position_unknown");
    s["RCV.XV01.Traveling"] = !!find("position_unknown") && t < 22;
    s["ORG.XV02.ClosedProof"] = !!find("contradictory_proofs");
    s["RCV.TK01.LevelValid"] = !find("level_invalid");
    if (find("training_note"))
      this.log("BST", "Shift note · observation pending, source age rising");
    if (find("new_epoch")) {
      s["RCV.Meter.Epoch"] = Number(s["RCV.Meter.Epoch"]) + 1;
      s["RCV.Meter.Total"] = 0;
      this.window = [];
      this.log("RCV.Meter", "Epoch changed · collecting new baseline");
    }
    s["ORG.Meter.Rate"] = flow;
    s["RCV.Meter.Rate"] = apparent;
    s["Transfer.InletTotal"] = s["ORG.Meter.Total"];
    s["Transfer.Phase"] =
      Number(s["Transfer.InletTotal"]) >= Number(s["Transfer.Target"]) ? 3 : 1;
    for (const name of ["ORG.TK01", "RCV.TK01"])
      s[name + ".Level"] =
        (100 * Number(s[name + ".Volume"])) / Number(s[name + ".Capacity"]);
    const values: Values = { ...seed };
    const invalid: string[] = [];
    for (const group of stations) {
      const gap = !this.connected || find("freeze_source")?.[3] === group;
      for (const point of tags)
        if (point.source === group)
          values[point.id] = gap
            ? (this.values[point.id] ?? null)
            : s[point.id];
      const age = t - Number(values[group + ".Sequence"]);
      const status =
        age >= 10
          ? 2
          : age >= 3
            ? 1
            : !gap && this.previousGap.has(group)
              ? 3
              : 0;
      values["Health." + group + ".Age"] = age;
      values["Health." + group + ".QualityCode"] = status;
      values["Health." + group + ".Missed"] = age;
      if (gap || status) invalid.push(group);
      if (gap) this.previousGap.add(group);
      else this.previousGap.delete(group);
      if (age === 1 || age === 10 || status === 3)
        this.log(
          group,
          age === 1
            ? "Awaiting update"
            : status === 3
              ? "Recovering"
              : "BAD · 10 s old",
        );
    }
    this.values = values;
    this.eligible =
      !invalid.length &&
      !!values["ORG.Meter.Valid"] &&
      !!values["RCV.Meter.Valid"];
    this.window = this.eligible ? [...this.window.slice(-60), values] : [];
    const valid = this.window.length === 61;
    this.reason = valid
      ? "Complete window"
      : !this.eligible
        ? "Missing fresh observations"
        : "Collecting consecutive samples";
    values["Balance.Valid"] = valid;
    values["Balance.Coverage"] =
      (Math.max(0, this.window.length - 1) * 100) / 60;
    if (valid) {
      const delta = (key: string) =>
        Number(values[key]) - Number(this.window[0][key]);
      const inlet = delta("ORG.Meter.Total"),
        outlet = delta("RCV.Meter.Total"),
        inventory = delta("SEG01.Inventory") + delta("SEG02.Inventory");
      values["Balance.Inlet"] = inlet;
      values["Balance.Outlet"] = outlet;
      values["Balance.InventoryChange"] = inventory;
      values["Balance.Residual"] = Number(
        (inlet - outlet - inventory).toFixed(6),
      );
    }
    const magnitude = Math.abs(Number(values["Balance.Residual"]));
    this.rule(
      "RESIDUAL",
      "Balance",
      valid && magnitude > 2,
      valid && magnitude < 1,
      3,
      3,
    );
    values["Balance.Advisory"] = this.incidents.some(
      (a) => a.id === "RESIDUAL" && a.end === undefined,
    );
    this.rule("SESSION", "gateway", !this.connected, !invalid.length);
    for (const group of stations)
      this.rule(
        "STATION_AGE",
        group,
        Number(values["Health." + group + ".Age"]) >= 3,
        this.fresh(group),
      );
    for (const asset of alarms.find((a) => a.id === "TRAVEL_UNKNOWN")!.asset) {
      const state = valve(values, asset),
        fresh = this.fresh(asset.split(".")[0]);
      this.rule(
        "TRAVEL_UNKNOWN",
        asset,
        fresh && ["Conflict", "Unproven"].includes(state),
        fresh && ["Open", "Closed"].includes(state),
        state === "Conflict" ? 1 : 3,
        2,
      );
    }
    for (const asset of alarms.find((a) => a.id === "TANK_QUALITY")!.asset) {
      const fresh = this.fresh(asset.split(".")[0]);
      this.rule(
        "TANK_QUALITY",
        asset,
        fresh && !values[asset + ".LevelValid"],
        fresh && !!values[asset + ".LevelValid"],
        1,
        2,
      );
    }
    this.count();
    const entered = Number(values["Transfer.InletTotal"]),
      target = Number(values["Transfer.Target"]);
    values["Summary.Confidence"] =
      invalid.length === 3 ? 2 : invalid.length ? 1 : 0;
    values["Summary.ServiceCode"] = invalid.length
      ? 0
      : entered >= target
        ? 3
        : flow === 0
          ? 2
          : flow < Number(seed["ORG.Flow"])
            ? 4
            : 1;
    const power = ["ORG", "BST"].reduce(
      (total, station) =>
        total +
        Number(values[station + ".P01.Power"]) +
        Number(values[station + ".P02.Power"]),
      0,
    );
    values["Summary.Power"] = invalid.length ? null : power;
    values["Summary.SpecificEnergy"] =
      invalid.length || flow <= 0 ? null : power / flow;
    values["Profile.S1.PressureDrop"] =
      this.fresh("ORG") && this.fresh("BST")
        ? Number(values["ORG.OutletPressure"]) -
          Number(values["BST.InletPressure"])
        : null;
    values["Profile.S2.PressureDrop"] =
      this.fresh("BST") && this.fresh("RCV")
        ? Number(values["BST.OutletPressure"]) -
          Number(values["RCV.InletPressure"])
        : null;
    const reliable = this.fresh("ORG") && !!values["ORG.Meter.Valid"];
    values["Batch.Percent"] = reliable
      ? Math.min(100, (100 * entered) / target)
      : null;
    values["Batch.Remaining"] = reliable ? Math.max(0, target - entered) : null;
    values["Batch.Eta"] =
      reliable && flow > 0 ? (3600 * (target - entered)) / flow : null;
    values["Batch.Front"] = reliable
      ? Math.min(100, (100 * entered) / 3600)
      : null;
    this.history.push({ time: t, values, invalid });
    if (this.history.length > 1801) this.history.shift();
    if (entered >= target) {
      this.log("Transfer", "Training complete · snapshot held");
      return;
    }
    // Integrate physical and observed streams separately after publishing this instant.
    s["ORG.Meter.Total"] = Number(s["ORG.Meter.Total"]) + flow / 3600;
    s["RCV.Meter.Total"] = Number(s["RCV.Meter.Total"]) + apparent / 3600;
    s["ORG.TK01.Volume"] = Number(s["ORG.TK01.Volume"]) - flow / 3600;
    s["RCV.TK01.Volume"] = Number(s["RCV.TK01.Volume"]) + delivery / 3600;
    s["SEG02.Inventory"] =
      Number(s["SEG02.Inventory"]) + (flow - delivery) / 3600;
  }
  advance(seconds = 1) {
    for (
      let step = 0;
      step < seconds && this.values["Transfer.Phase"] !== 3;
      step++
    ) {
      this.t++;
      this.publish();
    }
  }
}
