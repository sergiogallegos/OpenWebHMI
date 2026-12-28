/* @vitest-environment jsdom */
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { HistoryPoint } from "@openwebhmi/protocol";
import { Trend } from "../Trend";
import type { RuntimeContext } from "../../types";

afterEach(() => {
  cleanup();
});

describe("Trend", () => {
  it("shows the current quality when the legend is hidden", () => {
    const plot = (quality: HistoryPoint["quality"]) => (
      <Trend.Render
        props={{ ...Trend.defaultProps, tagPaths: ["pressure"], showLegend: false }}
        bindings={{}}
        context={{ ...runtimeContext(undefined), liveValues: {
          pressure: { ts: 1000, value: { type: "real", value: 0 }, quality },
        } }}
      />
    );
    const { rerender } = render(plot("stale"));
    expect(screen.getByText("pressure · STALE")).toBeTruthy();
    rerender(plot("good"));
    expect(screen.queryByText("pressure · STALE")).toBeNull();
  });

  it("breaks the healthy trace at quality gaps and string diagnostics", async () => {
    const samples: HistoryPoint[] = [
      point(1_000, 1, "good"),
      point(2_000, 8000, "stale"),
      point(3_000, 2, "good"),
      { ...point(4_000, 0, "bad"), value: { type: "string", value: "driver lost" } },
      point(5_000, 0, "good"),
      point(6_000, 3, "good"),
    ];
    await act(async () => {
      render(<Trend.Render props={Trend.defaultProps} bindings={{}} context={runtimeContext(async () => samples)} />);
    });
    const chart = screen.getByRole("img", { name: "Trend chart" });
    const trace = chart.querySelector("path")!.getAttribute("d")!;
    expect(trace.match(/M/g)).toHaveLength(3);
    expect(trace.match(/L/g)).toHaveLength(1);
    expect(chart.textContent).not.toContain("8000");
    expect(trace).not.toMatch(/NaN|Infinity/);
  });

  it("keeps quality changes at the same timestamp while history loads", async () => {
    const ts = Date.now();
    let finish!: (points: HistoryPoint[]) => void;
    const pending = new Promise<HistoryPoint[]>((resolve) => { finish = resolve; });
    const context = runtimeContext(() => pending);
    const chart = (quality?: HistoryPoint["quality"]) => (
      <Trend.Render
        props={{ ...Trend.defaultProps, tagPaths: ["pressure"] }}
        bindings={{}}
        context={{ ...context, liveValues: quality
          ? { pressure: { ts, quality, value: { type: "real", value: 0 } } }
          : {} }}
      />
    );
    const { rerender } = render(chart("good"));
    const legend = screen.getByRole("button", { name: /pressure/ });
    expect(legend.textContent).toContain("0.00");
    rerender(chart("stale"));
    expect(legend.textContent).toContain("STALE");
    await act(async () => finish([point(ts - 1000, 42, "good")]));
    expect(legend.textContent).toContain("STALE");
    rerender(chart("bad"));
    expect(legend.textContent).toContain("BAD");
    rerender(chart("good"));
    expect(legend.textContent).toBe("pressure0.00");
    rerender(chart());
    expect(legend.textContent).toContain("UNAVAILABLE");
    rerender(chart("good"));
    const trace = screen.getByRole("img").querySelector("path")!.getAttribute("d")!;
    expect(trace.match(/M/g)).toHaveLength(3);
  });

  it("renders loading while initial history fetch is in flight", () => {
    render(
      <Trend.Render
        props={Trend.defaultProps}
        bindings={{}}
        context={runtimeContext(() => new Promise(() => undefined))}
      />,
    );

    expect(screen.getByText("loading...")).toBeTruthy();
  });

  it("renders fetched history as an SVG path", async () => {
    render(
      <Trend.Render
        props={{ ...Trend.defaultProps, tagPaths: ["rockwell-1/Pressure"] }}
        bindings={{}}
        context={runtimeContext(async () => history(10, 20))}
      />,
    );

    await waitFor(() => expect(screen.queryByText("loading...")).toBeNull());
    expect(screen.getByRole("img", { name: "Trend chart" }).querySelectorAll("path").length).toBeGreaterThan(0);
    expect(screen.getByText("rockwell-1/Pressure")).toBeTruthy();
    expect(screen.getByText("20.00")).toBeTruthy();
  });

  it("appends live tag updates without replacing the existing SVG element", async () => {
    const readHistory = async () => history(10);
    const { rerender } = render(
      <Trend.Render
        props={{ ...Trend.defaultProps, tagPaths: ["rockwell-1/Pressure"] }}
        bindings={{}}
        context={runtimeContext(readHistory)}
      />,
    );

    await waitFor(() => expect(screen.queryByText("loading...")).toBeNull());
    const svg = screen.getByRole("img", { name: "Trend chart" });
    const firstPath = svg.querySelector("path");

    rerender(
      <Trend.Render
        props={{ ...Trend.defaultProps, tagPaths: ["rockwell-1/Pressure"] }}
        bindings={{}}
        context={{
          ...runtimeContext(readHistory),
          liveValues: {
            "rockwell-1/Pressure": {
              value: { type: "real", value: 30 },
              quality: "good",
              ts: Date.now(),
            },
          },
        }}
      />,
    );

    await waitFor(() => expect(screen.getAllByText("30.00").length).toBeGreaterThan(0));
    expect(screen.getByRole("img", { name: "Trend chart" })).toBe(svg);
    expect(svg.querySelector("path")).toBe(firstPath);
  });

  it("renders two pens with distinct colors in the legend", async () => {
    render(
      <Trend.Render
        props={{
          ...Trend.defaultProps,
          tagPaths: ["rockwell-1/Pressure", "rockwell-1/Counter"],
        }}
        bindings={{}}
        context={runtimeContext(async () => history(1, 2))}
      />,
    );

    await waitFor(() => expect(screen.queryByText("loading...")).toBeNull());
    const pressure = screen.getByRole("button", { name: /rockwell-1\/Pressure/ });
    const counter = screen.getByRole("button", { name: /rockwell-1\/Counter/ });
    expect(pressure.querySelector("span")?.getAttribute("style")).not.toBe(
      counter.querySelector("span")?.getAttribute("style"),
    );
  });

  it("renders bad-quality samples as dashed paths", async () => {
    render(
      <Trend.Render
        props={Trend.defaultProps}
        bindings={{}}
        context={runtimeContext(async () => [
          point(1_000, 10, "good"),
          point(2_000, 12, "bad"),
        ])}
      />,
    );

    await waitFor(() => expect(screen.queryByText("loading...")).toBeNull());
    expect(
      screen.getByRole("img", { name: "Trend chart" }).querySelector(
        'path[stroke-dasharray="5 4"]',
      ),
    ).toBeTruthy();
  });

  it("toggles pen visibility from the legend", async () => {
    const user = userEvent.setup();
    render(
      <Trend.Render
        props={Trend.defaultProps}
        bindings={{}}
        context={runtimeContext(async () => history(10, 20))}
      />,
    );
    await waitFor(() => expect(screen.queryByText("loading...")).toBeNull());

    await user.click(screen.getByRole("button", { name: /rockwell-1\/Pressure/ }));
    expect(screen.getByRole("button", { name: /rockwell-1\/Pressure/ }).style.opacity).toBe("0.45");
  });
});

function runtimeContext(
  onReadHistory: RuntimeContext["onReadHistory"],
): RuntimeContext {
  return {
    mode: "runtime",
    onWriteTag: vi.fn(),
    onReadHistory,
    liveValues: {},
  };
}

function history(...values: number[]): HistoryPoint[] {
  return values.map((value, index) => point((index + 1) * 1_000, value, "good"));
}

function point(
  tsMs: number,
  value: number,
  quality: HistoryPoint["quality"],
): HistoryPoint {
  return {
    ts_ms: tsMs,
    value: { type: "real", value },
    quality,
  };
}
