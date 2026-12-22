import { projectPalettes } from "@openwebhmi/component-library";
import {
  render,
  screen,
  cleanup,
  fireEvent,
  act,
} from "@testing-library/react";
import { afterEach, it, expect, vi } from "vitest";
import { Cell } from "./Cell";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});
it("uses the OpenWebHMI station header and icon controls by default", () => {
  render(<Cell />);
  expect(screen.getByText("Operating state")).toBeTruthy();
  expect(screen.getByText("Current job")).toBeTruthy();
  expect(screen.getByTitle("Local date and time")).toBeTruthy();
  for (const name of [
    "Manual",
    "Auto",
    "Start",
    "Stop",
    "Single cycle",
    "Reset",
  ]) {
    const button = screen.getByRole("button", { name });
    expect(button.querySelector("svg")).toBeTruthy();
    expect(button.textContent).toBe(name);
  }
  fireEvent.click(screen.getByRole("button", { name: "View alarms · 0" }));
  expect(screen.getByRole("region", { name: "Alarms" })).toBeTruthy();
});

it("records alarm transitions across cycles without confusing acknowledgement with reset", () => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-12-22T10:00:00Z"));
  render(<Cell />);
  const press = (name: string) =>
    fireEvent.click(screen.getByRole("button", { name }));
  press("Alarms");
  expect(screen.getByText("No alarm events this session.")).toBeTruthy();
  press("Simulate jam");
  const history = screen.getByRole("table", { name: "Alarm history" });
  const events = () =>
    Array.from(
      history.querySelectorAll("tbody th"),
      (cell) => cell.textContent,
    );
  expect(events()).toEqual(["Activated"]);
  expect(history.querySelector("time")?.dateTime).toBe(
    "2026-12-22T10:00:00.000Z",
  );
  act(() => vi.advanceTimersByTime(1000));
  press("Acknowledge");
  expect(history.querySelector("time")?.dateTime).toBe(
    "2026-12-22T10:00:01.000Z",
  );
  expect(history.textContent).toContain("Demo operator");
  expect(
    screen.getByRole("button", { name: "Reset" }).hasAttribute("disabled"),
  ).toBe(true);
  expect(
    screen.getByRole("button", { name: "Start" }).hasAttribute("disabled"),
  ).toBe(true);
  press("Clear jam");
  press("Reset");
  expect(events()).toEqual([
    "Reset",
    "Cause cleared",
    "Acknowledged",
    "Activated",
  ]);
  press("Start");
  press("Overview");
  act(() => vi.advanceTimersByTime(4000));
  press("Alarms");
  press("Simulate jam");
  expect(
    screen
      .getByRole("button", { name: "Acknowledge" })
      .hasAttribute("disabled"),
  ).toBe(false);
  const reopened = screen.getByRole("table", { name: "Alarm history" });
  expect(reopened.querySelectorAll("tbody tr")).toHaveLength(5);
  expect(reopened.textContent).toContain("AC-1285");
  expect(reopened.textContent).toContain("AC-1284");
  press("Log out");
  press("Sign in as Viewer");
  expect(
    screen
      .getByRole("button", { name: "Acknowledge" })
      .hasAttribute("disabled"),
  ).toBe(true);
  expect(
    screen.getByRole("table", { name: "Alarm history" }).textContent,
  ).toContain("Demo operator");
});

it("runs isolated cycles, blocks starts on a fault and requires explicit restart", () => {
  vi.useFakeTimers();
  const socket = vi.fn();
  vi.stubGlobal("WebSocket", socket);
  render(<Cell />);
  const press = (name: string) =>
    fireEvent.click(screen.getByRole("button", { name }));
  const advance = () => act(() => vi.advanceTimersByTime(4000));
  const total = () => screen.getByLabelText("Inspected").textContent;
  expect(total()).toBe("1284");
  advance();
  expect(total()).toBe("1285");
  press("Simulate jam");
  advance();
  expect(total()).toBe("1285");
  expect(
    (screen.getByRole("button", { name: "Start" }) as HTMLButtonElement)
      .disabled,
  ).toBe(true);
  press("Clear jam");
  press("Reset");
  advance();
  expect(total()).toBe("1285");
  press("Manual");
  press("Single cycle");
  expect(total()).toBe("1286");
  press("History");
  expect(screen.getByText("AC-1286")).toBeTruthy();
  press("Auto");
  press("Start");
  advance();
  expect(screen.getByText("AC-1287")).toBeTruthy();
  expect(socket).not.toHaveBeenCalled();
});

it("shows a latched fault across pages and keeps counters aligned at rejection", () => {
  vi.useFakeTimers();
  render(<Cell />);
  act(() => vi.advanceTimersByTime(41 * 4000));
  expect(
    ["Inspected", "Accepted", "Rejected", "First-pass yield"].map(
      (label) => screen.getByLabelText(label).textContent,
    ),
  ).toEqual(["1325", "1300", "25", "98.1%"]);
  expect(screen.getByText("Reject")).toBeTruthy();
  const press = (name: RegExp) =>
    fireEvent.click(screen.getByRole("button", { name }));
  press(/Simulate jam/);
  expect(screen.getByRole("alert").textContent).toContain("Outfeed blocked");
  press(/Outfeed Blocked/);
  expect(screen.getByText("Start conditions · 2 / 3 met")).toBeTruthy();
  press(/Alarms/);
  expect(screen.getByText(/A01/)).toBeTruthy();
  press(/Clear jam/);
  press(/Diagnostics/);
  expect(screen.getByText("Fault latch").closest("tr")?.textContent).toContain(
    "true",
  );
  expect(screen.getByText("Start conditions · 2 / 3 met")).toBeTruthy();
  press(/Reset/);
  expect(
    screen.getByText("Start permitted").closest("tr")?.textContent,
  ).toContain("true");
  expect(screen.getByText("Start conditions · 3 / 3 met")).toBeTruthy();
});

it("runs the JSON layout and preserves commands across page changes", () => {
  vi.useFakeTimers();
  window.history.replaceState(null, "", "?screen=layout");
  try {
    render(<Cell />);
    expect(
      screen.getByRole("combobox", { name: "Project theme" }),
    ).toBeTruthy();
    expect(screen.queryByText("Gateway connected")).toBeNull();
    expect(screen.getAllByText("Offline simulation")).toHaveLength(2);
    const stop = screen.getByRole("button", { name: "Stop" });
    fireEvent.click(stop);
    expect(screen.getByText("Stopped")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Quality" }));
    expect(screen.getByText("First-pass yield")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Stop" })).toBe(stop);
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    act(() => vi.advanceTimersByTime(4000));
    fireEvent.click(screen.getByRole("button", { name: "Overview" }));
    expect(screen.getByText("1285")).toBeTruthy();
    expect(screen.getAllByText("AC-1285")).toHaveLength(2);
    fireEvent.click(stop);
    fireEvent.click(screen.getByRole("button", { name: "Manual" }));
    fireEvent.click(screen.getByRole("button", { name: "Single cycle" }));
    expect(screen.getByLabelText("Inspected").textContent).toBe("1286");
  } finally {
    window.history.replaceState(null, "", "/");
  }
});

it("expires paused camera frames and refreshes the same part without cycling", () => {
  vi.useFakeTimers();
  render(<Cell />);
  const press = (name: string) =>
    fireEvent.click(screen.getByRole("button", { name }));
  expect(screen.getByText("Simulated · Demo operator · Operator")).toBeTruthy();
  press("Stop");
  press("Camera");
  expect(screen.getByRole("img", { name: /AC-1284/ })).toBeTruthy();
  act(() => vi.advanceTimersByTime(15000));
  expect(screen.getByText("Stale frame")).toBeTruthy();
  press("Refresh");
  expect(screen.getByRole("img", { name: /AC-1284/ })).toBeTruthy();
  press("History");
  fireEvent.change(screen.getByLabelText("Filter result"), {
    target: { value: "Reject" },
  });
  expect(screen.getByText("AC-1272")).toBeTruthy();
  expect(screen.queryByText("AC-1284")).toBeNull();
});

it("keeps public configuration simulation-only", () => {
  const socket = vi.fn();
  vi.stubGlobal("WebSocket", socket);
  render(<Cell />);
  fireEvent.click(screen.getByRole("button", { name: "Configuration" }));
  expect(screen.getByText(/rust-ethernet-ip 1.2.1/)).toBeTruthy();
  expect(
    screen.queryByRole("link", { name: "Open gateway monitor" }),
  ).toBeNull();
  expect(screen.queryByLabelText("Controller IPv4")).toBeNull();
  expect(socket).not.toHaveBeenCalled();
});

it("validates the local target and requires confirmation after every edit", () => {
  const socket = vi.fn();
  vi.stubGlobal("WebSocket", socket);
  render(<Cell local />);
  fireEvent.click(screen.getByRole("button", { name: "Configuration" }));
  const change = (label: string, value: string) =>
    fireEvent.change(screen.getByLabelText(label), { target: { value } });
  const approve = () => fireEvent.click(screen.getByRole("checkbox"));
  const monitor = () =>
    screen.queryByRole("link", { name: "Open gateway monitor" });
  expect(monitor()).toBeNull();
  change("Controller IPv4", "999.0.0.1");
  expect(screen.getByRole("alert").textContent).toContain("IPv4");
  approve();
  expect(monitor()).toBeNull();
  change("Controller IPv4", "192.0.2.100");
  change("Project ID", "line-test");
  approve();
  expect(monitor()?.getAttribute("href")).toBe(
    "/?project=line-test&view=machine&cellMonitor=1",
  );
  change("Backplane slot", "1");
  expect(monitor()).toBeNull();
  change("running · BOOL", "Fault");
  expect(screen.getByRole("alert")).toBeTruthy();
  expect(
    (
      screen.getByRole("button", {
        name: "Download profile",
      }) as HTMLButtonElement
    ).disabled,
  ).toBe(true);
  expect(socket).not.toHaveBeenCalled();
});

it("tracks recent quality separately from shift totals and resets scrolling on navigation", () => {
  vi.useFakeTimers();
  render(<Cell />);
  const quality = () => screen.getByRole("region", { name: "Recent quality" });
  expect(quality().textContent).toContain("97.1%");
  expect(quality().textContent).toContain("AC-1272");
  expect(quality().textContent).toContain("12 consecutive passes");
  act(() => vi.advanceTimersByTime(23 * 4000));
  expect(quality().textContent).toContain("100.0%");
  expect(quality().textContent).toContain("35 consecutive passes");
  expect(quality().textContent).not.toContain("AC-1272");
  act(() => vi.advanceTimersByTime(18 * 4000));
  expect(quality().textContent).toContain("AC-1325");
  expect(quality().textContent).toContain("0 consecutive passes");
  screen.getByRole("region", { name: "Overview" }).scrollTop = 100;
  fireEvent.click(screen.getByRole("button", { name: "History" }));
  expect(screen.getByRole("region", { name: "History" }).scrollTop).toBe(0);
});

it("previews every catalog theme without clearing a jam or changing screens", () => {
  render(<Cell />);
  expect(
    screen
      .getByRole("link", { name: "Back to OpenWebHMI" })
      .getAttribute("href"),
  ).toBe("/");
  fireEvent.click(screen.getByRole("button", { name: "Simulate jam" }));
  fireEvent.click(screen.getByRole("button", { name: "History" }));
  const menu = screen.getByRole("combobox", {
    name: "Project theme",
  }) as HTMLSelectElement;
  expect(menu.value).toBe("OpenWebHMI");
  expect(Array.from(menu.options, (option) => option.value)).toEqual(
    Object.keys(projectPalettes),
  );
  for (const [name, theme] of Object.entries(projectPalettes)) {
    fireEvent.change(menu, { target: { value: name } });
    for (const mode of ["light", "dark"] as const) {
      fireEvent.change(screen.getByLabelText("Theme mode"), {
        target: { value: mode },
      });
      const scope = screen
        .getByText("AC-1284")
        .closest<HTMLElement>("[data-project-theme]");
      expect(scope?.dataset.projectTheme).toBe(name);
      expect(scope?.dataset.theme).toBe(mode);
      expect(scope?.style.getPropertyValue("--surface")).toBe(
        theme[mode].surface,
      );
    }
  }
  expect(screen.getByRole("button", { name: "Clear jam" })).toBeTruthy();
});

it("changes the inspection workspace and keeps live data while switching styles", () => {
  vi.useFakeTimers();
  render(<Cell />);
  const choose = (value: string) =>
    fireEvent.change(screen.getByLabelText("Project theme"), {
      target: { value },
    });
  choose("Process");
  expect(screen.getByLabelText("Inspection line schematic")).toBeTruthy();
  act(() => vi.advanceTimersByTime(4000));
  expect(screen.getByLabelText("Inspected").textContent).toBe("1285");
  fireEvent.click(screen.getByRole("button", { name: "Simulate jam" }));
  expect(screen.getByText("Blocked")).toBeTruthy();
  choose("Tide");
  expect(screen.getByLabelText("Shift yield dial")).toBeTruthy();
  choose("Cobalt");
  expect(screen.getByText("Vision station")).toBeTruthy();
  expect(screen.getAllByText("AC-1285").length).toBeGreaterThan(0);
  choose("OpenWebHMI");
  expect(screen.getByLabelText("Inspected").textContent).toBe("1285");
  expect(screen.getByRole("button", { name: "Clear jam" })).toBeTruthy();
});

it("keeps the simulated state across the catalog workspaces and their shortcuts", () => {
  vi.useFakeTimers();
  render(<Cell />);
  const choose = (value: string) =>
    fireEvent.change(screen.getByLabelText("Project theme"), {
      target: { value },
    });
  choose("Sky");
  expect(
    screen.getByRole("img", { name: "Rotor inspection drawing" }),
  ).toBeTruthy();
  act(() => vi.advanceTimersByTime(4000));
  choose("Harbor");
  expect(
    screen.getByRole("img", { name: "Inspection cell equipment model" }),
  ).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Simulate jam" }));
  fireEvent.click(screen.getByRole("button", { name: "Schematic" }));
  expect(screen.getByLabelText("Inspection line schematic")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Perspective" }));
  expect(screen.getByText(/03 · Blocked/)).toBeTruthy();
  choose("Lime");
  fireEvent.click(screen.getByRole("button", { name: /Outfeed Blocked/ }));
  expect(screen.getByText("Outfeed · Blocked")).toBeTruthy();
  expect(screen.getByText("Output by group")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "View active alarm" }));
  expect(screen.getByText("A01 · Outfeed obstruction")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Overview" }));
  choose("Cobalt");
  expect(screen.getByText("AC-1285")).toBeTruthy();
  fireEvent.click(
    screen.getByRole("button", { name: "Open inspection camera" }),
  );
  expect(screen.getByRole("img", { name: /AC-1285/ })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Clear jam" })).toBeTruthy();
});

it("requests full screen for the whole demo without restarting the cell", () => {
  vi.useFakeTimers();
  Object.defineProperty(document, "fullscreenEnabled", {
    value: true,
    configurable: true,
  });
  try {
    render(<Cell />);
    const main = screen.getByRole("main");
    const request = vi.fn().mockResolvedValue(undefined);
    main.requestFullscreen = request;
    fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    fireEvent.click(screen.getByRole("button", { name: "Full screen" }));
    expect(request).toHaveBeenCalledOnce();
    expect(
      screen.getByRole("button", { name: "Start" }).hasAttribute("disabled"),
    ).toBe(false);
  } finally {
    Reflect.deleteProperty(document, "fullscreenEnabled");
  }
});

it("downloads an offline Designer starter for every theme and appearance", () => {
  vi.useFakeTimers();
  render(<Cell />);
  for (const palette of Object.keys(projectPalettes)) {
    fireEvent.change(screen.getByLabelText("Project theme"), {
      target: { value: palette },
    });
    for (const mode of ["light", "dark"]) {
      fireEvent.change(screen.getByLabelText("Theme mode"), {
        target: { value: mode },
      });
      const link = screen.getByRole("link", {
        name: "Download Designer starter",
      }) as HTMLAnchorElement;
      expect(link.download).toBe(
        palette.toLowerCase() + "-" + mode + ".profile.json",
      );
      expect(
        JSON.parse(decodeURIComponent(link.href.split(",")[1])),
      ).toMatchObject({
        palette,
        paletteMode: mode,
        width: 1920,
        controller: "Offline",
        template: "Machine HMI",
      });
    }
  }
});

it("separates Manual tools navigation from mode and keeps simulated moves interlocked", () => {
  vi.useFakeTimers();
  const socket = vi.fn();
  vi.stubGlobal("WebSocket", socket);
  render(<Cell />);
  const button = (name: string) =>
    screen.getByRole("button", { name }) as HTMLButtonElement;
  const press = (name: string) => fireEvent.click(button(name));
  press("Manual tools");
  expect(button("Close clamp").disabled).toBe(true);
  expect(button("Stop").disabled).toBe(false);
  press("Stop");
  expect(button("Close clamp").disabled).toBe(true);
  press("Manual");
  press("Close clamp");
  press("Index servo");
  press("Move to pick");
  press("Trigger inspection");
  expect(screen.getByText("Inspection passed")).toBeTruthy();
  expect(button("Open clamp").disabled).toBe(false);
  press("History");
  press("Manual tools");
  expect(button("Home servo").disabled).toBe(false);
  expect(button("Return robot").disabled).toBe(false);
  act(() => vi.advanceTimersByTime(2000));
  expect(screen.queryByText("Inspection passed")).toBeNull();
  press("Simulate jam");
  expect(button("Close clamp").disabled).toBe(true);
  press("Clear jam");
  expect(button("Index servo").disabled).toBe(true);
  press("Reset");
  press("Move to pick");
  press("Single cycle");
  expect(button("Move to pick").disabled).toBe(false);
  press("Auto");
  expect(button("Trigger inspection").disabled).toBe(true);
  press("Overview");
  expect(screen.getByLabelText("Inspected").textContent).toBe("1285");
  expect(socket).not.toHaveBeenCalled();
});

it("counts only this session's cycles, exports results and enforces the preview role", () => {
  vi.useFakeTimers();
  render(<Cell />);
  const press = (name: string) =>
    fireEvent.click(screen.getByRole("button", { name }));
  press("Performance");
  act(() => vi.advanceTimersByTime(8000));
  press("Stop");
  act(() => vi.advanceTimersByTime(8000));
  expect(screen.getByLabelText("Availability").textContent).toContain("50.0%");
  expect(
    screen.getByLabelText("Overall equipment effectiveness").textContent,
  ).toContain("50.0%");
  press("Manual");
  press("Single cycle");
  const csv = decodeURIComponent(
    screen.getByRole("link", { name: "Download CSV" }).getAttribute("href")!,
  );
  expect(csv).toContain("AC-1287");
  expect(csv).not.toContain("AC-1284");
  expect(csv).toContain("Manual");
  const print = vi.fn();
  vi.stubGlobal("print", print);
  press("Print / Save PDF");
  expect(print).toHaveBeenCalledOnce();
  press("Log out");
  press("Sign in as Viewer");
  expect(
    (screen.getByRole("button", { name: "Single cycle" }) as HTMLButtonElement)
      .disabled,
  ).toBe(true);
  press("Manual tools");
  expect(
    (screen.getByRole("button", { name: "Close clamp" }) as HTMLButtonElement)
      .disabled,
  ).toBe(true);
  press("Log out");
  press("Sign in as Operator");
  press("Close clamp");
  expect(screen.getByText("Closed")).toBeTruthy();
});

it("offers the demo ZIP on the hosted simulation only", () => {
  const previous = location.href;
  try {
    history.replaceState({}, "", "/play/");
    render(<Cell />);
    expect(
      screen
        .getByRole("link", { name: "Download offline demo ZIP" })
        .getAttribute("href"),
    ).toBe("/OpenWebHMI-demo.zip");
    cleanup();
    history.replaceState({}, "", "/index.html");
    render(<Cell />);
    expect(
      screen.queryByRole("link", { name: "Download offline demo ZIP" }),
    ).toBeNull();
  } finally {
    history.replaceState({}, "", previous);
  }
});
