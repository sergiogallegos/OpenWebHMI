/* @vitest-environment jsdom */
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { TagValue } from "@openwebhmi/protocol";
import { componentRegistry, components, getComponentDefinition } from "../../registry";
import type { AlarmEvent, BoundValue, DesignerContext, MachineAction, RuntimeContext } from "../../types";
import { AlarmBanner } from "../AlarmBanner";
import { BarChart } from "../BarChart";
import { Button } from "../Button";
import { Card } from "../Card";
import { Container } from "../Container";
import { DataGrid } from "../DataGrid";
import { Divider } from "../Divider";
import { Dropdown } from "../Dropdown";
import { Gauge } from "../Gauge";
import { Image } from "../Image";
import { Indicator } from "../Indicator";
import { Label } from "../Label";
import { Modal } from "../Modal";
import { MultiState } from "../MultiState";
import { NumericInput } from "../NumericInput";
import { PieChart } from "../PieChart";
import { ProgressBar } from "../ProgressBar";
import { Slider } from "../Slider";
import { Spinner } from "../Spinner";
import { Stepper } from "../Stepper";
import { ControlStatus, StationHeader, stationIcons } from "../Station";
import { Tabs } from "../Tabs";
import { ToggleSwitch } from "../ToggleSwitch";
import { ValueDisplay } from "../ValueDisplay";

const runtimeContext: RuntimeContext = {
  mode: "runtime",
  onWriteTag: vi.fn(),
};

const designerContext: DesignerContext = {
  mode: "designer",
  isSelected: false,
};

const goodString = bound({ type: "string", value: "Bound" }, "good");
const badString = bound({ type: "string", value: "Faulted" }, "bad");
const goodNumber = bound({ type: "real", value: 12.345 }, "good");
const badNumber = bound({ type: "real", value: 99.5 }, "bad");
const goodBool = bound({ type: "bool", value: true }, "good");
const badBool = bound({ type: "bool", value: false }, "bad");

afterEach(() => {
  cleanup();
});

describe("componentRegistry", () => {
  it("offers every registered kind in the Designer palette", () => {
    expect(components.map(component => component.kind).sort()).toEqual(Object.keys(componentRegistry).sort());
  });

  it("exports the registered components by kind", () => {
    expect(Object.keys(componentRegistry).sort()).toEqual([
      "AlarmBanner",
      "AlarmTable",
      "BarChart",
      "Button",
      "CameraViewer",
      "Card",
      "CommandBar",
      "Container",
      "DataGrid",
      "DeviceCard",
      "Divider",
      "Dropdown",
      "Gauge",
      "Image",
      "Indicator",
      "InspectionConveyor",
      "InspectionTable",
      "IoMonitor",
      "KpiCard",
      "Label",
      "MachineCommand",
      "MachineLayout",
      "MachineStatusBar",
      "Modal",
      "ModeSelector",
      "MultiState",
      "NumericInput",
      "OperatorMessage",
      "OperatorSession",
      "PermissiveList",
      "PieChart",
      "PressureBadge",
      "ProgressBar",
      "ResultIndicator",
      "SignalChip",
      "Slider",
      "Spinner",
      "Stepper",
      "Tabs",
      "ToggleSwitch",
      "Trend",
      "ValueDisplay",
    ]);
  });
});

describe("Tabs", () => {
  it("renders active child and supports keyboard navigation", async () => {
    const user = userEvent.setup();
    render(
      <Tabs.Render props={Tabs.defaultProps} bindings={{}} context={runtimeContext}>
        <span>Overview child</span>
        <span>Details child</span>
      </Tabs.Render>,
    );
    expect(screen.getByText("Overview child")).toBeTruthy();
    fireEvent.keyDown(screen.getByRole("tablist"), { key: "ArrowRight" });
    expect(screen.getByText("Details child")).toBeTruthy();
  });

  it("uses bad-quality activeTab fallback", () => {
    render(<Tabs.Render props={{ ...Tabs.defaultProps, activeTab: "details" }} bindings={{ activeTab: badString }} context={runtimeContext} />);
    expectBadQuality(screen.getByLabelText("Tabs"));
  });
});

describe("Modal", () => {
  it("renders inline in designer mode", () => {
    render(<Modal.Render props={{ ...Modal.defaultProps, open: true }} bindings={{}} context={designerContext}>Body</Modal.Render>);
    expect(screen.getByText("Modal preview")).toBeTruthy();
  });

  it("writes confirm and suppresses designer writes", async () => {
    const user = userEvent.setup();
    const onWriteTag = vi.fn();
    render(<Modal.Render props={{ ...Modal.defaultProps, open: true, confirmTagPath: "confirm" }} bindings={{}} context={{ mode: "runtime", onWriteTag }}>Body</Modal.Render>);
    await user.click(screen.getByRole("button", { name: "Confirm" }));
    expect(onWriteTag).toHaveBeenCalledWith("confirm", { type: "bool", value: true });
  });
});

describe("DataGrid", () => {
  it("sorts rows by column and paginates", async () => {
    const user = userEvent.setup();
    render(<DataGrid.Render props={{ ...DataGrid.defaultProps, pageSize: 1 }} bindings={{}} context={runtimeContext} />);
    expect(screen.getByText("Pressure")).toBeTruthy();
    await user.click(screen.getByText(/Value/));
    expect(screen.getByText("Counter")).toBeTruthy();
    await user.click(screen.getByText("Next"));
    expect(screen.getByText("Pressure")).toBeTruthy();
  });

  it("parses rows from string tag and renders bad quality", () => {
    render(<DataGrid.Render props={DataGrid.defaultProps} bindings={{ rows: bound({ type: "string", value: '[{"tag":"A","value":1,"state":"Good"}]' }, "bad") }} context={runtimeContext} />);
    expect(screen.getByText("A")).toBeTruthy();
    expectBadQuality(screen.getByLabelText("Data grid"));
  });
});

describe("BarChart", () => {
  it("renders with bound JSON data", () => {
    render(<BarChart.Render props={BarChart.defaultProps} bindings={{ data: bound({ type: "string", value: '[{"label":"Pump","value":5}]' }, "good") }} context={runtimeContext} />);
    expect(screen.getByRole("img", { name: "Bar chart graphic" })).toBeTruthy();
    expect(screen.getByText("Pump")).toBeTruthy();
  });
});

describe("PieChart", () => {
  it("renders legend and handles bad quality", () => {
    render(<PieChart.Render props={PieChart.defaultProps} bindings={{ data: bound({ type: "string", value: '[{"label":"Run","value":5}]' }, "bad") }} context={runtimeContext} />);
    expect(screen.getByRole("img", { name: "Pie chart graphic" })).toBeTruthy();
    expectBadQuality(screen.getByLabelText("Pie chart"));
  });
});

describe("Card", () => {
  it("renders children", () => {
    render(<Card.Render props={Card.defaultProps} bindings={{}} context={designerContext}><span>Card child</span></Card.Render>);
    expect(screen.getByText("Card child")).toBeTruthy();
  });
});

describe("Spinner", () => {
  it("renders when loading and hides when false", () => {
    render(<Spinner.Render props={Spinner.defaultProps} bindings={{ loading: goodBool }} context={runtimeContext} />);
    expect(screen.getByRole("img", { name: "Loading spinner" })).toBeTruthy();
    cleanup();
    render(<Spinner.Render props={Spinner.defaultProps} bindings={{ loading: bound({ type: "bool", value: false }, "good") }} context={runtimeContext} />);
    expect(screen.getByLabelText("Spinner hidden")).toBeTruthy();
  });
});

describe("Divider", () => {
  it("renders label", () => {
    render(<Divider.Render props={{ ...Divider.defaultProps, label: "Section" }} bindings={{}} context={designerContext} />);
    expect(screen.getByText("Section")).toBeTruthy();
  });
});

describe("Stepper", () => {
  it("highlights current step from binding", () => {
    render(<Stepper.Render props={Stepper.defaultProps} bindings={{ currentStep: bound({ type: "string", value: "hold" }, "good") }} context={runtimeContext} />);
    expect(screen.getByTestId("step-hold").style.background).toBe("var(--primary-color, #1f4e79)");
  });
});

describe.each(["default", "material"])("%s process feedback", (pack) => {
  it.each(["Gauge", "ProgressBar", "Indicator"])(
    "distinguishes absent, expired and disconnected %s readings from a recovered zero",
    (kind) => {
      const definition = getComponentDefinition(kind, pack)!;
      const property = kind === "Indicator" ? "state" : "value";
      const display = (sample?: BoundValue) => (
        <definition.Render
          props={definition.defaultProps}
          bindings={{ [property]: sample }}
          context={runtimeContext}
        />
      );
      const { container, rerender } = render(display());
      const zero = bound({ type: "int", value: 0 }, "good");
      const check = (text: string, quality: string) => {
        expect(container.textContent).toBe(text);
        expect(container.querySelector("[data-quality]")?.getAttribute("data-quality")).toBe(quality);
        if (kind === "Indicator") {
          expect(screen.getByRole("status", { name: `Indicator ${text}` })).toBeTruthy();
        }
        if (quality !== "good") {
          expect(container.querySelector("line, [data-testid=progress-fill]")).toBeNull();
        }
      };
      check("UNAVAILABLE", "unavailable");
      const value = kind === "ProgressBar" ? "0%" : "0";
      rerender(display(zero));
      check(value, "good");
      for (const quality of ["stale", "bad", "uncertain"] as const) {
        rerender(display({ ...zero, quality }));
        check(quality.toUpperCase(), quality);
      }
      rerender(display(bound({ type: "string", value: "" }, "bad")));
      check("BAD", "bad");
      if (kind !== "Indicator") {
        rerender(display(goodString));
        check("UNAVAILABLE", "unavailable");
      }
      rerender(display(zero));
      check(value, "good");
    },
  );
});

describe("Gauge", () => {
  it("renders with default props and a bound value", () => {
    render(<Gauge.Render props={Gauge.defaultProps} bindings={{ value: goodNumber }} context={runtimeContext} />);
    expect(screen.getByRole("img", { name: "Gauge chart" })).toBeTruthy();
    expect(screen.getByText("12.3")).toBeTruthy();
  });

  it("renders the bad-quality visual", () => {
    render(<Gauge.Render props={Gauge.defaultProps} bindings={{ value: badNumber }} context={runtimeContext} />);
    expectBadQuality(screen.getByLabelText("Gauge"));
  });
});

describe("ProgressBar", () => {
  it("renders fill from bound value", () => {
    render(<ProgressBar.Render props={ProgressBar.defaultProps} bindings={{ value: goodNumber }} context={runtimeContext} />);
    expect(screen.getByTestId("progress-fill").style.width).toBe("12.345%");
  });

  it("renders bad quality", () => {
    render(<ProgressBar.Render props={ProgressBar.defaultProps} bindings={{ value: badNumber }} context={runtimeContext} />);
    expectBadQuality(screen.getByLabelText("Progress bar"));
  });
});

describe.each(["default", "material"])("%s operator edits", (pack) => {
  it.each(["NumericInput", "Slider", "Dropdown", "ToggleSwitch"])(
    "requires fresh feedback for bound %s and preserves write-only operation",
    (kind) => {
      const definition = getComponentDefinition(kind, pack)!;
      const onWriteTag = vi.fn();
      const field = (bindings: Record<string, BoundValue | undefined>, connected = true) => (
        <definition.Render
          props={{ ...definition.defaultProps, tagPath: "tank/setpoint" }}
          bindings={bindings}
          context={{ mode: "runtime", onWriteTag, connected }}
        />
      );
      const { container, rerender } = render(field({ value: undefined }));
      const control = container.querySelector<HTMLInputElement>("input, button, select")!;
      expect(control.disabled).toBe(true);
      const feedback = kind === "ToggleSwitch" ? goodBool : kind === "Dropdown" ? goodString : goodNumber;
      for (const quality of ["bad", "stale", "uncertain"] as const) {
        rerender(field({ value: { ...feedback, quality } }));
        expect(control.disabled).toBe(true);
      }
      if (kind !== "Dropdown") {
        rerender(field({ value: goodString }));
        expect(control.disabled).toBe(true);
      }
      rerender(field({ value: feedback }));
      expect(control.disabled).toBe(false);
      rerender(field({}, false));
      expect(control.disabled).toBe(true);
      rerender(field({}));
      expect(control.disabled).toBe(false);
      expect(onWriteTag).not.toHaveBeenCalled();
    },
  );

  function control(kind: "NumericInput" | "Slider", overrides: Record<string, unknown> = {}) {
    const definition = getComponentDefinition(kind, pack)!;
    const onWriteTag = vi.fn();
    const props = { ...definition.defaultProps, tagPath: "tank/level", ...overrides };
    const widget = (value: number) => (
      <definition.Render
        props={props}
        bindings={{ value: bound({ type: "int", value }, "good") }}
        context={{ mode: "runtime", onWriteTag }}
      />
    );
    const { rerender } = render(widget(10));
    const input = screen.getByRole<HTMLInputElement>(kind === "Slider" ? "slider" : "spinbutton");
    return { input, onWriteTag, publish: (value: number) => rerender(widget(value)) };
  }

  it.each(["Slider", "NumericInput"] as const)("exposes a configurable name on %s", (kind) => {
    const definition = getComponentDefinition(kind, pack)!;
    const role = kind === "Slider" ? "slider" : "spinbutton";
    const generic = kind === "Slider" ? "Slider input" : "Numeric input";
    const field = (accessibleLabel?: string) => (
      <definition.Render
        props={{ ...definition.defaultProps, accessibleLabel }}
        bindings={{}}
        context={runtimeContext}
      />
    );
    const { rerender } = render(field());
    expect(screen.getByRole(role, { name: generic })).toBeTruthy();
    rerender(field("Tank 3 setpoint"));
    expect(screen.getByRole(role, { name: "Tank 3 setpoint" })).toBeTruthy();
    expect(definition.propsSchema.accessibleLabel.type).toBe("string");
    expect(definition.defaultProps.accessibleLabel).toBe("");
  });

  it.each(["Slider", "NumericInput"] as const)("skips writes from %s without an explicit path", (kind) => {
    const definition = getComponentDefinition(kind, pack)!;
    const onWriteTag = vi.fn();
    for (const tagPath of [undefined, "", "  "]) {
      const { unmount } = render(
        <definition.Render
          props={{ ...definition.defaultProps, tagPath }}
          bindings={{}}
          context={{ mode: "runtime", onWriteTag }}
        />,
      );
      const input = screen.getByRole(kind === "Slider" ? "slider" : "spinbutton");
      fireEvent.change(input, { target: { value: "25" } });
      fireEvent.mouseUp(input);
      fireEvent.blur(input);
      unmount();
    }
    expect(onWriteTag).not.toHaveBeenCalled();
  });

  it.each(["ArrowRight", "ArrowDown", "Home", "End", "PageUp", "PageDown"])(
    "commits once on slider %s release, even if followed by blur",
    (key) => {
      const { input, onWriteTag, publish } = control("Slider");
      fireEvent.keyDown(input, { key });
      fireEvent.change(input, { target: { value: "25" } });
      publish(12);
      expect(onWriteTag).not.toHaveBeenCalled();
      fireEvent.keyUp(input, { key });
      expect(onWriteTag).toHaveBeenCalledExactlyOnceWith("tank/level", { type: "int", value: 25 });
      fireEvent.blur(input);
      expect(onWriteTag).toHaveBeenCalledTimes(1);
    },
  );

  it("commits a pending slider change on blur but ignores unrelated keys", () => {
    const { input, onWriteTag } = control("Slider");
    fireEvent.change(input, { target: { value: "25" } });
    fireEvent.keyUp(input, { key: "Shift" });
    expect(onWriteTag).not.toHaveBeenCalled();
    fireEvent.blur(input);
    expect(onWriteTag).toHaveBeenCalledExactlyOnceWith("tank/level", { type: "int", value: 25 });
  });

  it("only flushes unsent live slider values on release", () => {
    const clock = vi.spyOn(Date, "now").mockReturnValue(1000);
    try {
      const { input, onWriteTag } = control("Slider", { commitMode: "live" });
      fireEvent.change(input, { target: { value: "25" } });
      fireEvent.pointerUp(input);
      fireEvent.mouseUp(input);
      fireEvent.blur(input);
      expect(onWriteTag).toHaveBeenCalledExactlyOnceWith("tank/level", { type: "int", value: 25 });
      clock.mockReturnValue(1100);
      fireEvent.change(input, { target: { value: "30" } });
      fireEvent.change(input, { target: { value: "35" } });
      expect(onWriteTag).toHaveBeenCalledTimes(2);
      fireEvent.keyUp(input, { key: "ArrowUp" });
      fireEvent.blur(input);
      expect(onWriteTag).toHaveBeenCalledTimes(3);
      expect(onWriteTag).toHaveBeenLastCalledWith("tank/level", { type: "int", value: 35 });
    } finally {
      clock.mockRestore();
    }
  });

  it("cancels pending slider edits on lost feedback and never writes in Designer", () => {
    const definition = getComponentDefinition("Slider", pack)!;
    const onWriteTag = vi.fn();
    const field = (context: DesignerContext | RuntimeContext, value: BoundValue) => (
      <definition.Render
        props={{ ...definition.defaultProps, tagPath: "tank/level" }}
        bindings={{ value }}
        context={context}
      />
    );
    const runtime = { ...runtimeContext, onWriteTag };
    const { rerender } = render(field(runtime, goodNumber));
    const input = screen.getByRole<HTMLInputElement>("slider");
    fireEvent.change(input, { target: { value: "25" } });
    rerender(field(runtime, badNumber));
    expect(input.disabled).toBe(true);
    fireEvent.blur(input);
    rerender(field(runtime, goodNumber));
    fireEvent.keyUp(input, { key: "ArrowUp" });
    expect(onWriteTag).not.toHaveBeenCalled();
    fireEvent.change(input, { target: { value: "25" } });
    fireEvent.keyUp(input, { key: "ArrowUp" });
    expect(onWriteTag).toHaveBeenCalledExactlyOnceWith("tank/level", { type: "int", value: 25 });
    const designer = { ...designerContext, onWriteTag };
    rerender(field(designer, goodNumber));
    fireEvent.change(input, { target: { value: "30" } });
    fireEvent.keyUp(input, { key: "ArrowUp" });
    fireEvent.blur(input);
    expect(onWriteTag).toHaveBeenCalledTimes(1);
  });

  it("keeps a focused numeric draft and restores latest feedback after committing", () => {
    const { input, onWriteTag, publish } = control("NumericInput");
    fireEvent.focus(input);
    fireEvent.change(input, { target: { value: "75" } });
    publish(20);
    publish(30);
    expect(input.value).toBe("75");
    fireEvent.blur(input);
    expect(onWriteTag).toHaveBeenCalledExactlyOnceWith("tank/level", { type: "int", value: 75 });
    expect(input.value).toBe("30");
  });

  it("never sends a stale command on blur without an edit or after Enter", () => {
    const { input, onWriteTag, publish } = control("NumericInput");
    fireEvent.focus(input);
    publish(20);
    expect(input.value).toBe("10");
    fireEvent.blur(input);
    expect(input.value).toBe("20");
    expect(onWriteTag).not.toHaveBeenCalled();
    fireEvent.focus(input);
    fireEvent.change(input, { target: { value: "75" } });
    fireEvent.keyDown(input, { key: "Enter" });
    publish(40);
    fireEvent.blur(input);
    expect(onWriteTag).toHaveBeenCalledExactlyOnceWith("tank/level", { type: "int", value: 75 });
    expect(input.value).toBe("40");
  });

  it("holds a dragged thumb through updates and commits only once on release", () => {
    const { input, onWriteTag, publish } = control("Slider");
    fireEvent.pointerDown(input);
    fireEvent.change(input, { target: { value: "75" } });
    publish(20);
    publish(30);
    expect(input.value).toBe("75");
    expect(onWriteTag).not.toHaveBeenCalled();
    fireEvent.pointerUp(input);
    fireEvent.mouseUp(input);
    expect(onWriteTag).toHaveBeenCalledExactlyOnceWith("tank/level", { type: "int", value: 75 });
    expect(input.value).toBe("30");
    publish(40);
    expect(input.value).toBe("40");
  });

  it("cancels a drag without sending the abandoned value", () => {
    const { input, onWriteTag } = control("Slider");
    fireEvent.pointerDown(input);
    fireEvent.change(input, { target: { value: "75" } });
    fireEvent.pointerCancel(input);
    fireEvent.mouseUp(input);
    expect(onWriteTag).not.toHaveBeenCalled();
    expect(input.value).toBe("10");
  });
});

describe("Slider", () => {
  it("themes the default slider and numeric borders", () => {
    render(<div style={{ "--secondary-color": "#446688" } as React.CSSProperties}>
      <Slider.Render props={Slider.defaultProps} bindings={{}} context={runtimeContext} />
      <NumericInput.Render props={NumericInput.defaultProps} bindings={{}} context={runtimeContext} />
    </div>);
    expect(screen.getByRole("slider").parentElement?.style.border).toContain("var(--secondary-color");
    expect(screen.getByRole("spinbutton").style.border).toContain("var(--secondary-color");
  });

  it("writes on release in runtime mode", async () => {
    const onWriteTag = vi.fn();
    render(<Slider.Render props={{ ...Slider.defaultProps, tagPath: "tank/speed" }} bindings={{}} context={{ mode: "runtime", onWriteTag }} />);
    const input = screen.getByLabelText("Slider input");
    fireEvent.change(input, { target: { value: "75" } });
    fireEvent.mouseUp(input);
    expect(onWriteTag).toHaveBeenCalledWith("tank/speed", { type: "int", value: 75 });
  });

  it("does not write in designer mode", async () => {
    const user = userEvent.setup();
    const onWriteTag = vi.fn();
    render(<Slider.Render props={Slider.defaultProps} bindings={{}} context={designerContext} />);
    await user.type(screen.getByLabelText("Slider input"), "75");
    expect(onWriteTag).not.toHaveBeenCalled();
  });
});

describe("Dropdown", () => {
  it("writes selected option in runtime mode", async () => {
    const user = userEvent.setup();
    const onWriteTag = vi.fn();
    render(<Dropdown.Render props={{ ...Dropdown.defaultProps, tagPath: "pump/mode" }} bindings={{}} context={{ mode: "runtime", onWriteTag }} />);
    await user.selectOptions(screen.getByLabelText("Dropdown"), "string:manual");
    expect(onWriteTag).toHaveBeenCalledWith("pump/mode", { type: "string", value: "manual" });
  });

  it("renders bad quality", () => {
    render(<Dropdown.Render props={Dropdown.defaultProps} bindings={{ value: badString }} context={runtimeContext} />);
    expectBadQuality(screen.getByLabelText("Dropdown"));
  });
});

describe("ToggleSwitch", () => {
  it("writes inverse boolean in runtime mode", async () => {
    const user = userEvent.setup();
    const onWriteTag = vi.fn();
    render(<ToggleSwitch.Render props={{ ...ToggleSwitch.defaultProps, tagPath: "pump/run" }} bindings={{ value: goodBool }} context={{ mode: "runtime", onWriteTag }} />);
    await user.click(screen.getByLabelText("Toggle switch"));
    expect(onWriteTag).toHaveBeenCalledWith("pump/run", { type: "bool", value: false });
  });

  it("does not write in designer mode", async () => {
    const user = userEvent.setup();
    const onWriteTag = vi.fn();
    render(<ToggleSwitch.Render props={ToggleSwitch.defaultProps} bindings={{}} context={designerContext} />);
    await user.click(screen.getByLabelText("Toggle switch"));
    expect(onWriteTag).not.toHaveBeenCalled();
  });
});

describe("Button", () => {
  it("writes configured value to bound target", async () => {
    const user = userEvent.setup();
    const onWriteTag = vi.fn();
    render(
      <Button.Render
        props={{ ...Button.defaultProps, writeValue: { type: "int", value: 7 } }}
        bindings={{ target: bound({ type: "string", value: "pump/start" }, "good") }}
        context={{ mode: "runtime", onWriteTag }}
      />,
    );
    await user.click(screen.getByLabelText("Button"));
    expect(onWriteTag).toHaveBeenCalledWith("pump/start", { type: "int", value: 7 });
  });

  it("does not write in designer mode", async () => {
    const user = userEvent.setup();
    const onWriteTag = vi.fn();
    render(<Button.Render props={{ ...Button.defaultProps, target: "pump/start" }} bindings={{}} context={designerContext} />);
    await user.click(screen.getByLabelText("Button"));
    expect(onWriteTag).not.toHaveBeenCalled();
  });
});

describe("MultiState", () => {
  it("renders matching state label", () => {
    render(<MultiState.Render props={MultiState.defaultProps} bindings={{ value: bound({ type: "string", value: "stop" }, "good") }} context={runtimeContext} />);
    expect(screen.getByText("Stopped")).toBeTruthy();
  });

  it("renders bad quality", () => {
    render(<MultiState.Render props={MultiState.defaultProps} bindings={{ value: badString }} context={runtimeContext} />);
    expectBadQuality(screen.getByLabelText("MultiState"));
  });
});

describe("AlarmBanner", () => {
  it("subscribes and counts active alarm bands", async () => {
    let callback: ((event: any) => void) | undefined;
    const onSubscribeAlarms = vi.fn((_options, next) => {
      callback = next;
      return vi.fn();
    });
    render(
      <AlarmBanner.Render
        props={{ ...AlarmBanner.defaultProps, showZero: true }}
        bindings={{}}
        context={{ mode: "runtime", onWriteTag: vi.fn(), projectId: "phase1-demo", onSubscribeAlarms }}
      />,
    );
    callback?.(alarmEvent({ alarm_id: "a1", priority: 2, state: "active" }));
    callback?.(alarmEvent({ alarm_id: "a2", priority: 3, state: "acked" }));
    expect(onSubscribeAlarms).toHaveBeenCalled();
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "critical alarms" }).textContent).toContain("1"),
    );
    expect(screen.getByRole("button", { name: "warning alarms" }).textContent).toContain("1");
  });
});

describe("Label", () => {
  it("renders with default props", () => {
    render(<Label.Render props={Label.defaultProps} bindings={{}} context={designerContext} />);
    expect(screen.getByText("Label")).toBeTruthy();
  });

  it("renders with a bound good value", () => {
    render(
      <Label.Render
        props={Label.defaultProps}
        bindings={{ text: goodString }}
        context={runtimeContext}
      />,
    );
    expect(screen.getByText("Bound")).toBeTruthy();
  });

  it("renders the bad-quality visual when bound to bad quality", () => {
    render(
      <Label.Render
        props={Label.defaultProps}
        bindings={{ text: badString }}
        context={runtimeContext}
      />,
    );
    expectBadQuality(screen.getByLabelText("Label"));
  });

  it("renders correctly when the binding is missing", () => {
    render(
      <Label.Render
        props={{ ...Label.defaultProps, text: "Fallback" }}
        bindings={{ text: undefined }}
        context={runtimeContext}
      />,
    );
    expect(screen.getByText("Fallback")).toBeTruthy();
  });
});

describe("ValueDisplay", () => {
  it("renders with default props", () => {
    render(
      <ValueDisplay.Render
        props={ValueDisplay.defaultProps}
        bindings={{}}
        context={designerContext}
      />,
    );
    expect(screen.getByText("--")).toBeTruthy();
  });

  it("renders with a bound good value", () => {
    render(
      <ValueDisplay.Render
        props={{ ...ValueDisplay.defaultProps, decimals: 1, unit: "psi" }}
        bindings={{ value: goodNumber }}
        context={runtimeContext}
      />,
    );
    expect(screen.getByText("12.3")).toBeTruthy();
    expect(screen.getByText("psi")).toBeTruthy();
  });

  it("renders the bad-quality visual when bound to bad quality", () => {
    render(
      <ValueDisplay.Render
        props={ValueDisplay.defaultProps}
        bindings={{ value: badNumber }}
        context={runtimeContext}
      />,
    );
    expectBadQuality(screen.getByLabelText("Value display"));
  });

  it("renders a static value when no binding is configured", () => {
    render(
      <ValueDisplay.Render
        props={{ ...ValueDisplay.defaultProps, value: { type: "int", value: 7 } }}
        bindings={{}}
        context={runtimeContext}
      />,
    );
    expect(screen.getByText("7.00")).toBeTruthy();
  });
});

describe("NumericInput", () => {
  it("cancels a dirty input when feedback drops and waits for a good reading", () => {
    const onWriteTag = vi.fn();
    const field = (value: BoundValue | undefined, connected = true) => (
      <NumericInput.Render
        props={{ ...NumericInput.defaultProps, tagPath: "tank/setpoint" }}
        bindings={{ value }}
        context={{ mode: "runtime", onWriteTag, connected }}
      />
    );
    const { rerender } = render(field(goodNumber));
    const input = screen.getByLabelText("Numeric input") as HTMLInputElement;
    fireEvent.focus(input);
    fireEvent.change(input, { target: { value: "90" } });
    rerender(field(goodNumber, false));
    expect(input.disabled).toBe(true);
    rerender(field(badNumber));
    expect(input.disabled).toBe(true);
    rerender(field(undefined));
    expect(input.disabled).toBe(true);
    rerender(field(goodNumber));
    expect(input.disabled).toBe(false);
    expect(input.value).toBe("12.345");
    fireEvent.blur(input);
    expect(onWriteTag).not.toHaveBeenCalled();
  });

  it("renders with default props", () => {
    render(
      <NumericInput.Render
        props={NumericInput.defaultProps}
        bindings={{}}
        context={designerContext}
      />,
    );
    expect((screen.getByLabelText("Numeric input") as HTMLInputElement).value).toBe("0");
  });

  it("renders with a bound good value", () => {
    render(
      <NumericInput.Render
        props={NumericInput.defaultProps}
        bindings={{ value: goodNumber }}
        context={runtimeContext}
      />,
    );
    expect((screen.getByLabelText("Numeric input") as HTMLInputElement).value).toBe("12.345");
  });

  it("renders the bad-quality visual when bound to bad quality", () => {
    render(
      <NumericInput.Render
        props={NumericInput.defaultProps}
        bindings={{ value: badNumber }}
        context={runtimeContext}
      />,
    );
    expectBadQuality(screen.getByLabelText("Numeric input"));
  });

  it("renders correctly when the binding is missing", () => {
    render(
      <NumericInput.Render
        props={{ ...NumericInput.defaultProps, value: 42 }}
        bindings={{ value: undefined }}
        context={runtimeContext}
      />,
    );
    expect((screen.getByLabelText("Numeric input") as HTMLInputElement).value).toBe("42");
  });

  it("typing a value and pressing Enter writes to the runtime context", async () => {
    const user = userEvent.setup();
    const onWriteTag = vi.fn();
    render(
      <NumericInput.Render
        props={{ ...NumericInput.defaultProps, tagPath: "tank/level" }}
        bindings={{}}
        context={{ mode: "runtime", onWriteTag }}
      />,
    );

    const input = screen.getByLabelText("Numeric input");
    await user.clear(input);
    await user.type(input, "123.5{Enter}");

    expect(onWriteTag).toHaveBeenCalledWith("tank/level", {
      type: "real",
      value: 123.5,
    });
  });
});

describe("Indicator", () => {
  it("renders with default props", () => {
    render(
      <Indicator.Render
        props={Indicator.defaultProps}
        bindings={{}}
        context={designerContext}
      />,
    );
    expect(screen.getByRole("status", { name: "Indicator false" })).toBeTruthy();
  });

  it("renders with a bound good value", () => {
    render(
      <Indicator.Render
        props={Indicator.defaultProps}
        bindings={{ state: goodBool }}
        context={runtimeContext}
      />,
    );
    expect(screen.getByRole("status", { name: "Indicator true" })).toBeTruthy();
  });

  it("renders the bad-quality visual when bound to bad quality", () => {
    render(
      <Indicator.Render
        props={Indicator.defaultProps}
        bindings={{ state: badBool }}
        context={runtimeContext}
      />,
    );
    expectBadQuality(screen.getByRole("status", { name: "Indicator BAD" }));
    expect(screen.getByText("BAD")).toBeTruthy();
  });

  it("renders a configured static state without a binding", () => {
    render(
      <Indicator.Render
        props={{ ...Indicator.defaultProps, state: "RUN", mapping: { RUN: "#2563eb" } }}
        bindings={{}}
        context={runtimeContext}
      />,
    );
    expect(screen.getByText("RUN")).toBeTruthy();
  });
});

describe("Image", () => {
  it("renders with default props", () => {
    render(<Image.Render props={Image.defaultProps} bindings={{}} context={designerContext} />);
    expect(screen.getByText("No image")).toBeTruthy();
  });

  it("renders with a bound good value", () => {
    render(
      <Image.Render
        props={{ ...Image.defaultProps, alt: "Pump" }}
        bindings={{ src: goodString }}
        context={runtimeContext}
      />,
    );
    expect((screen.getByAltText("Pump") as HTMLImageElement).src).toContain("Bound");
  });

  it("renders the bad-quality visual when bound to bad quality", () => {
    render(
      <Image.Render
        props={Image.defaultProps}
        bindings={{ src: badString }}
        context={runtimeContext}
      />,
    );
    expectBadQuality(screen.getByLabelText("Image"));
  });

  it("renders correctly when the binding is missing", () => {
    render(
      <Image.Render
        props={{ ...Image.defaultProps, src: "/asset.png", alt: "Asset" }}
        bindings={{ src: undefined }}
        context={runtimeContext}
      />,
    );
    expect(screen.getByAltText("Asset")).toBeTruthy();
  });
});

describe("Container", () => {
  it("renders with default props", () => {
    render(
      <Container.Render props={Container.defaultProps} bindings={{}} context={designerContext} />,
    );
    expect(screen.getByLabelText("Container")).toBeTruthy();
  });

  it("renders with an empty bindings map", () => {
    render(
      <Container.Render
        props={{ ...Container.defaultProps, direction: "row" }}
        bindings={{}}
        context={runtimeContext}
      >
        <span>Child</span>
      </Container.Render>,
    );
    expect(screen.getByText("Child")).toBeTruthy();
  });

  it("renders without a bad-quality visual because it has no bindable props", () => {
    render(
      <Container.Render props={Container.defaultProps} bindings={{}} context={runtimeContext} />,
    );
    expect(screen.getByLabelText("Container").style.border).toContain("dashed");
  });

  it("renders correctly when a binding key is missing entirely", () => {
    render(
      <Container.Render
        props={{ ...Container.defaultProps, background: "#f5f7fa" }}
        bindings={{ missing: undefined }}
        context={runtimeContext}
      />,
    );
    expect(screen.getByLabelText("Container")).toBeTruthy();
  });
});

function bound(value: TagValue, quality: BoundValue["quality"]): BoundValue {
  return {
    value,
    quality,
    ts: 1_714_000_000_000,
  };
}

function alarmEvent(overrides: Partial<AlarmEvent>): AlarmEvent {
  return {
    kind: "alarm.event",
    alarm_id: "alarm",
    label: "Alarm",
    priority: 2,
    state: "active",
    tag_path: "rockwell-1/Pressure",
    value: { type: "real", value: 100 },
    quality: "good",
    activated_at_ms: 1,
    transitioned_at_ms: 1,
    message: "Alarm",
    ...overrides,
  };
}

function expectBadQuality(element: HTMLElement) {
  expect(element.style.border).toContain("var(--error, #d64545)");
}

describe("Machine controls", () => {
  it("leads a compact command with the unknown outcome and retains independent actual state", () => {
    const command = componentRegistry.MachineCommand;
    const interrupted: MachineAction = { request: vi.fn(), requestId: "original",
      result: "timeout", detail: "gateway_interrupted" };
    render(<command.Render props={command.defaultProps}
      bindings={{ permitted: goodBool, actual: bound({ type: "bool", value: false }, "good") }}
      context={{ ...runtimeContext, connected: true, machineActions: new Map([["machine.start", interrupted]]) }} />);
    const button = screen.getByRole("button", { name: "Start" });
    expect(button.querySelector(".ow-command-status")?.textContent).toMatch(/^Outcome unknown/);
    expect(button.getAttribute("aria-description")).toContain("Gateway interrupted");
    expect(button.title).toContain("original");
    expect(button.getAttribute("aria-pressed")).toBe("false");
  });

  it.each(["own", "watched"])("explains an interrupted %s setpoint independently of feedback", (source) => {
    const command = componentRegistry.MachineCommand;
    const request = vi.fn();
    const action: MachineAction = source === "own" ? {
      request, result: "timeout", detail: "gateway_interrupted", requestId: "original",
      requested: 25, unit: "rpm", setpoint: { min: 0, max: 50, scale: 2, offset: 10, unit: "rpm" },
    } : {
      request, unavailable: "Read only", observed: { kind: "command.status", action: "pump.speed",
        request_id: "original", outcome: "timeout", reason: "gateway_interrupted", requested: 25, unit: "rpm" },
    };
    render(<command.Render props={{ ...command.defaultProps, action: "pump.speed" }}
      bindings={{ permitted: goodBool, actual: bound({ type: "real", value: 40 }, "good") }}
      context={{ ...runtimeContext, connected: true, machineActions: new Map([["pump.speed", action]]) }} />);
    const status = screen.getByRole("status");
    expect(status.textContent).toContain("Outcome unknown · Check actual state · Gateway interrupted");
    expect(status.textContent).toContain("original");
    expect(screen.getByText(source === "own" ? "Actual 15 rpm" : "Actual 40 raw")).toBeTruthy();
    expect(screen.getByText(/Requested 25 rpm/)).toBeTruthy();
    expect(screen.queryByText(/accepted/i)).toBeNull();
    expect(request).not.toHaveBeenCalled();
  });

  it("keeps a local decision and the latest watched station decision visible together", () => {
    const observed = { kind: "command.status", action: "machine.stop", request_id: "remote",
      outcome: "rejected", reason: "not_permitted" } as const;
    render(<ControlStatus connected actions={new Map<string, MachineAction>([
      ["machine.start", { request: vi.fn(), requestId: "own", result: "accepted" }],
      ["machine.stop", { request: vi.fn(), observed }],
    ])} />);
    const status = screen.getByRole("status");
    expect(status.textContent).toContain("own");
    expect(status.textContent).toContain("remote");
    expect(status.textContent).toContain("not permitted");
  });

  it("confirms an engineering value and shows feedback separately from the accepted request", () => {
    const command = componentRegistry.MachineCommand;
    const request = vi.fn();
    const write = vi.fn();
    const setpoint = { unit: "rpm", min: 1, max: 100, scale: 2, offset: 10 };
    const display = (state: Partial<MachineAction> = {}, actual = bound({ type: "real", value: 40 }, "good")) => (
      <command.Render
        props={{ ...command.defaultProps, label: "Speed", action: "pump.speed" }}
        bindings={{ actual, permitted: goodBool }}
        context={{ mode: "runtime", connected: true, onWriteTag: write,
          machineActions: new Map([["pump.speed", { request, setpoint, offerId: "one", ...state }]]) }}
      />
    );
    const { rerender } = render(display());
    expect(screen.getByText("Actual 15 rpm")).toBeTruthy();
    const input = screen.getByRole("spinbutton", { name: /Speed/ });
    const review = screen.getByRole<HTMLButtonElement>("button", { name: /Review/ });
    for (const value of ["", "101", "0"]) {
      fireEvent.change(input, { target: { value } });
      expect(review.disabled).toBe(true);
    }
    fireEvent.change(input, { target: { value: "23.5" } });
    fireEvent.click(review);
    expect(request).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /Confirm 23.5 rpm/ }));
    expect(request).toHaveBeenCalledExactlyOnceWith(23.5, true);
    expect(write).not.toHaveBeenCalled();
    rerender(display({ offerId: "two", result: "accepted", requested: 23.5, accepted: 23.5, requestId: "one" }));
    expect(screen.getByText("Actual 15 rpm")).toBeTruthy();
    expect(screen.getByText(/Requested 23.5 rpm/)).toBeTruthy();
    expect(screen.getByText(/Accepted 23.5 rpm/)).toBeTruthy();
    rerender(display({}, badNumber));
    expect(screen.getByRole<HTMLInputElement>("spinbutton").disabled).toBe(true);
    expect(screen.queryByText("Actual 15 rpm")).toBeNull();
    expect(screen.queryByRole("button", { name: /Confirm/ })).toBeNull();
  });

  it("shows a watched decision and raw feedback without presenting a Viewer with an input", () => {
    const command = componentRegistry.MachineCommand;
    const request = vi.fn();
    const observed = { kind: "command.status", action: "pump.speed", request_id: "station-2",
      outcome: "accepted", reason: "sent", requested: 25, accepted: 25, unit: "rpm" } as const;
    render(<command.Render props={{ ...command.defaultProps, action: observed.action }}
      bindings={{ permitted: goodBool, actual: bound({ type: "real", value: 48 }, "good") }}
      context={{ ...runtimeContext, connected: true, machineActions: new Map([
        [observed.action, { request, observed, unavailable: "Read only" }],
      ]) }} />);
    expect(screen.getByText(/station-2/)).toBeTruthy();
    expect(screen.getByText(/Actual 48 raw/)).toBeTruthy();
    expect(screen.queryByRole("spinbutton")).toBeNull();
    expect(request).not.toHaveBeenCalled();
  });

  it.each(["start", "stop"] as const)("keeps the %s icon decorative", (appearance) => {
    const command = componentRegistry.MachineCommand;
    render(<command.Render
      props={{ ...command.defaultProps, appearance, label: appearance }}
      context={{ mode: "runtime", onWriteTag: vi.fn() }}
      bindings={{}}
    />);
    const button = screen.getByRole("button", { name: appearance });
    expect(button.querySelector('svg[aria-hidden="true"]')).toBeTruthy();
    expect(button.textContent).toContain(appearance);
  });

  it("keeps action results independent from feedback and refuses unsafe requests", () => {
    const command = componentRegistry.MachineCommand;
    const request = vi.fn();
    const write = vi.fn();
    const display = (
      actual: BoundValue | undefined,
      permitted: BoundValue | undefined,
      connected: boolean,
      result?: "pending" | "accepted" | "rejected" | "timeout",
      unavailable?: string,
    ) => (
      <command.Render
        props={command.defaultProps}
        bindings={{ actual, permitted }}
        context={{
          mode: "runtime",
          connected,
          onWriteTag: write,
          machineActions: new Map([
            ["machine.start", { request, unavailable, result }],
          ]),
        }}
      />
    );
    const { rerender } = render(display(goodBool, goodBool, false));
    const button = screen.getByRole("button", {
      name: "Start",
    }) as HTMLButtonElement;
    const status = button.querySelector(".ow-command-status");
    expect(status?.textContent).toBe("Connection unavailable");
    for (const blocked of [
      display(goodBool, goodBool, false),
      display(goodBool, undefined, true),
      display(undefined, goodBool, true),
      display(badBool, goodBool, true),
      display(goodBool, badBool, true),
      display(goodBool, goodString, true),
      display(goodBool, goodBool, true, "pending"),
      display(goodBool, goodBool, true, undefined, "Operator role required"),
    ]) {
      rerender(blocked);
      expect(button.querySelector(".ow-command-status")).toBe(status);
      expect(button.disabled).toBe(true);
      button.click();
    }
    expect(request).not.toHaveBeenCalled();
    const stopped = bound({ type: "bool", value: false }, "good");
    rerender(display(stopped, goodBool, true));
    expect(status?.textContent).toBe("");
    rerender(display(stopped, stopped, true, "timeout"));
    expect(status?.textContent).toContain("Check actual state");
    expect(button.getAttribute("aria-description")).toContain("Check actual state");
    expect(button.title).toContain("Start conditions unmet");
    for (const result of ["accepted", "rejected", "timeout"] as const) {
      rerender(display(stopped, goodBool, true, result));
      expect(button.querySelector(".ow-command-status")).toBe(status);
      expect(button.textContent).toContain(result);
      expect(button.getAttribute("aria-pressed")).toBe("false");
    }
    button.click();
    expect(request).toHaveBeenCalledTimes(1);
    expect(write).not.toHaveBeenCalled();
  });

  it("distinguishes live station states by name and icon including unavailable feedback", () => {
    const header = (state: string) => (
      <StationHeader title="Line 1" state={state} alarms="0" />
    );
    const { container, rerender } = render(header("Running"));
    const icons = new Set<string>();
    for (const [value, state, label] of [
      ["Running", "running", "Production running"],
      ["Stopped", "stopped", "Production stopped"],
      ["Faulted", "alarm", "Production fault"],
      ["Idle", "idle", "Idle"],
      ["Manual", "manual", "Manual"],
      ["—", "unknown", "Unavailable"],
    ]) {
      rerender(header(value));
      expect(screen.getByText(label)).toBeTruthy();
      expect(container.querySelector(".station-band")?.getAttribute("data-state")).toBe(state);
      const path = container.querySelector(".station-state path")?.getAttribute("d");
      if (path) icons.add(path);
    }
    expect(icons.size).toBe(6);
    expect(stationIcons["Manual tools"]).toBeTruthy();
  });

  it("locks the station to Compact without a density control or browser overrides", () => {
    const layout = componentRegistry.MachineLayout;
    const key = "openwebhmi.density.test-station";
    const original = location.href;
    try {
      localStorage.setItem(key, "distance");
      history.replaceState({}, "", "?density=comfortable");
      const { container } = render(
        <layout.Render
          props={layout.defaultProps}
          context={{ ...runtimeContext, projectId: "test-station", connected: true }}
          bindings={{}}
        >
          <button type="button">Stop</button>
          <span>First page</span>
        </layout.Render>,
      );
      const frame = container.querySelector<HTMLElement>(".machine-frame");
      expect(frame?.dataset.density).toBe("compact");
      expect(frame?.style.getPropertyValue("--station-railWidth")).toBe("96px");
      expect(frame?.style.getPropertyValue("--station-commandHeight")).toBe("76px");
      expect(frame?.style.getPropertyValue("--station-navHeight")).toBe("64px");
      expect(screen.queryByLabelText("Station density")).toBeNull();
      expect(layout.propsSchema).not.toHaveProperty("density");
    } finally {
      history.replaceState({}, "", original);
      localStorage.removeItem(key);
    }
  });

  it("preserves fault instructions and the command slot during keyboard navigation", async () => {
    const user = userEvent.setup();
    const onMachinePageChange = vi.fn();
    const layout = componentRegistry.MachineLayout;
    const display = (status: BoundValue) => (
      <layout.Render
        props={layout.defaultProps}
        context={{ ...runtimeContext, connected: true, onMachinePageChange }}
        bindings={{ status, message: goodString }}
      >
        <button type="button">Reset</button>
        <span>First page</span>
        <span>Drive detail</span>
      </layout.Render>
    );
    const { rerender } = render(
      display(bound({ type: "string", value: "Faulted" }, "good")),
    );
    const reset = screen.getByRole("button", { name: "Reset" });
    expect(screen.getByText("Operating state")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Diagnostics" }).querySelector("svg")).toBeTruthy();
    screen.getByRole("button", { name: "Diagnostics" }).focus();
    await user.keyboard("{Enter}");
    expect(screen.getByText("Drive detail")).toBeTruthy();
    expect(onMachinePageChange).toHaveBeenCalledWith(1);
    expect(screen.getByRole("button", { name: "Reset" })).toBe(reset);
    expect(screen.getByRole("status").textContent).toBe("Bound");
    expect(screen.getByText("Faulted")).toBeTruthy();
    rerender(display(badString));
    expect(screen.queryByText("Faulted")).toBeNull();
    expect(screen.getAllByText("Data unavailable").length).toBeGreaterThan(0);
  });
});

it("counts only good Boolean permissives and clears chip states offline", () => {
  const list = componentRegistry.PermissiveList;
  const display = (connected: boolean) => (
    <list.Render
      props={{
        title: "Permissives",
        tagPaths: ["yes", "no", "unknown", "missing", "wrong"],
        labels: ["Ready", "Clear"],
      }}
      bindings={{}}
      context={{
        ...runtimeContext,
        connected,
        liveValues: {
          yes: goodBool,
          no: bound({ type: "bool", value: false }, "good"),
          unknown: bound({ type: "bool", value: true }, "stale"),
          wrong: goodNumber,
        },
      }}
    />
  );
  const { rerender } = render(display(true));
  expect(screen.getByText("Permissives · 1 / 5 met")).toBeTruthy();
  expect(screen.getByText("Blocked")).toBeTruthy();
  expect(screen.getAllByText("Unavailable")).toHaveLength(3);
  rerender(display(false));
  expect(screen.getAllByText("Unavailable")).toHaveLength(5);
});

describe("industrial controls", () => {
  const {
    MachineStatusBar,
    OperatorMessage,
    KpiCard,
    ResultIndicator,
    DeviceCard,
    ModeSelector,
    MachineCommand,
  } = componentRegistry;
  const message = (value: string) => bound({ type: "string", value }, "good");
  const off = bound({ type: "bool", value: false }, "good");

  it("shows VFD frequency without enabling passive controls or trusting stale speed", () => {
    const display = (hz: BoundValue | undefined, simulation: boolean) => (
      <DeviceCard.Render
        props={{ ...DeviceCard.defaultProps, label: "Feed drive", simulationTag: "HMI_feed_Running" }}
        context={{ ...runtimeContext, simulation, connected: true }}
        bindings={{ healthy: off, hz }}>
        <MachineCommand.Render context={runtimeContext}
          props={{ ...MachineCommand.defaultProps, label: "Run drive" }} bindings={{}} />
      </DeviceCard.Render>
    );
    const zero = bound({ type: "real", value: 0 }, "good");
    const { rerender } = render(display(zero, false));
    const frequency = () => screen.getByLabelText("Feed drive frequency").textContent;
    expect(frequency()).toBe("0 Hz");
    expect(screen.queryByText("Run drive")).toBeNull();
    rerender(display(zero, true));
    fireEvent.click(screen.getByText("Feed drive"));
    expect(screen.getByText("Run drive")).toBeTruthy();
    for (const feedback of [undefined, bound({ type: "real", value: 60 }, "stale"), off]) {
      rerender(display(feedback, true));
      expect(frequency()).toBe("Unavailable");
      expect(screen.queryByText("Run drive")).toBeNull();
    }
  });

  it("shows faceplate controls only in connected simulations with good feedback", () => {
    const display=(simulation:boolean,connected:boolean,healthy?:BoundValue)=>(
      <DeviceCard.Render props={{...DeviceCard.defaultProps,simulationTag:"HMI_feed_Running"}}
        context={{...runtimeContext,simulation,connected}} bindings={{healthy}}>
        <MachineCommand.Render context={{...runtimeContext,simulation,connected}}
          props={{...MachineCommand.defaultProps,label:"Run motor"}} bindings={{}}/>
      </DeviceCard.Render>
    );
    const {rerender}=render(display(true,true,off));
    fireEvent.click(screen.getByText("Device"));
    expect(screen.getByText("HMI_feed_Running")).toBeTruthy();
    expect(screen.getByText("Run motor")).toBeTruthy();
    rerender(display(true,false,off));
    expect(screen.queryByText("Run motor")).toBeNull();
    rerender(display(true,true,bound({type:"bool",value:true},"bad")));
    expect(screen.queryByText("Run motor")).toBeNull();
    rerender(display(false,true,off));
    expect(screen.queryByText("Run motor")).toBeNull();
  });

  it("prioritizes an alarm until its source explicitly clears", () => {
    const display = (alarm?: BoundValue) => (
      <OperatorMessage.Render
        props={{}}
        context={runtimeContext}
        bindings={{ message: goodString, alarm }}
      />
    );
    const { rerender } = render(display(message("Clear jam")));
    expect(screen.getByRole("alert").textContent).toBe("Clear jam");
    for (const alarm of [
      undefined,
      badString,
      goodBool,
      { ...goodString, quality: "stale" as const },
    ]) {
      rerender(display(alarm));
      expect(screen.getByRole("status").textContent).toBe(
        "Alarm status unavailable",
      );
    }
    rerender(display(message("")));
    expect(screen.getByRole("status").textContent).toBe("Bound");
  });

  it("suppresses misleading states when quality, type or connectivity is lost", () => {
    const display = (
      connected: boolean,
      quality: BoundValue["quality"],
      invalid = false,
    ) => {
      const context = { ...runtimeContext, connected };
      const value = (input: BoundValue) => ({
        ...(invalid ? off : input),
        quality,
      });
      return (
        <>
          <MachineStatusBar.Render
            props={{}}
            context={context}
            bindings={{
              state: value(message("Running")),
              mode: value(message("Auto")),
              alarms: value(bound({ type: "real", value: 0 }, "good")),
            }}
          />
          <DeviceCard.Render
            props={DeviceCard.defaultProps}
            context={context}
            bindings={{ healthy: invalid ? goodString : value(goodBool) }}
          />
          <KpiCard.Render
            props={{ ...KpiCard.defaultProps, decimals: 2, unit: "%" }}
            context={context}
            bindings={{ value: value(goodNumber) }}
          />
          <ResultIndicator.Render
            props={ResultIndicator.defaultProps}
            context={context}
            bindings={{
              part: value(goodString),
              value: value(message("Pass")),
            }}
          />
        </>
      );
    };
    const { container, rerender } = render(display(true, "good"));
    for (const label of [
      "Running",
      "Mode · Auto",
      "Alarms · 0",
      "Online",
      "12.35%",
      "Pass",
    ])
      expect(container.textContent).toContain(label);
    for (const tree of [
      display(false, "good"),
      display(true, "bad"),
      display(true, "uncertain"),
      display(true, "stale"),
      display(true, "good", true),
    ]) {
      rerender(tree);
      expect(container.textContent?.match(/Unavailable/g)).toHaveLength(6);
      expect(container.querySelector('[data-tone="good"]')).toBeNull();
    }
  });

  it("ties inspection results to a valid part when configured", () => {
    const display = (result: string, part?: BoundValue) => (
      <ResultIndicator.Render
        context={runtimeContext}
        props={ResultIndicator.defaultProps}
        bindings={{ value: message(result), part }}
      />
    );
    const { rerender } = render(display("Pass"));
    expect(screen.getByText("Unavailable")).toBeTruthy();
    for (const [result, tone] of [
      ["Pending", "neutral"],
      ["Fail", "fault"],
      ["Reject", "fault"],
      ["Pass", "good"],
    ]) {
      rerender(display(result, goodString));
      expect(screen.getByText(result).getAttribute("data-tone")).toBe(tone);
    }
    rerender(display("Unknown", goodString));
    expect(screen.getByText("Unavailable")).toBeTruthy();
  });

  it("requires one actual mode and blocks group requests while pending", () => {
    const request = vi.fn();
    const onWriteTag = vi.fn();
    const display = (
      auto: BoundValue,
      manual?: BoundValue,
      pending = false,
    ) => {
      const context: RuntimeContext = {
        mode: "runtime",
        connected: true,
        onWriteTag,
        machineActions: new Map([
          [
            "Auto",
            { request, result: pending ? ("pending" as const) : undefined },
          ],
          ["Manual", { request }],
        ]),
      };
      return (
        <ModeSelector.Render
          props={ModeSelector.defaultProps}
          context={context}
          bindings={{}}
        >
          <MachineCommand.Render
            props={{
              ...MachineCommand.defaultProps,
              label: "Auto",
              action: "Auto",
            }}
            context={context}
            bindings={{ actual: auto, permitted: goodBool }}
          />
          <MachineCommand.Render
            props={{
              ...MachineCommand.defaultProps,
              label: "Manual",
              action: "Manual",
            }}
            context={context}
            bindings={{ actual: manual, permitted: goodBool }}
          />
        </ModeSelector.Render>
      );
    };
    const { rerender } = render(display(goodBool, off));
    const button = (name: string) =>
      screen.getByRole("button", { name }) as HTMLButtonElement;
    expect(button("Auto").disabled).toBe(true);
    fireEvent.click(button("Manual"));
    expect(button("Auto").getAttribute("aria-pressed")).toBe("true");
    for (const state of [
      display(goodBool, off, true),
      display(goodBool, goodBool),
      display(off, off),
      display(goodBool),
      display(goodBool, badBool),
    ]) {
      rerender(state);
      for (const name of ["Auto", "Manual"]) {
        expect(button(name).disabled).toBe(true);
        fireEvent.click(button(name));
      }
    }
    expect(request).toHaveBeenCalledTimes(1);
    expect(onWriteTag).not.toHaveBeenCalled();
  });
});

describe("machine operations", () => {
  afterEach(() => {
    vi.useRealTimers();
  });
  const {
    CommandBar,
    MachineCommand,
    OperatorSession,
    IoMonitor,
    CameraViewer,
    InspectionTable,
  } = componentRegistry;
  const context: RuntimeContext = { ...runtimeContext, connected: true };
  const text = (value: string) => bound({ type: "string", value }, "good");

  it("preserves command permissions and rejects unrelated controls", () => {
    const request = vi.fn();
    const display = (permitted: BoundValue) => (
      <CommandBar.Render
        props={CommandBar.defaultProps}
        context={context}
        bindings={{}}
      >
        <MachineCommand.Render
          props={MachineCommand.defaultProps}
          bindings={{ actual: goodBool, permitted }}
          context={{
            ...context,
            machineActions: new Map([["machine.start", { request }]]),
          }}
        />
      </CommandBar.Render>
    );
    const { rerender } = render(display(badBool));
    fireEvent.click(screen.getByRole("button"));
    expect(request).not.toHaveBeenCalled();
    rerender(display(goodBool));
    fireEvent.click(screen.getByRole("button"));
    expect(request).toHaveBeenCalledTimes(1);
    rerender(
      <CommandBar.Render
        props={CommandBar.defaultProps}
        context={context}
        bindings={{}}
      >
        <button>Write</button>
      </CommandBar.Render>,
    );
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("uses only host identity and hides it when disconnected", () => {
    const display = (runtime: RuntimeContext) => (
      <OperatorSession.Render
        props={{ ...OperatorSession.defaultProps, name: "Forged" }}
        context={runtime}
        bindings={{ name: goodString }}
      />
    );
    const { rerender } = render(display(context));
    expect(screen.getByText("Session unavailable")).toBeTruthy();
    const operatorSession = { name: "Taylor", roles: ["Operator"] };
    rerender(display({ ...context, operatorSession }));
    expect(screen.getByText("Taylor · Operator")).toBeTruthy();
    rerender(display({ ...context, operatorSession, connected: false }));
    expect(screen.queryByText(/Taylor/)).toBeNull();
  });

  it("shows channel age and quality without exposing stale readings or write controls", () => {
    vi.useFakeTimers();
    const display = (connected: boolean) => (
      <IoMonitor.Render
        props={{
          title: "Signals",
          tagPaths: ["input", "output", "spare"],
          labels: ["Guard"],
        }}
        bindings={{}}
        context={{
          ...context,
          connected,
          liveValues: {
            input: { ...goodBool, ts: Date.now() - 5000 },
            output: { ...goodString, quality: "stale" },
          },
        }}
      />
    );
    const { rerender } = render(display(true));
    expect(screen.getByText("Guard").closest("tr")?.textContent).toContain(
      "truegood5 s",
    );
    expect(screen.getByText("stale")).toBeTruthy();
    expect(screen.getByText("missing")).toBeTruthy();
    expect(screen.queryByText("Bound")).toBeNull();
    expect(screen.queryByRole("button")).toBeNull();
    rerender(display(false));
    expect(screen.getAllByText("offline")).toHaveLength(3);
    expect(screen.queryByText("true")).toBeNull();
  });

  it("hides mismatched, unverified and disconnected camera images", () => {
    const frame = {
      part: "P1",
      capturedAt: Date.now(),
      image: <span>Snapshot</span>,
      result: "Pass",
    };
    const cameras = new Map([["inspection", { frame }]]);
    const display = (part?: BoundValue, connected = true) => (
      <CameraViewer.Render
        props={CameraViewer.defaultProps}
        bindings={{ part }}
        context={{ ...context, connected, cameras }}
      />
    );
    const { rerender } = render(display(text("P1")));
    expect(screen.getByText("Snapshot")).toBeTruthy();
    rerender(display(text("P2")));
    expect(screen.getByText("Part mismatch")).toBeTruthy();
    for (const next of [
      display(),
      display(badString),
      display(text("P1"), false),
    ]) {
      rerender(next);
      expect(screen.queryByText("Snapshot")).toBeNull();
      expect(screen.queryByText(/Device result/)).toBeNull();
    }
  });

  it("filters repeat part IDs without merging observations or counting pending as failed", () => {
    const records = ["Pass", "Pending", "Fail"].map((result) => ({
      time: "12:00",
      part: "AX",
      model: "R4",
      mode: "Auto",
      result,
    }));
    const display = (rows?: BoundValue) => (
      <InspectionTable.Render
        props={InspectionTable.defaultProps}
        bindings={{ rows }}
        context={context}
      />
    );
    const { rerender } = render(display(text(JSON.stringify(records))));
    expect(
      screen.getByText("3 records · 1 passed · 1 failed · 1 pending"),
    ).toBeTruthy();
    expect(screen.getAllByText("AX")).toHaveLength(3);
    fireEvent.change(screen.getByLabelText("Find part"), {
      target: { value: "other" },
    });
    expect(screen.getByText("No data")).toBeTruthy();
    for (const rows of [
      badString,
      undefined,
      text("["),
      text("[{}]"),
      goodBool,
    ]) {
      rerender(display(rows));
      expect(screen.getByText("Inspection records unavailable")).toBeTruthy();
    }
  });
});

it("requires independent live feedback for the inspection line", () => {
  const line = componentRegistry.InspectionConveyor;
  const display = (vision?: BoundValue, connected = true) => (
    <line.Render
      context={{ ...runtimeContext, connected }}
      props={{}}
      bindings={{
        vision,
        running: goodBool,
        outfeedClear: bound({ type: "bool", value: false }, "good"),
      }}
    />
  );
  const { rerender } = render(display(goodBool));
  expect(screen.queryByRole("img")).toBeNull();
  expect(screen.getByText("Running")).toBeTruthy();
  expect(screen.getByText("Blocked")).toBeTruthy();
  expect(screen.getByText("Online")).toBeTruthy();
  for (const next of [
    display(),
    display(goodBool, false),
    display(goodNumber),
    display(badBool),
  ]) {
    rerender(next);
    expect(screen.queryByRole("img")).toBeNull();
    expect(screen.getByRole("status").textContent).toContain("unavailable");
  }
});
