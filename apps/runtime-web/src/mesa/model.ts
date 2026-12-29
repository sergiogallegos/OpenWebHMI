import fixture from "../../../../examples/projects/mesa-compute/Mesa_Compute_Points.json" with { type: "json" };

export const points = fixture.points.map((point) => ({
  ...point,
  key: point.id.slice(5),
}));
export const catalog = new Map(points.map((point) => [point.key, point]));
export const halls = ["H01", "H02"];
export const pumps = ["P01", "P02", "P03"];
export const racks = Array.from(
  { length: 8 },
  (_, index) => "R0" + (index + 1),
);
export const nominal = 1680 / (4.18 * 6);
export const scenarios = [
  "Steady operation",
  "Pump failover",
  "Standby fails to prove",
  "Maintenance exclusion",
  "Branch restriction",
  "CDU valve mismatch",
  "Hot weather",
  "Fan restriction",
  "Utility A loss",
  "Rack leak",
  "CDU communication loss",
  "Frozen inlet",
  "Meter reset",
  "Output A loss",
];
export type Value = string | number | boolean;
export type Quality = "Good" | "Uncertain" | "Stale" | "Bad";
export interface Sample {
  value: Value;
  time: number;
  sourceTime: number;
  receipt: number;
  source: string;
  quality: Quality;
  sequence: number;
}
interface EventRecord extends Sample {
  key: string;
  previous: Value;
  incident: string;
}
interface Alarm {
  label: string;
  key: string;
  priority: number;
  note: string;
  start: number;
  end?: number;
  ack?: number;
}
const initial: Record<string, Value> = Object.fromEntries(
  points.map((p) => [p.key, p.initial]),
);
const clamp = (value: number, max = 1) => Math.min(max, Math.max(0, value));
const tripTime = fixture.script.find(
  (step) => step.event === "P01_TRIP",
)!.second;
const clearTime = fixture.script.find(
  (step) => step.event === "CLEAR_SIMULATED_TRIP",
)!.second;

export class Plant {
  scenario: number;
  run: string;
  time = 0;
  sequence = 0;
  values = { ...initial };
  samples: Record<string, Sample> = {};
  history: Record<string, Sample[]> = {};
  events: EventRecord[] = [];
  alarms: Alarm[] = [];
  private timers = new Map<string, number>();
  private requests = new Map<string, number>();
  private excludedUntil = new Map<string, number>();
  private energy: {
    it: number;
    facility: number;
    water: number;
    valid: boolean;
  }[] = [];
  unmetHeat = 0;
  unmetPower = 0;
  dropped = 0;
  first?: EventRecord;
  constructor(scenario = 0, run = crypto.randomUUID() as string) {
    this.scenario = scenario;
    this.run = run;
    this.record();
  }
  number(key: string) {
    return Number(this.values[key]);
  }
  private put(prefix: string, fields: Record<string, Value>) {
    for (const [field, value] of Object.entries(fields)) {
      const key = prefix + "." + field;
      if (!catalog.has(key)) throw Error("Unmapped point " + key);
      this.values[key] = value;
    }
  }
  private lag(key: string, target: number, seconds = 8) {
    return this.number(key) + (target - this.number(key)) / seconds;
  }
  private event(
    key: string,
    previous: Value,
    value: Value,
    quality: Quality = "Good",
  ) {
    const source = catalog.get(key)?.source ?? "alarm";
    const item = {
      key,
      previous,
      value,
      source,
      quality,
      time: this.time,
      sourceTime: this.time,
      receipt: this.time + 0.02,
      sequence: ++this.sequence,
      incident: this.run,
    };
    this.first ??= item;
    this.events.push(item);
    if (this.events.length > 5000) {
      this.events.shift();
      this.dropped++;
    }
  }
  acknowledge(alarm: Alarm, role: string) {
    if (
      role !== "Operator" ||
      alarm.ack !== undefined ||
      !this.alarms.includes(alarm)
    )
      return;
    alarm.ack = this.time;
    this.event(alarm.label, "Unacknowledged", "Acknowledged");
    this.counts();
    this.sample("Site.UnackedAlarms", "Good", false);
  }
  private counts() {
    this.put("Site", {
      ActiveAlarms: this.alarms.filter((a) => a.end === undefined).length,
      UnackedAlarms: this.alarms.filter((a) => a.ack === undefined).length,
    });
  }
  private rule(
    key: string,
    label: string,
    priority: number,
    note: string,
    on: boolean,
    off = !on,
    delay = 0,
    hold = 0,
  ) {
    const active = this.alarms.find(
      (a) => a.label === label && a.end === undefined,
    );
    if (this.quality(key) !== "Good" || !(active ? off : on)) {
      this.timers.delete(label);
      return;
    }
    const start = this.timers.get(label) ?? this.time;
    this.timers.set(label, start);
    if (this.time - start < (active ? hold : delay)) return;
    this.timers.delete(label);
    if (active) active.end = this.time;
    else this.alarms.unshift({ key, label, priority, note, start: this.time });
    this.event(
      label,
      active ? "Active" : "Normal",
      active ? "Returned" : "Active",
    );
  }
  private hydraulics() {
    const now = this.time,
      v = this.values;
    const fault =
      now >= tripTime && now < clearTime && [1, 2, 3].includes(this.scenario);
    const maintenance = this.scenario === 3 && now >= 4;
    let eligible = 0,
      flow = 0,
      power = 0;
    for (const name of pumps) {
      const key = "FWS." + name;
      const trip = name === "P01" && fault;
      const blocked = name === "P03" && maintenance;
      if (trip) this.excludedUntil.set(name, now + 6);
      if (trip || blocked) this.requests.delete(name);
      else if (now === 1 && name !== "P03") this.requests.set(name, -3);
      else if (
        name === "P03" &&
        fault &&
        now - tripTime >= 2 &&
        !this.requests.has(name)
      )
        this.requests.set(name, now);
      const since = this.requests.get(name);
      const elapsed = since === undefined ? -1 : now - since;
      const proof = elapsed >= 3 && !(this.scenario === 2 && name === "P03");
      const failed = elapsed >= 6 && !proof;
      const available =
        !blocked && !failed && now >= (this.excludedUntil.get(name) ?? 0);
      if (available) eligible++;
      const fraction = proof
        ? clamp(this.number(key + ".Speed") / 84 + 0.1)
        : 0;
      const branch = Math.min(40, (nominal / 2) * fraction);
      flow += branch;
      power += 15 * fraction ** 3;
      this.put(key, {
        Trip: trip,
        Maintenance: blocked,
        Available: available,
        RunRequest: since !== undefined,
        RunProof: proof,
        Speed: 84 * fraction,
        Flow: branch,
        Power: 15 * fraction ** 3,
        RunHours: this.number(key + ".RunHours") + (proof ? 1 / 3600 : 0),
        Role: !available
          ? "EXCLUDED"
          : since === undefined
            ? "STANDBY"
            : name === "P02"
              ? "LAG"
              : "LEAD",
      });
    }
    this.put("FWS", { Flow: flow, DeltaP: 135 * (flow / nominal) ** 2 });
    v["Site.PumpReserve"] =
      eligible === 3 ? "N_PLUS_1" : eligible === 2 ? "NO_SPARE" : "DEFICIT";
    return power;
  }
  private electrical() {
    const disturbed = this.time >= 10 && this.time < 40;
    const battery = this.scenario === 8 && disturbed;
    const lost = this.scenario === 13 && disturbed;
    const demand = halls.flatMap((hall) =>
      racks.map((rack) => hall + "." + rack),
    );
    const total = demand.reduce(
      (sum, key) => sum + Number(initial[key + ".ItPower"]),
      0,
    );
    const a = lost ? 0 : Math.min(2000, total / 2);
    const b = Math.min(2000, total - a);
    this.unmetPower = total - a - b;
    for (const key of demand) {
      const share = Number(initial[key + ".ItPower"]) / total;
      this.put(key, {
        FeedA: a * share,
        FeedB: b * share,
        ItPower: (a + b) * share,
      });
    }
    for (const path of ["A", "B"]) {
      const output = path === "A" ? a : b,
        supported = battery && path === "A",
        off = lost && path === "A";
      const key = "Power." + path;
      this.put(key, {
        Utility: !supported,
        Source: supported ? "BATTERY" : "UTILITY",
        Bus: supported ? "DEENERGIZED" : "ENERGIZED",
        BusVoltage: supported ? 0 : 480,
        Frequency: supported ? 0 : 60,
        Breaker: supported ? "OPEN" : "CLOSED",
        UpsMode: off ? "OFFLINE" : supported ? "BATTERY" : "ONLINE",
        PathAvailable: !off,
        UpsOutput: output,
        UpsLoad: output / 20,
        PduOutput: output,
        Battery: clamp(
          this.number(key + ".Battery") + (supported ? -0.1 : 0.05),
          100,
        ),
      });
    }
    this.put("Site", {
      ItPower: a + b,
      LiquidLoad: (a + b) * 0.8,
      AirLoad: (a + b) * 0.2,
    });
  }
  private thermal(pumpPower: number) {
    const now = this.time;
    const active = (scenario: number) =>
      this.scenario === scenario && now >= 10;
    const weather = 15 + (active(6) ? clamp((now - 10) / 60) * 20 : 0);
    const airFraction = active(7) ? 0.45 : 1;
    const airPower = 20 * (1 + airFraction ** 3);
    const input =
      this.number("Site.ItPower") + pumpPower + 20 + 0.75 * airPower;
    const supply = this.number("FWS.Supply");
    const circulation = clamp(this.number("FWS.Flow") / nominal);
    const capacity = 2700 * clamp((supply - weather) / 5);
    const fan = clamp(0.7 + (weather - 15) * 0.06 + (supply - 20) * 0.2);
    const rejection = Math.min(
      (capacity * circulation * fan) / 0.7,
      capacity,
      Math.max(0, input + 300 * (supply - 20)),
    );
    const bulk = supply + (input - rejection) / 42000;
    this.unmetHeat = Math.max(0, input - rejection);
    this.put("Weather", { DryBulb: weather });
    this.put("FWS", {
      Supply: bulk,
      Return: bulk + input / (4.18 * Math.max(1, this.number("FWS.Flow"))),
      RejectedHeat: rejection,
      AvailableCapacity: capacity,
    });
    for (const bank of ["DC01", "DC02", "DC03"])
      this.put("FWS." + bank, {
        Heat: rejection / 3,
        Capacity: capacity / 3,
        AirIn: weather,
        WaterOut: bulk,
        FanSpeed: fan * 100,
        Power: 10 * (fan / 0.7) ** 3,
      });
    const cooling = pumpPower + 20 + airPower + 30 * (fan / 0.7) ** 3;
    const overhead =
      cooling +
      this.number("Meters.Other") +
      this.number("Meters.ElectricalLosses");
    const it = this.number("Site.ItPower"),
      facility = it + overhead;
    this.put("Meters", {
      Cooling: cooling,
      ItEnergy: this.number("Meters.ItEnergy") + it / 3600,
      FacilityEnergy:
        active(12) && now === 30
          ? 0
          : this.number("Meters.FacilityEnergy") + facility / 3600,
    });
    this.put("Site", {
      Overhead: overhead,
      FacilityPower: facility,
      PowerRatio: facility / it,
      CoolingMargin: capacity - input,
    });
    let hottest = -Infinity,
      worst = "";
    for (const hall of halls) {
      const load = racks.reduce(
        (sum, rack) => sum + this.number(hall + "." + rack + ".ItPower"),
        0,
      );
      const cdu = hall + ".CDU",
        air = hall + ".Air",
        delivery = hall === "H01" ? airFraction : 1;
      const stuck = active(5) && hall === "H01" && now < 35;
      const request = active(5) && hall === "H01" ? 78 : 55;
      const position = stuck ? 55 : request;
      const primary =
        (((load * 0.8) / (4.18 * 6)) * circulation * position) / request;
      const secondary = this.lag(
        cdu + ".TcsSupply",
        bulk + 6 + 8 * (1 - (circulation * position) / request),
      );
      const room = this.lag(
        air + ".Supply",
        bulk +
          3 +
          10 * (1 - delivery) +
          4 * (1 - circulation) +
          (active(11) ? 2 : 0),
      );
      this.put(air, {
        Supply: room,
        Return: room + (11 * (load / 800)) / delivery,
        AirFlow: 12.06 * delivery,
        AisleDeltaP: 9 * delivery ** 2,
        FilterDeltaP: 95 / delivery,
        FanSpeed: 68 * delivery,
        Power: 20 * delivery ** 3,
      });
      let peak = -Infinity,
        flow = 0,
        weighted = 0;
      for (const rack of racks) {
        const key = hall + "." + rack;
        const heat = this.number(key + ".ItPower") * 0.8;
        const branch =
          (80 / (4.18 * 8)) * (active(4) && key === "H02.R08" ? 0.5 : 1);
        const inlet =
          active(11) && key === "H01.R01"
            ? this.number(key + ".Inlet")
            : this.lag(
                key + ".Inlet",
                room + Number(initial[key + ".Inlet"]) - 23,
              );
        const outlet = this.lag(
          key + ".LiquidReturn",
          secondary + heat / (4.18 * branch),
        );
        this.put(key, {
          CoolantFlow: branch,
          LiquidSupply: secondary,
          LiquidReturn: outlet,
          Inlet: inlet,
          Outlet: this.number(air + ".Return"),
          Leak: active(9) && key === "H02.R04",
        });
        if (inlet > hottest) {
          hottest = inlet;
          worst = key;
        }
        peak = Math.max(peak, inlet);
        flow += branch;
        weighted += branch * outlet;
      }
      this.put(cdu, {
        FwsIn: bulk,
        FwsFlow: primary,
        FwsOut: bulk + (0.8 * load) / (4.18 * Math.max(1, primary)),
        ValveRequest: request,
        ValveFeedback: position,
        TcsSupply: secondary,
        TcsReturn: weighted / flow,
        TcsFlow: flow,
        TcsDeltaP: 100 * ((flow * 4.18 * 8) / 640) ** 2,
        Heat: 0.8 * load,
      });
      this.put(hall, {
        HottestInlet: peak,
        ItPower: load,
        LiquidLoad: load * 0.8,
        AirLoad: load * 0.2,
      });
    }
    this.put("Site", { HottestInlet: hottest, WorstRack: worst });
  }
  private quality(key: string): Quality {
    if (
      key === "H01.R01.Inlet" &&
      this.values["Comms.RACK.Status"] === "UNCERTAIN"
    )
      return "Uncertain";
    if (
      key === "Site.HottestInlet" ||
      key === "H01.HottestInlet" ||
      key === "Site.WorstRack"
    )
      return this.quality("H01.R01.Inlet");
    if (
      this.number("FWS.Flow") <= 0 &&
      (key === "FWS.Return" || key.endsWith(".FwsOut"))
    )
      return "Bad";
    if (catalog.get(key)?.source === "cdu") {
      const status = this.values["Comms.CDU.Status"];
      if (status === "BAD") return "Bad";
      if (status === "STALE") return "Stale";
    }
    return "Good";
  }
  private sample(key: string, quality: Quality, missing: boolean) {
    const point = catalog.get(key)!;
    const previous = this.samples[key];
    const sample: Sample = {
      time: this.time,
      quality,
      source: point.source,
      sequence: ++this.sequence,
      sourceTime: missing ? previous.sourceTime : this.time,
      receipt: missing ? previous.receipt : this.time + 0.02,
      value: missing ? previous.value : this.values[key],
    };
    this.samples[key] = sample;
    const history = (this.history[key] ??= []);
    const transition =
      previous && previous.value !== sample.value && point.history === "change";
    if (transition) this.event(key, previous.value, sample.value, quality);
    if (
      previous?.quality !== quality ||
      transition ||
      (point.history === "5s" && this.time % 5 === 0)
    )
      history.push(sample);
    while (history.length > 1 && history[1].time <= this.time - 1800)
      history.shift();
  }
  private record() {
    const loss = this.scenario === 10 && this.time >= 10 && this.time < 30;
    const age = loss ? this.time - 9 : 0;
    const status =
      age > 10 || (this.scenario === 10 && this.time === 30)
        ? "BAD"
        : age > 3
          ? "STALE"
          : "GOOD";
    this.put("Comms.CDU", {
      Status: status,
      Age: age,
      Reconnects: this.scenario === 10 && this.time >= 30 ? 1 : 0,
    });
    for (const hall of halls) this.put(hall, { Telemetry: status });
    const suspect =
      this.scenario === 11 &&
      this.time >= 20 &&
      this.number("H01.R02.Inlet") - this.number("H01.R01.Inlet") > 0.5;
    this.put("Comms.RACK", { Status: suspect ? "UNCERTAIN" : "GOOD" });
    let stale = 0;
    // A trip is observed before its effects on request, proof and reserve in the same scan.
    for (const name of pumps)
      this.sample("FWS." + name + ".Trip", "Good", false);
    for (const { key, source } of points) {
      if (/^FWS\.P0\d\.Trip$/.test(key) || key.startsWith("Site.")) continue;
      const quality = this.quality(key);
      if (quality === "Bad" || quality === "Stale") stale++;
      this.sample(key, quality, source === "cdu" && loss);
    }
    this.put("Site", { StalePoints: stale });
    const v = this.values;
    for (const pump of pumps) {
      const key = "FWS." + pump;
      this.rule(
        key + ".Trip",
        pump + " trip",
        2,
        "Compare request and run proof",
        !!v[key + ".Trip"],
      );
      const waiting = !!v[key + ".RunRequest"] && !v[key + ".RunProof"];
      this.rule(
        key + ".RunProof",
        pump + " start failed",
        2,
        "Check proof and availability",
        waiting,
        !waiting,
        6,
      );
    }
    this.rule(
      "Site.PumpReserve",
      "Reserve lost",
      2,
      "Check exclusions and trips",
      v["Site.PumpReserve"] !== "N_PLUS_1",
    );
    const ratio = this.number("FWS.Flow") / nominal;
    this.rule(
      "FWS.Flow",
      "Header flow deficit",
      1,
      "Compare header pressure with demand",
      ratio < 0.75,
      ratio > 0.9,
      10,
      5,
    );
    for (const hall of halls) {
      const key = hall + ".CDU";
      const difference = Math.abs(
        this.number(key + ".ValveRequest") -
          this.number(key + ".ValveFeedback"),
      );
      this.rule(
        key + ".ValveFeedback",
        hall + " valve mismatch",
        2,
        "Compare requested and measured travel",
        difference > 15,
        difference < 5,
        10,
        5,
      );
      for (const rack of racks) {
        const asset = hall + "." + rack;
        const inlet = this.number(asset + ".Inlet");
        this.rule(
          asset + ".Inlet",
          asset + " high inlet",
          2,
          "Compare adjacent inlets and fan delivery",
          inlet > 29,
          inlet < 27,
          30,
          30,
        );
        this.rule(
          asset + ".Leak",
          asset + " leak indication",
          1,
          "Review the rack leak input",
          !!v[asset + ".Leak"],
        );
      }
    }
    this.rule(
      "Comms.CDU.Status",
      "CDU telemetry interrupted",
      2,
      "Compare source age with the BMS heartbeat",
      status !== "GOOD",
    );
    this.rule(
      "Comms.RACK.Status",
      "H01.R01 suspect inlet",
      3,
      "Compare R02 with R01 and the fresh heartbeat",
      suspect,
    );
    this.rule(
      "Power.A.Utility",
      "Utility A interrupted",
      2,
      "Compare UPS output and battery",
      !v["Power.A.Utility"],
    );
    this.rule(
      "Power.A.PathAvailable",
      "Output A lost",
      2,
      "Compare B loading to rating",
      !v["Power.A.PathAvailable"],
    );
    this.rule(
      "Weather.DryBulb",
      "Dry cooling target infeasible",
      3,
      "Compare outdoor temperature and approach",
      this.number("Weather.DryBulb") + 5 > 20,
    );
    this.rule(
      "H02.R08.CoolantFlow",
      "H02.R08 restricted",
      2,
      "Compare branch temperature rise",
      this.number("H02.R08.CoolantFlow") < 1.5,
    );
    this.rule(
      "H01.Air.AisleDeltaP",
      "H01 low aisle pressure",
      2,
      "Compare filter pressure and delivery",
      this.number("H01.Air.AisleDeltaP") < 5,
    );
    this.counts();
    for (const { key } of points)
      if (key.startsWith("Site.")) this.sample(key, this.quality(key), false);
    const it = this.number("Meters.ItEnergy"),
      facility = this.number("Meters.FacilityEnergy"),
      water = this.number("Meters.WaterUsed");
    const last = this.energy.at(-1);
    if (last && facility < last.facility)
      this.event("Meters.FacilityEnergy", last.facility, facility);
    this.energy.push({ it, facility, water, valid: !stale && !suspect });
    if (this.energy.length > 1801) this.energy.shift();
  }
  interval(seconds: number, offset = 0) {
    const end = this.energy.length - 1 - offset;
    const first = this.energy[end - seconds],
      last = this.energy[end];
    if (!first || !last) return { reason: "Insufficient history" };
    for (let index = end - seconds; index <= end; index++) {
      const sample = this.energy[index],
        prior = this.energy[index - 1];
      if (!sample.valid) return { reason: "Incomplete quality" };
      if (
        index > end - seconds &&
        (sample.it < prior.it ||
          sample.facility < prior.facility ||
          sample.water < prior.water)
      )
        return { reason: "Meter reset" };
    }
    const it = last.it - first.it,
      facility = last.facility - first.facility;
    if (it <= 0) return { reason: "No IT energy" };
    return {
      it,
      facility,
      pue: facility / it,
      wue: (last.water - first.water) / it,
    };
  }
  advance(seconds = 1) {
    for (let step = 0; step < seconds; step++) {
      this.time++;
      this.electrical();
      this.thermal(this.hydraulics());
      this.record();
    }
  }
}
