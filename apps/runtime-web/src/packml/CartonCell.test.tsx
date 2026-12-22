import {
  render,
  screen,
  cleanup,
  fireEvent,
  act,
} from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { Preview, CartonCell } from "./CartonCell";
import { GatewayClient, type TagUpdate } from "../gatewayClient";
import { GatewayCell } from "./GatewayCell";
import { initial, decode, step } from "./model";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it("holds a stroke, routes by the latched seal and counts only on discharge", () => {
  const held = step(step(initial, "Hold"), "tick");
  expect(held.state).toBe(11);
  expect(step(held, "tick").phase).toBe(initial.phase);
  let running = step(step(held, "Unhold"), "tick");
  running = step(running, "Missing seal");
  for (let i = 0; i < 150 && running.inspection === 0; i++)
    running = step(running, "tick");
  expect(running.inspection).toBe(2);
  expect(running.rejected).toBe(initial.rejected);
  running = step(running, "Restore seal");
  for (let i = 0; i < 100; i++) running = step(running, "tick");
  expect(running.state).toBe(17);
  expect(running.sortY).toBe(-120);
  expect(running.rejected).toBe(initial.rejected + 1);
  expect(running.accepted).toBe(initial.accepted);
  let next = step(step(running, "Reset"), "tick");
  next = step(next, "Start");
  for (let i = 0; i < 200; i++) next = step(next, "tick");
  expect(next.accepted).toBe(initial.accepted + 1);
  expect(next.sortY).toBe(120);
});

it("rehearses air recovery offline without a socket or automatic restart", () => {
  vi.useFakeTimers();
  const socket = vi.fn();
  vi.stubGlobal("WebSocket", socket);
  render(<Preview />);
  const press = (name: string) =>
    fireEvent.click(screen.getByRole("button", { name }));
  const tick = () => act(() => vi.advanceTimersByTime(200));
  expect(
    screen.getByRole("link", { name: "Back to OpenWebHMI" }).getAttribute("href"),
  ).toBe("/");
  press("Sequence");
  press("Drop air");
  tick();
  press("View alarms · 1");
  expect(screen.getByText(/F01/)).toBeTruthy();
  press("Restore air");
  press("Clear");
  tick();
  press("Reset");
  tick();
  expect(
    (screen.getByRole("button", { name: "Start" }) as HTMLButtonElement)
      .disabled,
  ).toBe(false);
  expect(socket).not.toHaveBeenCalled();
});

it("requires a complete supported ADS frame and keeps connected screens read-only", () => {
  expect(decode({ ...initial, signature: 51003, continuous: 0 })).toBeTruthy();
  expect(decode({ ...initial, signature: 51003, continuous: 1 })).toBeNull();
  expect(decode({ ...initial, signature: 51003 })).toBeNull();
  expect(decode({ ...initial, signature: 0 })).toBeNull();
  expect(decode({ ...initial, feed: undefined })).toBeNull();
  expect(decode({ ...initial, station: 6 })).toBeNull();
  const props = { source: "ADS · Viewer", logout: vi.fn() };
  const view = render(<CartonCell {...props} frame={initial} />);
  expect(screen.queryByRole("button", { name: "Drop air" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Start" })).toBeNull();
  view.rerender(<CartonCell {...props} frame={null} />);
  expect(screen.getByText(/Waiting for valid/)).toBeTruthy();
  expect(screen.queryByText("Blank feed")).toBeNull();
});

it("hides stale ADS readings, frozen heartbeats and unsupported continuous mode", async () => {
  vi.useFakeTimers();
  const callbacks = new Map<string, (reading: TagUpdate) => void>();
  const prototype = GatewayClient.prototype;
  vi.spyOn(prototype, "login").mockResolvedValue({
    kind: "auth.result",
    session_token: "local",
    user_id: "viewer",
    roles: ["Viewer"],
    error: null,
  });
  vi.spyOn(prototype, "connect").mockImplementation(() => {});
  vi.spyOn(prototype, "openView").mockImplementation(
    (project, view, callback) => {
      expect([project, view]).toEqual(["packml-ads", "overview"]);
      callback({
        kind: "view.definition",
        project_id: project,
        view_id: view,
        version: 1,
        view: {
          id: view,
          title: "Test",
          schema_version: 1,
          root: {
            id: "root",
            kind: "Container",
            props: {},
            bindings: [],
            children: [],
          },
        },
      });
      return () => {};
    },
  );
  vi.spyOn(prototype, "subscribe").mockImplementation((path, callback) => {
    callbacks.set(path, callback);
    return () => callbacks.delete(path);
  });
  render(<GatewayCell url="ws://localhost" />);
  await act(async () => {
    fireEvent.submit(screen.getByLabelText("Password").closest("form")!);
  });
  function emit(
    key: string,
    value: number,
    quality: TagUpdate["quality"] = "good",
  ) {
    callbacks.get("cell/" + key)!({
      quality,
      value: { type: "int", value },
      ts: Date.now(),
    });
  }
  function publish(ms = 100) {
    act(() => vi.advanceTimersByTime(ms));
  }
  for (const [key, value] of Object.entries(initial)) emit(key, value);
  publish();
  expect(screen.getByText("Cartons sorted")).toBeTruthy();
  expect(callbacks.has("cell/continuous")).toBe(false);
  act(() => emit("feed", 100, "stale"));
  expect(screen.queryByText("Cartons sorted")).toBeNull();
  emit("feed", 180);
  emit("signature", 51003);
  publish();
  expect(screen.queryByText("Cartons sorted")).toBeNull();
  emit("continuous", 0);
  publish();
  expect(screen.getByText("Cartons sorted")).toBeTruthy();
  act(() => emit("continuous", 1));
  expect(screen.queryByText("Cartons sorted")).toBeNull();
  emit("continuous", 0);
  publish(3100);
  expect(screen.queryByText("Cartons sorted")).toBeNull();
  emit("heartbeat", 123);
  publish();
  expect(screen.getByText("Cartons sorted")).toBeTruthy();
});
