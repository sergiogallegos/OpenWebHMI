/* @vitest-environment jsdom */
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AlarmTable } from "../AlarmTable";
import { AlarmBanner } from "../AlarmBanner";
import { getComponentDefinition } from "../../registry";
import type { AlarmEvent, RuntimeContext } from "../../types";

const runtimeContext: RuntimeContext = {
  mode: "runtime",
  onWriteTag: vi.fn(),
};

afterEach(() => {
  cleanup();
});

describe("AlarmTable", () => {
  it.each(["Operator", "Viewer"])("expires a delayed clear independently of a stalled recurrence for %s", (role) => {
    vi.useFakeTimers();
    try {
      const listeners = new Set<(event: AlarmEvent) => void>();
      const onSubscribeAlarms: RuntimeContext["onSubscribeAlarms"] = (_, callback) => {
        listeners.add(callback);
        return () => listeners.delete(callback);
      };
      const onAckAlarm = vi.fn();
      const panel = (connected: boolean) => {
        const context = { ...runtimeContext, connected, onSubscribeAlarms, onAckAlarm,
          operatorSession: { name: role, roles: [role] } };
        return <>
          <AlarmTable.Render props={{ ...AlarmTable.defaultProps, stateFilter: "all", clearRetentionMs: 500 }}
            bindings={{}} context={context} />
          <AlarmBanner.Render props={AlarmBanner.defaultProps} bindings={{}} context={context} />
        </>;
      };
      const { rerender } = render(panel(true));
      const emit = (sample: AlarmEvent) => act(() => {
        for (const callback of listeners) callback(sample);
      });
      const earlier = event({ occurrence_id: "earlier", cleared_at_ms: 2_000 });
      const current = event({ occurrence_id: "current", activated_at_ms: 3_000, transitioned_at_ms: 3_000 });
      emit(earlier);
      emit(current);
      fireEvent.click(screen.getByRole("row", { name: /Normal · needs ack/ }));
      expect(screen.getByRole<HTMLButtonElement>("button", { name: "Ack" }).disabled).toBe(role === "Viewer");
      rerender(panel(false));
      expect(screen.queryByText("Trip earlier")).toBeNull();
      rerender(panel(true));
      emit(earlier);
      emit({ ...current, quality: "stale" });
      expect(screen.getByRole("button", { name: "warning alarms" }).textContent).toContain("2");
      emit({ ...earlier, state: "cleared", acknowledged_at_ms: 4_000, transitioned_at_ms: 4_000, who: "operator" });
      act(() => vi.advanceTimersByTime(300));
      emit({ ...current, quality: "bad" });
      expect(screen.getByText("Trip earlier")).toBeTruthy();
      expect(screen.getByText("BAD")).toBeTruthy();
      act(() => vi.advanceTimersByTime(200));
      expect(screen.queryByText("Trip earlier")).toBeNull();
      expect(screen.getByText("Trip current")).toBeTruthy();
      expect(screen.getByRole("button", { name: "warning alarms" }).textContent).toContain("1");
      emit(current);
      expect(screen.getByRole("cell", { name: "active" })).toBeTruthy();
      expect(screen.queryByText("BAD")).toBeNull();
      fireEvent.click(screen.getByText("Trip current"));
      fireEvent.click(screen.getByRole("button", { name: "Pin" }));
      emit({ ...current, state: "cleared", transitioned_at_ms: 6_000, acknowledged_at_ms: 5_000,
        cleared_at_ms: 6_000, who: "operator" });
      act(() => vi.advanceTimersByTime(500));
      expect(screen.getByRole("cell", { name: "cleared" })).toBeTruthy();
      fireEvent.click(screen.getByRole("button", { name: "Unpin" }));
      act(() => vi.advanceTimersByTime(499));
      expect(screen.getByRole("cell", { name: "cleared" })).toBeTruthy();
      act(() => vi.advanceTimersByTime(1));
      expect(screen.queryByRole("cell", { name: "cleared" })).toBeNull();
      expect(onAckAlarm).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });

  it.each(["default", "material"])("exposes operable cells without acknowledging on selection in %s", async (pack) => {
    const user = userEvent.setup();
    const onAck = vi.fn();
    const table = getComponentDefinition("AlarmTable", pack);
    expect(table).toBe(AlarmTable);
    render(
      <AlarmTable.Render
        props={{ ...AlarmTable.defaultProps, events, onAck }}
        bindings={{}}
        context={{ ...runtimeContext, operatorSession: { name: "Reader", roles: ["Viewer"] } }}
      />,
    );
    const rows = within(screen.getByRole("table", { name: "Alarms" })).getAllByRole("row");
    expect(rows).toHaveLength(3);
    expect(within(rows[0]).getAllByRole("columnheader").map(cell => cell.textContent))
      .toEqual(["Pri", "Alarm", "Value", "State", "Time"]);
    for (const row of rows.slice(1)) {
      expect(row.tagName).not.toBe("BUTTON");
      expect(within(row).getAllByRole("cell")).toHaveLength(5);
    }
    const high = within(rows[1]).getByRole("button", { name: /High pressure.*trip-1/ });
    const low = within(rows[2]).getByRole("button", { name: /Low flow/ });
    high.focus();
    await user.keyboard("{Enter}");
    expect(high.getAttribute("aria-pressed")).toBe("true");
    const ack = screen.getByRole<HTMLButtonElement>("button", { name: "Ack" });
    expect(ack.disabled).toBe(true);
    fireEvent.submit(ack.form!);
    await user.tab();
    expect(document.activeElement).toBe(low);
    await user.keyboard(" ");
    expect(high.getAttribute("aria-pressed")).toBe("false");
    expect(low.getAttribute("aria-pressed")).toBe("true");
    await user.click(within(rows[1]).getByRole("cell", { name: "active" }));
    expect(high.getAttribute("aria-pressed")).toBe("true");
    expect(onAck).not.toHaveBeenCalled();
  });

  it.each(["default", "material"])("uses the shared alarm color tokens in %s", async (pack) => {
    const user = userEvent.setup();
    expect(getComponentDefinition("AlarmBanner", pack)).toBe(AlarmBanner);
    expect(getComponentDefinition("AlarmTable", pack)).toBe(AlarmTable);
    const alarms = [...events, event({ label: "Level" })];
    render(
      <div style={{ "--surface": "#131826", "--error": "#b42325", "--warning": "#efaa36" } as React.CSSProperties}>
        <AlarmTable.Render props={{ ...AlarmTable.defaultProps, events: alarms, onAck: vi.fn() }}
          bindings={{}} context={runtimeContext} />
        <AlarmBanner.Render props={{ ...AlarmBanner.defaultProps, events: alarms }}
          bindings={{}} context={runtimeContext} />
      </div>,
    );
    for (const [band, token] of [["critical", "--error"], ["warning", "--warning"], ["info", "--primary-color"]]) {
      expect(screen.getByRole("button", { name: band + " alarms" }).style.cssText).toContain(token);
    }
    expect(screen.getByTitle("Quality: bad").style.cssText).toContain("--warning");
    const row = screen.getByRole("row", { name: /High pressure/ });
    expect(within(row).getByText("1").style.cssText).toContain("--error");
    await user.click(row);
    expect(screen.getByLabelText("Ack note").style.cssText).toContain("--surface");
  });

  it("targets the selected trip across a recurrence without reusing another note", () => {
    const listeners = new Set<(value: AlarmEvent) => void>();
    const onSubscribeAlarms = vi.fn<NonNullable<RuntimeContext["onSubscribeAlarms"]>>((_, callback) => {
      listeners.add(callback);
      return () => listeners.delete(callback);
    });
    const onAckAlarm = vi.fn();
    const panel = (connected: boolean) => {
      const context = { ...runtimeContext, connected, projectId: "station", onSubscribeAlarms, onAckAlarm };
      return (
        <>
          <AlarmTable.Render props={{ ...AlarmTable.defaultProps, maxEvents: 1 }} bindings={{}} context={context} />
          <AlarmBanner.Render props={AlarmBanner.defaultProps} bindings={{}} context={context} />
        </>
      );
    };
    const { rerender } = render(panel(true));
    const emit = (overrides: Partial<AlarmEvent>) => act(() => {
      for (const receive of listeners) receive(event(overrides));
    });
    const first = { occurrence_id: "trip-one", cleared_at_ms: 2_000 };
    const second = { occurrence_id: "trip-two", activated_at_ms: 3_000 };
    emit(first);
    const firstRow = screen.getByRole("row", { name: /Normal · needs ack/ });
    fireEvent.click(firstRow);
    const note = () => screen.getByLabelText<HTMLInputElement>("Ack note");
    fireEvent.change(note(), { target: { value: "Inspect first" } });
    emit(second);
    const secondRow = screen.getByRole("row", { name: /active/ });
    expect(screen.getByRole("button", { name: "warning alarms" }).textContent).toContain("2");
    expect(note().value).toBe("Inspect first");
    fireEvent.click(screen.getByRole("button", { name: "Ack" }));
    expect(onAckAlarm).toHaveBeenCalledExactlyOnceWith("alarm", "trip-one", "Inspect first");
    expect(note().value).toBe("Inspect first");
    fireEvent.change(note(), { target: { value: "Unrelated text" } });
    fireEvent.click(secondRow);
    expect(note().value).toBe("");
    emit({ occurrence_id: "old", state: "cleared" });
    expect(firstRow.isConnected).toBe(true);
    emit({ ...first, state: "cleared", acknowledged_at_ms: 4_000 });
    expect(firstRow.isConnected).toBe(false);
    expect(secondRow.isConnected).toBe(true);
    expect(screen.getByRole("button", { name: "warning alarms" }).textContent).toContain("1");
    expect(onSubscribeAlarms.mock.calls.map(([options]) => options.projectId)).toEqual(["station", "station"]);
    rerender(panel(false));
    expect(screen.queryByLabelText("Ack note")).toBeNull();
    expect(secondRow.isConnected).toBe(false);
    expect(screen.queryByRole("button", { name: "warning alarms" })).toBeNull();
    rerender(panel(true));
    emit(second);
    expect(screen.getAllByRole("row", { name: /Pressure/ })).toHaveLength(1);
    expect(screen.queryByLabelText("Ack note")).toBeNull();
    expect(onAckAlarm).toHaveBeenCalledTimes(1);
  });

  it("disables legacy and already acknowledged rows including direct form submission", () => {
    const onAck = vi.fn();
    const table = (alarm: AlarmEvent) => (
      <AlarmTable.Render
        props={{ ...AlarmTable.defaultProps, events: [alarm], onAck }}
        bindings={{}}
        context={runtimeContext}
      />
    );
    const { rerender } = render(table(event({})));
    for (const value of [event({}), event({ occurrence_id: "two", state: "acked" }),
      event({ occurrence_id: "three", acknowledged_at_ms: 2_000 })]) {
      rerender(table(value));
      fireEvent.click(screen.getByRole("row", { name: /Pressure/ }));
      const button = screen.getByRole<HTMLButtonElement>("button", { name: "Ack" });
      expect(button.disabled).toBe(true);
      fireEvent.submit(button.form!);
    }
    expect(onAck).not.toHaveBeenCalled();
  });

  it("shows same-state quality changes without clearing the active alarm", () => {
    let receive!: (event: AlarmEvent) => void;
    render(
      <AlarmTable.Render
        props={AlarmTable.defaultProps}
        bindings={{}}
        context={{ ...runtimeContext, onSubscribeAlarms: (_, callback) => {
          receive = callback;
          return () => {};
        } }}
      />,
    );
    for (const quality of ["good", "stale", "bad", "good"] as const) {
      act(() => receive(event({ quality })));
      const row = screen.getByRole("row", { name: /Pressure/ });
      expect(row.textContent).toContain("active");
      if (quality === "good") expect(row.textContent).not.toMatch(/BAD|STALE/);
      else expect(row.textContent).toContain(quality.toUpperCase());
    }
  });

  it("renders synthetic alarm events sorted by priority", () => {
    render(
      <AlarmTable.Render
        props={{ ...AlarmTable.defaultProps, stateFilter: "all", events }}
        bindings={{}}
        context={runtimeContext}
      />,
    );

    expect(screen.getByText("High pressure")).toBeTruthy();
    expect(screen.getByText("Low flow")).toBeTruthy();
    expect(screen.getByTitle("Quality: bad")).toBeTruthy();
  });

  it("ack button calls callback with id and note", async () => {
    const user = userEvent.setup();
    const onAck = vi.fn();
    render(
      <AlarmTable.Render
        props={{ ...AlarmTable.defaultProps, events, onAck }}
        bindings={{}}
        context={runtimeContext}
      />,
    );

    await user.click(screen.getByText("High pressure"));
    await user.type(screen.getByLabelText("Ack note"), "checked");
    await user.click(screen.getByRole("button", { name: "Ack" }));

    expect(onAck).toHaveBeenCalledWith("pressure-high", "trip-1", "checked");
  });

  it("priority filtering hides out-of-range rows", async () => {
    const user = userEvent.setup();
    render(
      <AlarmTable.Render
        props={{ ...AlarmTable.defaultProps, stateFilter: "all", events }}
        bindings={{}}
        context={runtimeContext}
      />,
    );

    const priorities = screen.getByRole("button", { name: "All priorities", pressed: true });
    const states = screen.getByRole("button", { name: "All states", pressed: true });
    await user.click(screen.getByRole("button", { name: "info", pressed: false }));

    expect(priorities.getAttribute("aria-pressed")).toBe("false");
    expect(states.getAttribute("aria-pressed")).toBe("true");
    await user.click(screen.getByRole("button", { name: "Sort: time", pressed: false }));
    expect(screen.getByRole("button", { name: "Sort: time", pressed: true })).toBeTruthy();
    expect(screen.queryByText("High pressure")).toBeNull();
    expect(screen.getByText("Low flow")).toBeTruthy();
  });
});

const events: AlarmEvent[] = [
  event({
    alarm_id: "flow-low",
    label: "Low flow",
    priority: 4,
    value: { type: "real", value: 12 },
    quality: "good",
  }),
  event({
    alarm_id: "pressure-high",
    occurrence_id: "trip-1",
    label: "High pressure",
    priority: 1,
    value: { type: "real", value: 250 },
    quality: "bad",
  }),
];

function event(overrides: Partial<AlarmEvent>): AlarmEvent {
  return {
    kind: "alarm.event",
    alarm_id: "alarm",
    label: "Alarm",
    priority: 3,
    state: "active",
    tag_path: "rockwell-1/Pressure",
    value: { type: "real", value: 0 },
    quality: "good",
    activated_at_ms: 1_000,
    transitioned_at_ms: 1_000,
    who: null,
    note: null,
    message: "Alarm message",
    ...overrides,
  };
}
