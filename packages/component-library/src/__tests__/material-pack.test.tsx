/* @vitest-environment jsdom */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { getComponentDefinition } from "../registry";
import type { DesignerContext } from "../types";

const designerContext: DesignerContext = {
  mode: "designer",
  isSelected: false,
};

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe.each(["default", "material"])("%s operator controls", (pack) => {
  it.each([
    ["Button", "button", "Button"],
    ["Dropdown", "combobox", "Dropdown"],
    ["ToggleSwitch", "switch", "Toggle switch"],
  ])("exposes an editable accessible name for %s", (kind, role, fallback) => {
    const definition = getComponentDefinition(kind, pack)!;
    const control = (accessibleLabel?: string) => (
      <definition.Render
        props={{ ...definition.defaultProps, accessibleLabel }}
        context={designerContext}
        bindings={{}}
      />
    );
    const { rerender } = render(control("Pump 4 mode"));
    expect(screen.getByRole(role, { name: "Pump 4 mode" })).toBeTruthy();
    expect(definition.propsSchema.accessibleLabel.type).toBe("string");
    expect(definition.defaultProps.accessibleLabel).toBe("");
    for (const label of [undefined, "  "]) {
      rerender(control(label));
      expect(screen.getByRole(role, { name: fallback })).toBeTruthy();
    }
  });

  it("announces switch feedback and waits for the feedback change after a write", () => {
    const definition = getComponentDefinition("ToggleSwitch", pack)!;
    const onWriteTag = vi.fn();
    const toggle = (value: boolean) => (
      <definition.Render
        props={{ ...definition.defaultProps, tagPath: "pump/run" }}
        bindings={{ value: { value: { type: "bool", value }, quality: "good", ts: 0 } }}
        context={{ mode: "runtime", onWriteTag }}
      />
    );
    const { rerender } = render(toggle(true));
    const control = screen.getByRole("switch", { checked: true });
    expect(control.tagName).toBe("BUTTON");
    expect(control.style.background).toContain("var(--primary-color");
    fireEvent.click(control);
    expect(onWriteTag).toHaveBeenCalledExactlyOnceWith("pump/run", { type: "bool", value: false });
    expect(control.getAttribute("aria-checked")).toBe("true");
    rerender(toggle(false));
    expect(screen.getByRole("switch", { checked: false })).toBe(control);
  });

  it.each(["Button", "Dropdown", "ToggleSwitch"])(
    "skips %s writes without a target and respects explicit targets",
    (kind) => {
      const definition = getComponentDefinition(kind, pack)!;
      const onWriteTag = vi.fn();
      const control = (path?: string) => (
        <definition.Render
          props={{ ...definition.defaultProps, [kind === "Button" ? "target" : "tagPath"]: path }}
          context={{ mode: "runtime", onWriteTag }}
          bindings={{}}
        />
      );
      const { container, rerender } = render(control());
      const interact = () => {
        if (kind === "Dropdown") {
          fireEvent.change(screen.getByRole("combobox"), { target: { value: "string:manual" } });
        } else {
          fireEvent.click(container.querySelector("button")!);
        }
      };
      for (const path of [undefined, "", "  "]) {
        rerender(control(path));
        interact();
      }
      expect(onWriteTag).not.toHaveBeenCalled();
      rerender(control("pump/command"));
      interact();
      expect(onWriteTag).toHaveBeenCalledExactlyOnceWith(
        "pump/command",
        kind === "Dropdown" ? { type: "string", value: "manual" } : { type: "bool", value: true },
      );
    },
  );
});

describe("material pack", () => {
  const materialKinds = [
    "Button",
    "ToggleSwitch",
    "NumericInput",
    "Slider",
    "Card",
    "Dropdown",
    "Gauge",
    "Modal",
  ];

  it("renders the demo widgets with Material DOM classes", () => {
    for (const kind of materialKinds) {
      const definition = getComponentDefinition(kind, "material");
      expect(definition).toBeTruthy();
      const RenderComponent = definition!.Render;
      const { container, unmount } = render(
        <RenderComponent
          props={definition!.defaultProps}
          bindings={{}}
          context={designerContext}
        />,
      );
      expect(container.querySelector("[class^='mdc-'], .mdc-card, .mdc-dialog")).toBeTruthy();
      unmount();
    }
  });

  it("falls back to default once per missing material widget type", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const first = getComponentDefinition("Label", "material");
    const second = getComponentDefinition("Label", "material");

    expect(first?.kind).toBe("Label");
    expect(second?.kind).toBe("Label");
    expect(warn).toHaveBeenCalledTimes(1);
    expect(warn).toHaveBeenCalledWith(
      "material pack: Label rendered with default style; not in pack",
    );
  });

  it("keeps prop API parity with the default pack", () => {
    for (const kind of materialKinds) {
      const material = getComponentDefinition(kind, "material");
      const fallback = getComponentDefinition(kind);
      expect(material?.propsSchema).toEqual(fallback?.propsSchema);
      expect(material?.bindableProps).toEqual(fallback?.bindableProps);
      expect(material?.defaultProps).toEqual(fallback?.defaultProps);
    }
  });

  it("can render fallback content", () => {
    const label = getComponentDefinition("Label", "material");
    const RenderComponent = label!.Render;
    render(<RenderComponent props={label!.defaultProps} bindings={{}} context={designerContext} />);
    expect(screen.getByLabelText("Label")).toBeTruthy();
  });
});
