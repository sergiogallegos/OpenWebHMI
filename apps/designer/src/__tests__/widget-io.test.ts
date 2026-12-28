import sample from "../../../../examples/projects/automated-cell-1/machine.owhmi-widget?raw";
import machine from "../../../../examples/projects/automated-cell-1/views/machine.json";
import { describe, expect, it } from "vitest";
import type { ComponentNode } from "@openwebhmi/protocol";
import { exportWidgetJson, importWidget } from "../modules/widget-io";

describe("widget-io", () => {
  it("pins nested pressure badges and rejects altered versions or unrecognized props", () => {
    const widget: ComponentNode = {
      id: "page", kind: "Container", bindings: [], props: {},
      children: [{
        id: "line", kind: "PressureBadge", children: [],
        props: { packageVersion: "1.0.0", label: "Header" },
        bindings: [{ prop: "value", source: { kind: "tag", path: "header/pressure" } }],
      }],
    };
    const text = exportWidgetJson(widget);
    const file = JSON.parse(text);
    expect(file.extensions.PressureBadge.version).toBe("1.0.0");
    const imported = importWidget(text, { tagPaths: ["header/pressure"] });
    expect(imported.widget.children[0].bindings).toEqual(widget.children[0].bindings);
    expect(() => importWidget(JSON.stringify({ ...file, extensions: {} }))).toThrow("PressureBadge");
    const malformed = JSON.parse(text);
    malformed.children[0].bindings[0].source = {};
    expect(() => importWidget(JSON.stringify(malformed))).toThrow("PressureBadge");
    malformed.children[0].bindings[0].source = { kind: "tag", path: 42 };
    expect(() => importWidget(JSON.stringify(malformed))).toThrow("PressureBadge");
    file.children[0].props.script = "unexpected";
    expect(() => importWidget(JSON.stringify(file))).toThrow("PressureBadge");
  });
  it("round-trips a complex widget without changing props", () => {
    const widget = sampleWidget();
    const json = exportWidgetJson(widget, {
      now: () => 1_779_711_200_000,
      openwebhmiVersion: "test",
    });

    const result = importWidget(json, {
      tagPaths: ["rockwell/Foo"],
      idFactory: (kind) => `${kind}-imported`,
    });

    expect(result.warnings).toEqual([]);
    expect(result.widget.kind).toBe("Trend");
    expect(result.widget.props).toEqual(widget.props);
    expect(result.widget.bindings).toEqual(widget.bindings);
  });

  it("warns for missing binding paths but still imports", () => {
    const result = importWidget(exportWidgetJson(sampleWidget()), {
      tagPaths: [],
      idFactory: (kind) => kind,
    });

    expect(result.widget.kind).toBe("Trend");
    expect(result.warnings).toEqual([
      "Binding path `rockwell/Foo` was not found in this project's tag namespace.",
    ]);
  });

  it("rejects unknown widget types", () => {
    const json = JSON.stringify({
      schema_version: 1,
      widget_type: "NonExistent",
      props: {},
      bindings: [],
      children: [],
      exported_at: 0,
      openwebhmi_version: "test",
    });

    expect(() => importWidget(json)).toThrow("Unknown widget type `NonExistent`");
  });

  it("rejects unsupported schema versions", () => {
    const value = JSON.parse(exportWidgetJson(sampleWidget()));
    value.schema_version = 999;

    expect(() => importWidget(JSON.stringify(value))).toThrow(
      "Unsupported widget export schema_version 999",
    );
  });

  it("pins the representative export format", () => {
    expect(
      exportWidgetJson(sampleWidget(), {
        now: () => 1_779_711_200_000,
        openwebhmiVersion: "test",
      }),
    ).toMatchInlineSnapshot(`
      "{
        "schema_version": 1,
        "widget_type": "Trend",
        "props": {
          "title": "Line pressure",
          "pens": [
            {
              "label": "Pressure",
              "tagPath": "rockwell/Foo",
              "color": "#2563eb"
            }
          ],
          "windowMinutes": 15,
          "showLegend": true,
          "thresholds": {
            "high": 90,
            "low": 10
          }
        },
        "bindings": [
          {
            "prop": "value",
            "source": {
              "kind": "tag",
              "path": "rockwell/Foo"
            }
          }
        ],
        "children": [],
        "exported_at": 1779711200000,
        "openwebhmi_version": "test"
      }
      "
    `);
  });
});

function sampleWidget(): ComponentNode {
  return {
    id: "trend-1",
    kind: "Trend",
    props: {
      title: "Line pressure",
      pens: [{ label: "Pressure", tagPath: "rockwell/Foo", color: "#2563eb" }],
      windowMinutes: 15,
      showLegend: true,
      thresholds: { high: 90, low: 10 },
    },
    bindings: [{ prop: "value", source: { kind: "tag", path: "rockwell/Foo" } }],
    children: [],
  };
}

it("round trips the offline machine layout, commands and page bindings", () => {
  const root = machine.root as ComponentNode;
  const exported = exportWidgetJson(root, { now: () => 0 });
  expect(sample).toBe(exported);
  const { widget, warnings } = importWidget(sample, {
    tagPaths: [
      "singleAllowed",
      "singleComplete",
      "manual",
      "auto",
      "autoAllowed",
      "manualAllowed",
      "faultMessage",
      "part",
      "result",
      "infeed",
      "vision",
      "outfeedClear",
      "fault",
      "message",

      "state",
      "clock",
      "alarms",
      "operator",
      "startAllowed",
      "running",
      "stopAllowed",
      "stopped",
      "total",
      "passed",
      "records",
      "failed",
      "yield",
    ].map((name) => "cell/" + name),
  });
  expect(warnings).toEqual([]);
  expect(exportWidgetJson(widget, { now: () => 0 })).toBe(exported);
});

it("warns about missing I/O channels declared outside bindings", () => {
  expect(importWidget(sample, { tagPaths: ["cell/auto"] }).warnings.join(" ")).toContain("cell/fault`");
});
