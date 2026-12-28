import diagnostics from "../../../../examples/projects/automated-cell-1/views/diagnostics.json";
import {
  act,
  cleanup,
  fireEvent,
  render,
  renderHook,
  screen,
} from "@testing-library/react";
import modbusAssembly from "../../../../examples/projects/cell1-modbus/views/machine.json";
import uaAssembly from "../../../../examples/projects/cell1-opcua/views/machine.json";
import stationView from "../../../../examples/projects/cell1-station/views/machine.json";
import assembly from "../../../../examples/projects/cell1/views/machine.json";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { BoundValue } from "@openwebhmi/component-library";
import type { View } from "@openwebhmi/protocol";
import { collectTagPaths, ViewRenderer } from "../ViewRenderer";
import { assemblyFrame } from "../cell/assemblyFrame";
import { GatewayClient } from "../gatewayClient";
import { useTagBindings } from "../useTagBindings";

afterEach(cleanup);

it("does not reuse an old reading when a binding is resubscribed", () => {
  const client = new GatewayClient({ url: "ws://localhost" });
  const subscribe = vi.spyOn(client, "subscribe");
  const { result, rerender } = renderHook((paths) => useTagBindings(client, paths), {
    initialProps: ["tank/level"],
  });
  const receive = subscribe.mock.calls[0]![1];
  act(() => receive(realValue(12, "good")));
  expect(result.current.boundValues["tank/level"]?.quality).toBe("good");
  rerender(["tank/level", "tank/flow"]);
  expect(result.current.boundValues["tank/level"]).toBeUndefined();
  act(() => receive(realValue(13, "good")));
  expect(result.current.boundValues["tank/level"]).toBeUndefined();
});

describe("ViewRenderer", () => {
  it("renders a trusted pressure badge from a runtime tag and hides stale or absent data", () => {
    const view = pressureView({ packageVersion: "1.0.0", label: "Header pressure", value: 999 });
    expect(collectTagPaths(view)).toEqual(["header/pressure"]);
    const write = vi.fn();
    const runtime = (sample?: BoundValue) => (
      <ViewRenderer
        view={view}
        projectId="pump"
        connected
        boundValues={{ "header/pressure": sample }}
        onWriteTag={write}
        onSubscribeAlarms={vi.fn()}
        onReadHistory={vi.fn()}
      />
    );
    const { rerender } = render(runtime());
    const badge = () => screen.getByRole("group", { name: "Header pressure" });
    expect(badge().textContent).toContain("Unavailable");
    expect(badge().textContent).not.toContain("999");
    rerender(runtime(realValue(123.42, "good")));
    expect(badge().textContent).toContain("123.4 kPa");
    rerender(runtime(realValue(123.42, "stale")));
    expect(badge().textContent).toContain("Stale");
    expect(badge().textContent).not.toContain("123.4");
    expect(badge().textContent).not.toContain("999");
    expect(write).not.toHaveBeenCalled();
  });

  it.each([
    [{ label: "Header pressure" }, /packageVersion 1\.0\.0/],
    [{ label: "Header pressure", packageVersion: "2.0.0" }, /packageVersion 1\.0\.0/],
    [{ label: "Header pressure", packageVersion: "1.0.0", html: "<script>" }, /unsupported properties/],
  ] as const)("rejects unsupported pressure badge properties %j", (props, problem) => {
    const view = pressureView(props);
    expect(collectTagPaths(view)).toEqual([]);
    render(
      <ViewRenderer
        view={view}
        projectId="pump"
        connected
        boundValues={{ "header/pressure": realValue(123.42, "good") }}
        onWriteTag={vi.fn()}
        onSubscribeAlarms={vi.fn()}
        onReadHistory={vi.fn()}
      />,
    );
    expect(screen.getByRole("alert").textContent).toMatch(problem);
    expect(screen.queryByRole("group", { name: "Header pressure" })).toBeNull();
  });

  it.each([
    ["OPC UA", "cell1-opcua", uaAssembly],
    ["Modbus TCP", "cell1-modbus", modbusAssembly],
  ] as const)(
    "shows %s automatic recovery with no station commands",
    (protocol, projectId, view) => {
      const write = vi.fn();
      const values: Record<string, BoundValue> = {
        "cell/state": {
          value: { type: "string", value: "Faulted" },
          quality: "good",
          ts: 0,
        },
      };
      render(
        <ViewRenderer
          view={view as unknown as View}
          projectId={projectId}
          connected
          machineFrame={assemblyFrame(
            values,
            true,
            undefined,
            vi.fn(),
            new Map(),
            protocol,
          )}
          boundValues={values}
          onWriteTag={write}
          onSubscribeAlarms={vi.fn()}
          onAckAlarm={vi.fn()}
          onReadHistory={vi.fn()}
        />,
      );
      expect(screen.getByText(`${protocol} · Read only`)).toBeTruthy();
      expect(screen.getByText("Auto recovery")).toBeTruthy();
      expect(screen.getByTitle("Local date and time")).toBeTruthy();
      expect(
        screen.queryByRole("button", {
          name: /^(Start|Stop|Auto|Manual|Single cycle|Reset alarm)$/,
        }),
      ).toBeNull();
      fireEvent.click(screen.getByRole("button", { name: "Alarms" }));
      expect(write).not.toHaveBeenCalled();
    },
  );

  it("rolls the local date over at midnight independently of station elapsed time", () => {
    vi.useFakeTimers();
    try {
      vi.setSystemTime(new Date(2026, 11, 31, 23, 59, 59));
      const values: Record<string, BoundValue> = {
        "cell/clock": {
          value: { type: "string", value: "00:01:04" },
          quality: "good",
          ts: 0,
        },
      };
      const { unmount } = render(
        <ViewRenderer
          view={assembly as unknown as View}
          projectId="cell1"
          connected
          machineFrame={assemblyFrame(
            values,
            true,
            undefined,
            vi.fn(),
            new Map(),
          )}
          boundValues={values}
          onWriteTag={vi.fn()}
          onSubscribeAlarms={vi.fn()}
          onAckAlarm={vi.fn()}
          onReadHistory={vi.fn()}
        />,
      );
      const clock = screen.getByTitle("Local date and time");
      expect(clock.textContent).toContain("Dec 31, 2026");
      expect(clock.textContent).toContain("23:59:59");
      act(() => vi.advanceTimersByTime(1000));
      expect(clock.textContent).toContain("Jan 1, 2027");
      expect(clock.textContent).toContain("00:00:00");
      expect(screen.getByText("Elapsed · 00:01:04")).toBeTruthy();
      unmount();
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });

  it("keeps Cell 1 feedback outside the buttons and opens alarms without a command", () => {
    const write = vi.fn();
    const request = vi.fn();
    const logout = vi.fn();
    const values: Record<string, BoundValue> = {
      "cell/state": {
        value: { type: "string", value: "Running" },
        quality: "good",
        ts: 0,
      },
      "cell/alarms": {
        value: { type: "int", value: 1 },
        quality: "good",
        ts: 0,
      },
      "cell/stopAllowed": {
        value: { type: "bool", value: true },
        quality: "good",
        ts: 0,
      },
      "cell/stopped": {
        value: { type: "bool", value: false },
        quality: "good",
        ts: 0,
      },
    };
    const display = (connected: boolean, result?: "pending" | "timeout") => {
      const actions = new Map([["machine.stop", { request, result }]]);
      return (
        <ViewRenderer
          view={assembly as unknown as View}
          projectId="cell1"
          connected={connected}
          machineActions={actions}
          machineFrame={assemblyFrame(
            values,
            connected,
            undefined,
            logout,
            actions,
          )}
          boundValues={values}
          onWriteTag={write}
          onSubscribeAlarms={vi.fn()}
          onAckAlarm={vi.fn()}
          onReadHistory={vi.fn()}
        />
      );
    };
    const { rerender } = render(display(true));
    expect(
      screen
        .getByRole("button", { name: "Overview" })
        .querySelector('svg[aria-hidden="true"]'),
    ).toBeTruthy();
    expect(screen.getByText("Production running")).toBeTruthy();
    expect(screen.getByText(/Available · Stop/)).toBeTruthy();
    for (const name of [
      "Auto",
      "Manual",
      "Start",
      "Stop",
      "Single cycle",
      "Reset alarm",
    ]) {
      const button = screen.getByRole("button", { name });
      expect(button.querySelectorAll('svg[aria-hidden="true"]')).toHaveLength(
        1,
      );
      expect(button.textContent).toBe(name);
    }
    const stop = screen.getByRole("button", { name: "Stop" });
    rerender(display(true, "pending"));
    expect(stop.textContent).toBe("Stop");
    expect(stop.getAttribute("aria-description")).toContain("Request pending");
    expect(screen.getByText(/Stop · Request pending/)).toBeTruthy();
    rerender(display(true, "timeout"));
    expect(
      screen.getByText(/Stop · Request timeout · Check actual state/),
    ).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "View alarms · 1" }));
    expect(screen.getByRole("region", { name: "Alarms" })).toBeTruthy();
    rerender(display(false));
    expect(screen.queryByText("Production running")).toBeNull();
    expect(
      screen.getByRole("button", { name: "View alarms · —" }),
    ).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Log out" }));
    expect(logout).toHaveBeenCalledOnce();
    expect(write).not.toHaveBeenCalled();
    expect(request).not.toHaveBeenCalled();
  });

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

    expect(
      screen.getByLabelText("Value display").getAttribute("title"),
    ).toContain("bad");
  });

  it("shows unavailable feedback instead of falling back to a configured zero", () => {
    const view = viewWithDisplay("Pressure");
    view.root.children[1]!.props = { value: { type: "real", value: 0 }, format: "number" };
    const panel = (reading?: BoundValue) => (
      <ViewRenderer
        view={view}
        projectId="demo"
        boundValues={{ "rockwell-1/Pressure": reading }}
        onWriteTag={vi.fn()}
        onSubscribeAlarms={vi.fn()}
        onAckAlarm={vi.fn()}
        onReadHistory={vi.fn()}
      />
    );
    const { rerender } = render(panel());
    const display = screen.getByLabelText("Value display");
    expect(display.textContent).toContain("UNAVAILABLE");
    expect(display.textContent).not.toContain("0.00");
    rerender(panel({ ...realValue(0, "bad"), value: { type: "string", value: "" } }));
    expect(display.textContent).toContain("BAD");
    expect(display.textContent).not.toContain("0.00");
    for (const quality of ["bad", "stale", "uncertain"] as const) {
      rerender(panel(realValue(0, quality)));
      expect(display.textContent).toContain(quality.toUpperCase());
      expect(display.title).toContain("2026-04-27");
    }
    rerender(panel(realValue(0, "good")));
    expect(display.textContent).toBe("0.00");
  });

  it("subscribes to all IoMonitor channels", () => {
    const view = viewWithTrend();
    view.root.children[0].kind = "IoMonitor";
    expect(collectTagPaths(view)).toEqual([
      "rockwell-1/Counter",
      "rockwell-1/Pressure",
    ]);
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
      props: {
        direction: "column",
        gap: 8,
        padding: 12,
        background: "#ffffff",
      },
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

function pressureView(props: Record<string, unknown>): View {
  return {
    id: "pump",
    title: "Pump station",
    schema_version: 1,
    root: {
      id: "header",
      kind: "PressureBadge",
      props,
      bindings: [{ prop: "value", source: { kind: "tag", path: "header/pressure" } }],
      children: [],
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
  expect(collectTagPaths(diagnostics as View)).toEqual([
    "cell/auto",
    "cell/clear",
    "cell/stopped",
  ]);
});

it("shows PLC mode, job, operation and stored Station 01 parts without writes", async () => {
  const values: Record<string, BoundValue> = {};
  for (const [key, value] of Object.entries({
    state: "Running",
    operation: "04 Tighten fastener",
    mode: "Auto",
  }))
    values["cell/" + key] = {
      value: { type: "string", value },
      quality: "good",
      ts: 0,
    };
  const write = vi.fn();
  const request = vi.fn().mockResolvedValue(
    Response.json({
      count: 1,
      passes: 1,
      missing: 0,
      rows: [
        {
          cycle: 42,
          part: "AC-000042",
          result: "Pass",
          observed_utc: "2026-12-22T11:11:11Z",
        },
      ],
    }),
  );
  vi.stubGlobal("fetch", request);
  try {
    render(
      <ViewRenderer
        view={stationView as unknown as View}
        projectId="cell1-station"
        connected
        machineFrame={assemblyFrame(
          values,
          true,
          undefined,
          vi.fn(),
          new Map(),
          "EtherNet/IP",
          "cell1-station",
        )}
        boundValues={values}
        onWriteTag={write}
        onSubscribeAlarms={vi.fn()}
        onAckAlarm={vi.fn()}
        onReadHistory={vi.fn()}
      />,
    );
    expect(screen.getByText("Automatic")).toBeTruthy();
    expect(screen.getByText("Cell 1 assembly")).toBeTruthy();
    expect(screen.getByText("Tighten fastener")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Production" }));
    expect(await screen.findByText("AC-000042")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Download PDF" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Download CSV" })).toBeTruthy();
    request.mockResolvedValueOnce(
      Response.json({
        rows: [
          {
            ts_ms: 1000,
            alarm_id: "station01-jam",
            from_state: "active",
            to_state: "acked",
            who: "operator",
            note: "Cleared outfeed",
          },
        ],
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Alarms" }));
    expect(await screen.findByText("Cleared outfeed")).toBeTruthy();
    expect(screen.getByText("Acknowledged")).toBeTruthy();
    expect(screen.getByText("operator")).toBeTruthy();
    expect(request).toHaveBeenLastCalledWith(
      "/station-production/alarms",
      expect.objectContaining({ cache: "no-store" }),
    );
    request.mockResolvedValueOnce(new Response(null, { status: 403 }));
    fireEvent.click(screen.getByRole("button", { name: "Refresh history" }));
    expect(await screen.findByText(/Alarm history unavailable/)).toBeTruthy();
    expect(screen.queryByText("Cleared outfeed")).toBeNull();
    request.mockResolvedValueOnce(Response.json({ rows: [] }));
    fireEvent.click(screen.getByRole("button", { name: "Refresh history" }));
    expect(
      await screen.findByText("No recorded Station 01 alarms."),
    ).toBeTruthy();
    expect(write).not.toHaveBeenCalled();
  } finally {
    vi.unstubAllGlobals();
  }
});
