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
import { initial, decode, step, tags } from "./model";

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

async function connectedCell() {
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
  const connection = vi.spyOn(prototype, "onStateChange");
  const closeView = vi.fn();
  const view = vi.spyOn(prototype, "openView").mockImplementation(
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
      return closeView;
    },
  );
  vi.spyOn(prototype, "subscribe").mockImplementation((path, callback) => {
    callbacks.set(path, callback);
    return () => callbacks.delete(path);
  });
  const { container, unmount } = render(<GatewayCell url="ws://localhost" />);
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
  function snapshot() {
    for (const [key, value] of Object.entries(initial)) emit(key, value);
  }
  snapshot();
  return { callbacks, emit, publish, container, unmount, closeView, snapshot,
    disconnect: () => act(() => connection.mock.calls[0][0]("reconnecting")),
    reopen: () => act(() => { view.mock.calls[0][2]({
      kind: "view.definition", project_id: "packml-ads", view_id: "overview", version: 1,
      view: { id: "overview", title: "Test", schema_version: 1,
        root: { id: "root", kind: "Container", props: {}, bindings: [], children: [] } },
    }); }),
  };
}

it("requires a changing good heartbeat on initial connection, after loss and after resubscription", async () => {
  const { emit, publish, disconnect, reopen, snapshot, callbacks } = await connectedCell();
  const visible = () => Boolean(screen.queryByText("Cartons sorted"));
  publish();
  expect(visible()).toBe(false);
  emit("heartbeat", 0);
  publish();
  expect(visible()).toBe(false);
  emit("heartbeat", 1);
  publish();
  expect(visible()).toBe(true);
  act(() => emit("heartbeat", 1, "bad"));
  emit("heartbeat", 1);
  publish();
  expect(visible()).toBe(false);
  emit("heartbeat", 2);
  publish();
  expect(visible()).toBe(true);
  disconnect();
  expect(visible()).toBe(false);
  expect(callbacks.size).toBe(0);
  reopen();
  snapshot();
  publish();
  expect(visible()).toBe(false);
  emit("heartbeat", 1);
  publish();
  expect(visible()).toBe(true);
});

it("releases the view and all word subscriptions including the bench selector at teardown", async () => {
  const { emit, callbacks, closeView, unmount } = await connectedCell();
  emit("signature", 51003);
  expect(callbacks.size).toBe(tags.length + 1);
  unmount();
  expect(callbacks.size).toBe(0);
  expect(closeView).toHaveBeenCalledOnce();
});

it("shows a confirmed stop with genuine zero counts and restores unchanged counts read-only", async () => {
  const { emit, publish, container } = await connectedCell();
  emit("heartbeat", 1);
  emit("state", 2);
  emit("indexing", 1);
  emit("accepted", 0);
  emit("rejected", 0);
  publish();
  expect(container.querySelector(".station-band")?.getAttribute("data-state")).toBe("stopped");
  expect(screen.queryByText("Carrier indexing")).toBeNull();
  expect(screen.queryByText(/Blank feed · Indexing/)).toBeNull();
  const counts = () => Array.from(container.querySelectorAll(".pc-metrics strong"), node => node.textContent).slice(0, 4);
  expect(counts()).toEqual(["0", "0", "0", "—"]);
  emit("accepted", 4);
  emit("rejected", 1);
  publish();
  expect(counts()).toEqual(["5", "4", "1", "80.0%"]);
  act(() => emit("accepted", 4, "bad"));
  expect(counts()).toEqual([]);
  expect(container.querySelector(".station-band")?.getAttribute("data-state")).toBe("unknown");
  emit("accepted", 4);
  publish();
  expect(counts()).toEqual(["5", "4", "1", "80.0%"]);
  expect(screen.getByText(/Read-only monitoring/)).toBeTruthy();
  expect(container.querySelector('button[class^="command-"]')).toBeNull();
});

it("hides stale ADS readings, frozen heartbeats and unsupported continuous mode", async () => {
  const { emit, publish, callbacks } = await connectedCell();
  emit("heartbeat", 1);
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
  emit("heartbeat", 1);
  emit("feed", 180);
  publish();
  expect(screen.queryByText("Cartons sorted")).toBeNull();
  emit("heartbeat", 123);
  publish();
  expect(screen.getByText("Cartons sorted")).toBeTruthy();
});
