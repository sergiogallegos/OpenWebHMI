/** Run with Node 24 in the checkout. Both EtherNet/IP sources replay one browser-model cycle. */
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import {
  Plant,
  points,
  halls,
  racks,
  pumps,
  type Value,
} from "../../../apps/runtime-web/src/mesa/model.ts";

const root = import.meta.dirname;
const put = (name: string, text: string) =>
  writeFileSync(join(root, name), text + "\n");
const status = ["GOOD", "UNCERTAIN", "STALE", "BAD"];
const domains: Record<string, string[]> = {
  Status: status,
  Telemetry: status,
  Mode: ["AUTO"],
  Role: ["LEAD", "LAG", "STANDBY", "EXCLUDED"],
  WorstRack: halls.flatMap((hall) => racks.map((rack) => hall + "." + rack)),
  PumpReserve: ["N_PLUS_1", "NO_SPARE", "DEFICIT"],
  Source: ["UTILITY", "BATTERY"],
  Bus: ["ENERGIZED", "DEENERGIZED"],
  Breaker: ["CLOSED", "OPEN"],
  Generator: ["READY"],
  UpsMode: ["ONLINE", "BATTERY", "OFFLINE"],
};
type Point = (typeof points)[number];
const address = (point: Point) => point.id.replaceAll(".", "_");
const binding = (point: Point) => "mesa/" + address(point);
const type = (point: Point) =>
  point.kind === "bool"
    ? "BOOL"
    : point.kind === "enum" || point.unit === "count"
      ? "DINT"
      : "REAL";
function encode(point: Point, value: Value) {
  if (point.kind === "enum") {
    const index = domains[point.key.split(".").at(-1)!]?.indexOf(String(value));
    if (index === undefined || index < 0)
      throw Error("Unknown enum " + point.id);
    return index;
  }
  if (
    point.kind === "bool"
      ? typeof value !== "boolean"
      : !Number.isFinite(value) ||
        (point.unit === "count" &&
          (!Number.isInteger(value) || Number(value) < 0))
  )
    throw Error("Invalid value " + point.id);
  return value;
}
const metadata = points.map(({ initial, key, ...fields }) => fields);
if (
  points.length !== 353 ||
  new Set(points.map(address)).size !== 353 ||
  createHash("sha256").update(JSON.stringify(metadata)).digest("hex") !==
    "9e3efe487b55a3861d52e074e75366d76dd5b0cb2d2ffbf7987f3bf20f5a2dc1"
)
  throw Error(
    "Unexpected MC01 IDs, units, kinds, sources or scan policies. Review contract before changing the metadata digest.",
  );
for (const point of points) encode(point, point.initial);
const plant = new Plant(1);
const frames = Array.from({ length: 60 }, (_, second) => {
  if (second) plant.advance();
  return points.map((point) => encode(point, plant.samples[point.key].value));
});
const screen = (key: string) =>
  key.startsWith("H0") ? key.slice(0, 3) : key.split(".")[0];
const groups = [...new Set(points.map((point) => screen(point.key)))];
put(
  "points.csv",
  [
    "id,binding,address,source,kind,wire,unit,scan_ms,quality,history,screen,access",
    ...points.map((p) =>
      [
        p.id,
        binding(p),
        address(p),
        p.source,
        p.kind,
        type(p),
        p.unit,
        p.period_ms,
        "gateway",
        p.history,
        screen(p.key),
        p.access,
      ].join(","),
    ),
  ].join("\n"),
);
put(
  "Sim.toml",
  points
    .map(
      (p, index) =>
        '[[tag]]\nname = "' +
        address(p) +
        '"\ntype = "' +
        type(p) +
        '"\nbehavior = { kind = "trace", values = ' +
        JSON.stringify(frames.map((row) => row[index])) +
        " }",
    )
    .join("\n"),
);
put(
  "project.toml",
  [
    'schema_version = 1\nname = "mesa-compute"\n\n[[drivers]]\nid = "mesa"\ntype = "rockwell"\n[drivers.config]\nhost = "127.0.0.1"\nslot = 0\npoll_rate_ms = 1000\nmax_operations_per_packet = 4',
    ...points.map(
      (p) =>
        '[[tags]]\npath = "' +
        binding(p) +
        '"\ndriver = "mesa"\naddress = "' +
        address(p) +
        '"\n[tags.history]\nrate_ms = ' +
        (p.history === "5s" ? 5000 : 0),
    ),
  ].join("\n\n"),
);

const pathFor = (key: string) => {
  const point = points.find((p) => p.key === key);
  if (!point) throw Error("Missing " + key);
  return binding(point);
};
const alarms = pumps.map((pump) => ({
  id: "trip-" + pump,
  label: pump + " trip",
  priority: 2,
  tag_path: pathFor("FWS." + pump + ".Trip"),
  condition: { kind: "digital", active_when: true },
  message: "SIMULATION • MC01 · " + pump + " trip",
  enabled: true,
  require_ack: false,
}));
mkdirSync(join(root, "alarms"), { recursive: true });
put("alarms/alarms.json", JSON.stringify(alarms, null, 2));
let serial = 0;
const references = new Set<string>();
function node(
  kind: string,
  props: object,
  children: object[] = [],
  point?: Point,
) {
  if (point) references.add(binding(point));
  return {
    id: "mc" + ++serial,
    kind,
    props,
    bindings: point
      ? [{ prop: "value", source: { kind: "tag", path: binding(point) } }]
      : [],
    children,
  };
}
const column = (children: object[]) =>
  node("Container", { direction: "column", gap: 8, padding: 8 }, children);
const label = (text: string) => node("Label", { text });
function cards(list: Point[]) {
  const rows = [];
  for (let index = 0; index < list.length; index += 3)
    rows.push(
      node(
        "Container",
        { direction: "row", gap: 8, padding: 0 },
        list
          .slice(index, index + 3)
          .map((p) =>
            p.kind === "float64"
              ? node(
                  "KpiCard",
                  {
                    label: p.key,
                    unit: p.unit,
                    decimals: p.unit === "count" ? 0 : 2,
                  },
                  [],
                  p,
                )
              : column([
                  label(p.key),
                  node(
                    "ValueDisplay",
                    { format: "auto", unit: "", decimals: 0 },
                    [],
                    p,
                  ),
                ]),
          ),
      ),
    );
  return rows;
}
const pages = groups.map((group) =>
  column(cards(points.filter((point) => screen(point.key) === group))),
);
const pens = ["FWS.Flow", "FWS.DeltaP"].map(pathFor);
pages.push(
  column([
    node("AlarmTable", {
      projectId: "mesa-compute",
      title: "Gateway pump trips",
      stateFilter: "all",
    }),
    node("Trend", {
      tagPaths: pens,
      windowSeconds: 600,
      maxPoints: 600,
      showLegend: true,
    }),
  ]),
);
const tabs = [...groups, "Events"].map((name) => ({ id: name, label: name }));
const featured = [
  "Site.ItPower",
  "FWS.Flow",
  "FWS.DeltaP",
  "FWS.P01.Trip",
  "FWS.P03.RunRequest",
  "FWS.P03.RunProof",
];
const view = {
  schema_version: 1,
  id: "overview",
  title: "Mesa Compute",
  root: column([
    label("SIMULATION • MC01   /   Mesa Compute   /   Read-only EtherNet/IP"),
    ...cards(points.filter((point) => featured.includes(point.key))),
    label(
      "Pump reserve codes   0 = one spare   ·   1 = no spare   ·   2 = deficit",
    ),
    node("Tabs", { tabs, activeTab: "Site", tabPosition: "top" }, pages),
  ]),
};
mkdirSync(join(root, "views"), { recursive: true });
put("views/overview.json", JSON.stringify(view, null, 2));
const orphan = points.filter((p) => !references.has(binding(p)));
if (orphan.length) throw Error("Unbound points " + orphan.map((p) => p.id));
put(
  "bindings.json",
  JSON.stringify(
    {
      mapped: references.size,
      orphan,
      enumCodesFromZero: domains,
      nativeHistory:
        "rate gate on received updates. Browser discrete history is change-only.",
      cycleSeconds: frames.length,
    },
    null,
    2,
  ),
);

// Reuse only the local CPU envelope. No North Loop tags, routines or network addresses.
const envelope = readFileSync(
  join(root, "../cooling-plant/NorthLoop.L5X"),
  "utf8",
)
  .replaceAll("\r", "")
  .replaceAll("NorthLoop_UA", "MesaCompute")
  .replace(/ DataExchangeId="[^"]+"/, "");
const tags = points.map(
  (p) =>
    '<Tag Name="' +
    address(p) +
    '" TagType="Base" DataType="' +
    type(p) +
    '" Constant="false" ExternalAccess="Read Only" OpcUaAccess="None"/>',
);
const code = [
  "// MC01 synthetic S01 trace. One scan per second.",
  "IF S:FS OR (SimSecond >= 59) THEN",
  "SimSecond := 0;",
  "ELSE",
  "SimSecond := SimSecond + 1;",
  "END_IF;",
  "CASE SimSecond OF",
];
for (const [second, row] of frames.entries()) {
  code.push(second + ":");
  for (const [index, value] of row.entries()) {
    if (second && value === frames[second - 1][index]) continue;
    const literal =
      type(points[index]) === "REAL"
        ? Number(value).toFixed(6)
        : String(Number(value));
    code.push(address(points[index]) + " := " + literal + ";");
  }
}
code.push("END_CASE;");
put(
  "MesaCompute.L5X",
  envelope.slice(0, envelope.indexOf("<Tags>")) +
    "<Tags>\n" +
    tags.join("\n") +
    '\n<Tag Name="SimSecond" TagType="Base" DataType="DINT" Constant="false" ExternalAccess="None" OpcUaAccess="None"/>\n</Tags>\n' +
    '<Programs><Program Name="Replay" MainRoutineName="Incident" Disabled="false"><Tags/><Routines><Routine Name="Incident" Type="ST"><STContent>\n' +
    code
      .map(
        (line, index) =>
          '<Line Number="' + index + '"><![CDATA[' + line + "]]></Line>",
      )
      .join("\n") +
    "\n" +
    envelope
      .slice(envelope.indexOf("</STContent>"))
      .replace('Rate="100"', 'Rate="1000"')
      .replace('Name="Cooling"', 'Name="Replay"')
      .trimEnd(),
);
