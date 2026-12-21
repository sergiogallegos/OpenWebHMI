import diagnostics from "../../../../examples/projects/automated-cell-1/views/diagnostics.json";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { BoundValue } from "@openwebhmi/component-library";
import type { View } from "@openwebhmi/protocol";
import { collectTagPaths, ViewRenderer } from "../ViewRenderer";

afterEach(cleanup);

describe("ViewRenderer", () => {
  it("renders a nested tree and passes tag bindings to components", () => {
    render(
      <ViewRenderer
        view={viewWithDisplay("Pressure")}
        projectId="phase1-demo"
        boundValues={{
          "rockwell-1/Pressure": realValue(42.25, "good"),
        }}
        onWriteTag={vi.fn()}
        onSubscribeAlarms={vi.fn()}
        onAckAlarm={vi.fn()}
        onReadHistory={vi.fn()}
      />,
    );

    expect(screen.getByText("Pressure")).toBeTruthy();
    expect(screen.getByText("42.3")).toBeTruthy();
    expect(screen.getByText("psi")).toBeTruthy();
    expect(collectTagPaths(viewWithDisplay("Pressure"))).toEqual([
      "rockwell-1/Pressure",
    ]);
  });

  it("reflects a hot-reloaded view tree", () => {
    const { rerender } = render(
      <ViewRenderer
        view={viewWithDisplay("Pressure")}
        projectId="phase1-demo"
        boundValues={{
          "rockwell-1/Pressure": realValue(41, "good"),
        }}
        onWriteTag={vi.fn()}
        onSubscribeAlarms={vi.fn()}
        onAckAlarm={vi.fn()}
        onReadHistory={vi.fn()}
      />,
    );

    rerender(
      <ViewRenderer
        view={viewWithDisplay("Line pressure")}
        projectId="phase1-demo"
        boundValues={{
          "rockwell-1/Pressure": realValue(43, "good"),
        }}
        onWriteTag={vi.fn()}
        onSubscribeAlarms={vi.fn()}
        onAckAlarm={vi.fn()}
        onReadHistory={vi.fn()}
      />,
    );

    expect(screen.queryByText("Pressure")).toBeNull();
    expect(screen.getByText("Line pressure")).toBeTruthy();
    expect(screen.getByText("43.0")).toBeTruthy();
  });

  it("renders missing live bindings as undefined component bindings", () => {
    render(
      <ViewRenderer
        view={viewWithDisplay("Pressure")}
        projectId="phase1-demo"
        boundValues={{}}
        onWriteTag={vi.fn()}
        onSubscribeAlarms={vi.fn()}
        onAckAlarm={vi.fn()}
        onReadHistory={vi.fn()}
      />,
    );

    expect(screen.getByText("--")).toBeTruthy();
  });

  it("passes bad quality bound values through", () => {
    render(
      <ViewRenderer
        view={viewWithDisplay("Pressure")}
        projectId="phase1-demo"
        boundValues={{
          "rockwell-1/Pressure": realValue(12, "bad"),
        }}
        onWriteTag={vi.fn()}
        onSubscribeAlarms={vi.fn()}
        onAckAlarm={vi.fn()}
        onReadHistory={vi.fn()}
      />,
    );

    expect(screen.getByLabelText("Value display").getAttribute("title")).toContain(
      "bad",
    );
  });

  it("subscribes to all IoMonitor channels", () => {
    const view = viewWithTrend();
    view.root.children[0].kind = "IoMonitor";
    expect(collectTagPaths(view)).toEqual(["rockwell-1/Counter", "rockwell-1/Pressure"]);
  });

  it("collects Trend tag paths from props", () => {
    expect(collectTagPaths(viewWithTrend())).toEqual([
      "rockwell-1/Counter",
      "rockwell-1/Pressure",
    ]);
  });
});

function viewWithDisplay(label: string): View {
  return {
    id: "home",
    title: "Home",
    schema_version: 1,
    root: {
      id: "root",
      kind: "Container",
      props: { direction: "column", gap: 8, padding: 12, background: "#ffffff" },
      bindings: [],
      children: [
        {
          id: "label",
          kind: "Label",
          props: { text: label, color: "#1f2933", fontSize: 16 },
          bindings: [],
          children: [],
        },
        {
          id: "pressure",
          kind: "ValueDisplay",
          props: { format: "number", decimals: 1, unit: "psi" },
          bindings: [
            {
              prop: "value",
              source: { kind: "tag", path: "rockwell-1/Pressure" },
            },
          ],
          children: [],
        },
      ],
    },
  };
}

function viewWithTrend(): View {
  return {
    id: "home",
    title: "Home",
    schema_version: 1,
    root: {
      id: "root",
      kind: "Container",
      props: {},
      bindings: [],
      children: [
        {
          id: "trend",
          kind: "Trend",
          props: {
            tagPaths: ["rockwell-1/Pressure", "rockwell-1/Counter"],
            windowSeconds: 60,
            maxPoints: 120,
            showLegend: true,
          },
          bindings: [],
          children: [],
        },
      ],
    },
  };
}

function realValue(value: number, quality: BoundValue["quality"]): BoundValue {
  return {
    value: { type: "real", value },
    quality,
    ts: Date.UTC(2026, 3, 27),
  };
}

it.each([null, "material"])(
  "blocks disconnected static buttons without replay in %s",
  (packId) => {
    const write = vi.fn();
    const view = viewWithDisplay("Pressure");
    view.root = {
      id: "start",
      kind: "Button",
      props: { target: "demo/start" },
      bindings: [],
      children: [],
    };
    const display = (connected: boolean) => (
      <ViewRenderer
        view={view}
        connected={connected}
        projectId="demo"
        packId={packId}
        boundValues={{}}
        onWriteTag={write}
        onSubscribeAlarms={vi.fn()}
        onAckAlarm={vi.fn()}
        onReadHistory={vi.fn()}
      />
    );
    const { rerender } = render(display(false));
    const button = screen.getByRole("button", {
      name: "Button",
    }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    button.click();
    rerender(display(true));
    expect(write).not.toHaveBeenCalled();
    button.click();
    expect(write).toHaveBeenCalledTimes(1);
  },
);

it("subscribes to every permissive used by the diagnostic list", () => {
  expect(collectTagPaths(diagnostics as View)).toEqual(["cell/auto", "cell/clear", "cell/stopped"]);
});
