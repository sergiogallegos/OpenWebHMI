import {
  Line,
  points,
  tags,
  path,
  decode,
} from "../../../apps/runtime-web/src/arroyo/model.ts";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const save = (name: string, value: string) =>
  writeFileSync(join(import.meta.dirname, name), value + "\n");
const signature = createHash("sha256")
  .update(JSON.stringify(points.map(({ initial, ...rest }) => rest)))
  .digest("hex");
if (
  signature !==
    "84a794f701ed353cd0b631c3ab98e87b1cb22e94b6b07f319a6864ff11d4c5be" ||
  new Set(tags.map((p) => p.symbol!.toUpperCase())).size !== 153 ||
  new Set(points.map((p) => p.id)).size !== 182
)
  throw Error("Review changed mapping, source, units or symbols");
for (const point of tags) {
  const value = point.initial;
  if (
    !point.symbol ||
    !/^K6_[A-Za-z0-9_]{1,37}$/.test(point.symbol) ||
    (point.datatype === "BOOL"
      ? typeof value !== "boolean"
      : !Number.isFinite(value)) ||
    (point.datatype === "DINT" && !Number.isInteger(value)) ||
    String(decode(point.id, value)).startsWith("Unknown")
  )
    throw Error("Invalid tag " + point.id);
}
const line = new Line(1);
const frames = Array.from({ length: 121 }, (_, t) => {
  if (t) line.advance();
  return line.values;
});
save(
  "project.toml",
  [
    'schema_version = 1\nname = "arroyo-link"\n\n[[drivers]]\nid = "arroyo"\ntype = "rockwell"\n[drivers.config]\nhost = "127.0.0.1"\nslot = 0\npoll_rate_ms = 1000\nmax_operations_per_packet = 4',
    ...tags.map(
      (p) =>
        '[[tags]]\npath = "' +
        path(p.symbol!) +
        '"\ndriver = "arroyo"\naddress = "' +
        p.symbol +
        '"\n[tags.history]\nrate_ms = ' +
        (p.history === "change" ? 0 : 1000),
    ),
  ].join("\n\n"),
);
save(
  "Sim.toml",
  tags
    .map(
      (p) =>
        '[[tag]]\nname = "' +
        p.symbol +
        '"\ntype = "' +
        p.datatype +
        '"\nbehavior = { kind = "trace", values = ' +
        JSON.stringify(frames.map((row) => row[p.id])) +
        " }",
    )
    .join("\n"),
);
save(
  "points.csv",
  [
    "id,asset,symbol,binding,source,type,units,enum,period_ms,access,history,view",
    ...points.map((p) =>
      [
        p.id,
        p.id.split(".").slice(0, -1).join("."),
        p.symbol,
        p.symbol ? path(p.symbol) : "",
        p.source,
        p.datatype,
        p.unit,
        /Code$|Confidence$|Phase$/.test(p.id) ? p.id.split(".").at(-1) : "",
        p.poll_ms ?? 1000,
        p.access,
        p.history,
        p.view,
      ].join(","),
    ),
  ].join("\n"),
);
save(
  "declarations.csv",
  [
    "symbol,type,external_access",
    ...tags.map((p) => [p.symbol, p.datatype, "Read Only"].join(",")),
  ].join("\n"),
);
const code = [
  "// TRAINING • SYNTHETIC DATA · offline ST draft for a one-second memory-only task.",
  "// Declare ReplaySecond as private DINT. All K6 tags are controller scope with Read Only external access.",
  "IF S:FS OR ReplaySecond >= 120 THEN ReplaySecond := 0; ELSE ReplaySecond := ReplaySecond + 1; END_IF;",
  "CASE ReplaySecond OF",
];
for (const [second, row] of frames.entries()) {
  code.push(second + ":");
  for (const p of tags) {
    if (second && row[p.id] === frames[second - 1][p.id]) continue;
    const value = Number(row[p.id]);
    code.push(
      p.symbol +
        " := " +
        (p.datatype === "REAL" ? value.toFixed(6) : String(value)) +
        ";",
    );
  }
}
code.push("END_CASE;");
save("ArroyoReplay.st", code.join("\n"));

// Share the single-CPU, output-disabled replay task. Neither the Mesa symbols nor its logic is inherited.
const envelope = readFileSync(
  join(import.meta.dirname, "../mesa-compute/MesaCompute.L5X"),
  "utf8",
)
  .replaceAll("\r", "")
  .replaceAll("MesaCompute", "ArroyoLink");
const declarations = tags.map(
  (point) =>
    '<Tag Name="' +
    point.symbol +
    '" TagType="Base" DataType="' +
    point.datatype +
    '" Constant="false" ExternalAccess="Read Only" OpcUaAccess="None"/>',
);
declarations.push(
  '<Tag Name="ReplaySecond" TagType="Base" DataType="DINT" Constant="false" ExternalAccess="None" OpcUaAccess="None"/>',
);
const body = code.map(
  (line, index) =>
    '<Line Number="' + index + '"><![CDATA[' + line + "]]></Line>",
);
save(
  "ArroyoLink.L5X",
  envelope
    .replace(
      /<Tags>[\s\S]*?<\/Tags>/,
      "<Tags>\n" + declarations.join("\n") + "\n</Tags>",
    )
    .replace(
      /<STContent>[\s\S]*?<\/STContent>/,
      "<STContent>\n" + body.join("\n") + "\n</STContent>",
    )
    .trimEnd(),
);
let serial = 0;
const bound = new Set<string>();
function node(
  kind: string,
  props: object,
  children: object[] = [],
  binding?: string,
) {
  return {
    id: "panel" + ++serial,
    kind,
    props,
    bindings: binding
      ? [{ prop: "value", source: { kind: "tag", path: binding } }]
      : [],
    children,
  };
}
const column = (children: object[]) =>
  node("Container", { direction: "column", gap: 8, padding: 4 }, children);
const label = (text: string) => node("Label", { text });
const pages: Record<string, string[]> = {
  Overview: [
    "ORG.Flow",
    "BST.Flow",
    "RCV.Flow",
    "ORG.Meter.Total",
    "RCV.Meter.Total",
    "Transfer.BatchId",
  ],
  Profile: [
    "ORG.OutletPressure",
    "SEG01.MidPressure",
    "BST.InletPressure",
    "BST.OutletPressure",
    "SEG02.MidPressure",
    "RCV.InletPressure",
  ],
  Origin: ["ORG."],
  Booster: ["BST."],
  Receipt: ["RCV."],
  Inventory: ["ORG.TK", "RCV.TK"],
  Batch: ["Transfer."],
  Balance: ["ORG.Meter.", "RCV.Meter.", "SEG01.", "SEG02."],
  Alarms: ["RCV.Meter.Valid", "ORG.Meter.Valid", "RCV.TK01.LevelValid"],
  Trends: ["ORG.Flow", "RCV.Meter.Rate", "SEG02.Inventory"],
  Diagnostics: ["ORG.Sequence", "BST.Sequence", "RCV.Sequence"],
  Shift: ["Transfer.BatchId", "Transfer.Phase", "Transfer.InletTotal"],
};
const tabs = Object.keys(pages).map((name) => ({ id: name, label: name }));
const contents = Object.entries(pages).map(([name, keys]) => {
  const cards = tags
    .filter((p) => keys.some((key) => p.id.startsWith(key)))
    .map((p) => {
      bound.add(p.id);
      const binding = path(p.symbol!);
      return p.datatype === "BOOL"
        ? column([
            label(p.id),
            node("ValueDisplay", { format: "auto", unit: "" }, [], binding),
          ])
        : node(
            "KpiCard",
            {
              label: p.id,
              unit: p.unit,
              decimals: p.datatype === "REAL" ? 2 : 0,
            },
            [],
            binding,
          );
    });
  const rows = [
    label(
      "TRAINING • SYNTHETIC DATA   /   " + name + "   /   Instrument readings",
    ),
  ];
  if (name === "Trends")
    rows.push(
      node("Trend", {
        tagPaths: keys.map((key) =>
          path(tags.find((p) => p.id === key)!.symbol!),
        ),
        windowSeconds: 120,
        maxPoints: 180,
        showLegend: true,
      }),
    );
  if (name === "Alarms")
    rows.push(
      node("AlarmTable", {
        projectId: "arroyo-link",
        title: "Native meter validity",
        stateFilter: "all",
      }),
    );
  for (let index = 0; index < cards.length; index += 3)
    rows.push(
      node(
        "Container",
        { direction: "row", gap: 8, padding: 4 },
        cards.slice(index, index + 3),
      ),
    );
  return { ...column(rows), id: name };
});
const orphan = tags.filter((p) => !bound.has(p.id));
if (orphan.length) throw Error(JSON.stringify(orphan));
mkdirSync(join(import.meta.dirname, "views"), { recursive: true });
mkdirSync(join(import.meta.dirname, "alarms"), { recursive: true });
save(
  "views/overview.json",
  JSON.stringify(
    {
      schema_version: 1,
      id: "overview",
      title: "Arroyo Link",
      root: node(
        "Tabs",
        { tabs, activeTab: "Overview", tabPosition: "left" },
        contents,
      ),
    },
    null,
    2,
  ),
);
save(
  "bindings.json",
  JSON.stringify(
    {
      mapped: bound.size,
      orphan,
      local: points.filter((p) => !p.symbol).map((p) => p.id),
      pages,
    },
    null,
    2,
  ),
);
save(
  "alarms/alarms.json",
  JSON.stringify(
    tags
      .filter((p) => p.id.endsWith("Meter.Valid"))
      .map((p) => ({
        id: p.source + "-invalid",
        tag_path: path(p.symbol!),
        condition: { kind: "digital", active_when: false },
        label: p.source + " meter invalid",
        priority: 2,
        enabled: true,
        require_ack: false,
        message: "Training meter invalid",
      })),
    null,
    2,
  ),
);
