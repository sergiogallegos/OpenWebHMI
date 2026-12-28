/* @vitest-environment jsdom */
import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { ComponentNode } from "@openwebhmi/protocol";
import { collectTagPaths, ViewRenderer } from "../ViewRenderer";
import type { BoundValue } from "../types";
import graphics from "../graphics.json";
import { components } from "../registry";
import { NumericInput } from "../components/NumericInput";
import { DEFAULT_THEME, themeProperties } from "@openwebhmi/protocol";
import { graphicsCatalog, projectPalettes } from "../catalog";
import { Button } from "../components/Button";

describe("trusted pressure badge", () => {
  const props = { packageVersion: "1.0.0", label: "Header pressure", value: 12 };
  const node: ComponentNode = {
    id: "header", kind: "PressureBadge", props, children: [],
    bindings: [{ prop: "value", source: { kind: "tag", path: "header/pressure" } }],
  };
  const view = { id: "pump", title: "Pump", schema_version: 1, root: node };
  const write = vi.fn();
  const badge = (root: ComponentNode, sample?: BoundValue) => (
    <ViewRenderer view={{ ...view, root }} projectId="demo"
      boundValues={{ "header/pressure": sample }} onWriteTag={write}
      onReadHistory={async () => []} onSubscribeAlarms={() => () => {}} />
  );

  it("uses a static example only while unbound and hides degraded samples", () => {
    const { container, rerender, unmount } = render(badge({ ...node, bindings: [] }));
    expect(container.textContent).toContain("12.0 kPa");
    expect(container.textContent).toContain("Static");
    expect(collectTagPaths(view)).toEqual(["header/pressure"]);
    rerender(badge(node));
    expect(container.textContent).toContain("— kPa");
    const sample: BoundValue = { value: { type: "real", value: 385.68 }, quality: "good", ts: 1 };
    rerender(badge(node, sample));
    expect(screen.getByRole("group", { name: props.label }).textContent).toContain("385.7 kPa");
    for (const quality of ["stale", "bad", "uncertain"] as const) {
      rerender(badge(node, { ...sample, quality }));
      expect(container.textContent).toContain("— kPa");
      expect(container.querySelector("[data-quality]")?.getAttribute("data-quality")).toBe(quality);
    }
    rerender(badge(node, { ...sample, value: { type: "string", value: "123" } }));
    expect(container.textContent).toContain("Unavailable");
    expect(write).not.toHaveBeenCalled();
    unmount();
  });

  it("rejects invalid pins, unknown props, child nodes and unsupported bindings", () => {
    const { container, rerender, unmount } = render(badge(node));
    const invalid: Partial<ComponentNode>[] = [
      { props: { label: "No version" } },
      { props: { ...props, packageVersion: "2.0.0" } },
      { props: { ...props, label: "x".repeat(49) } },
      { props: { ...props, label: " Header" } },
      { props: { ...props, label: "Header\npressure" } },
      { props: { ...props, html: "<script/>" } },
      { props: { ...props, value: "0" } },
      { children: [node] },
      { bindings: [...node.bindings, ...node.bindings] },
      { bindings: [{ prop: "value", source: { kind: "expression", code: "x" } }] },
    ];
    for (const override of invalid) {
      const root = { ...node, ...override };
      rerender(badge(root));
      expect(container.querySelector('[role="alert"]')?.textContent).toMatch(/PressureBadge (requires|has|accepts)/);
      expect(collectTagPaths({ ...view, root })).toEqual([]);
    }
    unmount();
  });

  it("does not collect tag subscriptions for a missing component or its children", () => {
    const root = { ...node, kind: "PressureBadgeLegacy", children: [node] };
    const { getByRole, unmount } = render(badge(root));
    expect(getByRole("alert").textContent).toContain("Install a compatible reviewed package");
    expect(collectTagPaths({ ...view, root })).toEqual([]);
    unmount();
  });
});

describe("theme variables", () => {
  it("uses the primary color CSS variable for Button", () => {
    document.documentElement.style.setProperty(
      "--primary-color",
      "rgb(255, 0, 0)",
    );

    render(
      <Button.Render
        props={{
          target: "driver/Start",
          label: "Start",
          writeValue: { type: "bool", value: true },
          style: "primary",
        }}
        bindings={{}}
        context={{
          mode: "runtime",
          onWriteTag: () => {},
          onSubscribeAlarms: () => () => {},
          onAckAlarm: () => {},
          onReadHistory: async () => [],
        }}
      />,
    );

    expect(
      screen.getByRole("button", { name: "Button" }).getAttribute("style"),
    ).toContain("var(--primary-color, #1f4e79)");
  });
});

it("covers the full registered graphics catalog and keeps commands distinct from tag writes", () => {
  expect(Object.keys(graphics).sort()).toEqual(
    components.map((item) => item.kind).sort(),
  );
  for (const item of graphicsCatalog) {
    expect(item.purpose.length).toBeGreaterThan(10);
    expect(item.group).toBeTruthy();
    expect([
      "command",
      "command-group",
      "display",
      "tag-write",
      "acknowledge",
    ]).toContain(item.access);
  }
  expect(graphics.Button.access).toBe("tag-write");
  expect(graphics.MachineCommand.access).toBe("command");
});

it("uses palette foreground and surface for numeric entry", () => {
  const { container } = render(
    <NumericInput.Render
      props={NumericInput.defaultProps}
      bindings={{}}
      context={{ mode: "designer", isSelected: false }}
    />,
  );
  const style = container.querySelector("input")?.getAttribute("style");
  expect(style).toContain("var(--surface");
  expect(style).toContain("var(--text-primary");
});

it("keeps the demo palette and checks both modes of every project preset", () => {
  expect(projectPalettes.OpenWebHMI.dark).toMatchObject({
    primary_color: "#008cc2",
    accent: "#65d1fa",
  });
  expect(projectPalettes.OpenWebHMI.light).toMatchObject({
    accent: "#00658e",
    primary_color: "#008cc2",
    background: "#f5f7fa",
    surface: "#ffffff",
    text_primary: "#0a0e1a",
  });
  expect(Object.keys(projectPalettes)).toHaveLength(13);
  expect(projectPalettes.Process.presentation).toBe("process");
  for (const mode of ["light", "dark"] as const) {
    const colors = projectPalettes.Process[mode];
    for (const neutral of [
      colors.background,
      colors.surface,
      colors.primary_color,
      colors.secondary_color,
    ]) {
      expect(new Set(neutral.slice(1).match(/../g)).size).toBe(1);
    }
    expect(
      new Set([
        colors.warning,
        colors.error,
        colors.accent,
        colors.primary_color,
      ]).size,
    ).toBe(4);
  }
  const luminance = (hex: string) => {
    const [r, g, b] = [1, 3, 5]
      .map((index) => parseInt(hex.slice(index, index + 2), 16) / 255)
      .map((value) =>
        value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4,
      );
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  for (const [name, theme] of Object.entries(projectPalettes)) {
    for (const mode of ["light", "dark"] as const) {
      const colors = theme[mode];
      expect(Object.keys(colors).sort()).toEqual(
        Object.keys(DEFAULT_THEME.light).sort(),
      );
      const css = themeProperties(colors);
      expect(css["--on-button-primary"]).toBe(
        name === "OpenWebHMI" ? "#ffffff" : css["--on-primary"],
      );
      if (name !== "OpenWebHMI") {
        expect(css["--button-primary"]).toBe(colors.primary_color);
      }
      for (const [ink, paper] of [
        [colors.text_primary, colors.surface],
        [colors.text_secondary, colors.surface],
        [colors.text_secondary, colors.background],
        [css["--on-primary"], colors.primary_color],
        [css["--on-button-primary"], css["--button-primary"]],
        [css["--on-secondary"], colors.secondary_color],
        [css["--on-error"], colors.error],
      ]) {
        const [dark, light] = [luminance(ink), luminance(paper)].sort(
          (a, b) => a - b,
        );
        expect(
          (light + 0.05) / (dark + 0.05),
          name + " " + mode + " " + ink + " " + paper,
        ).toBeGreaterThanOrEqual(4.5);
      }
    }
  }
});
