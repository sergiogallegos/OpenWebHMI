// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { GatewayClient } from "../gatewayClient";
import { GatewayPlant } from "./GatewayPlant";
import { append, initial, sample, tags } from "./model";
import { Plant } from "./Plant";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

it("breaks both trends at one missing sample and keeps a genuine zero on the line", () => {
  let state = initial(false, 0);
  for (const [index, supply] of [18, 0, null, 0, 18].entries())
    state = append(state, { ...sample(0, false), supply }, index * 1000);
  const { container } = render(<Plant state={state} source="Test" action={null} />);
  fireEvent.click(screen.getByRole("button", { name: "Trends" }));
  const plots = container.querySelectorAll('svg[aria-label="Supply temperature · last five minutes"] path[stroke="currentColor"]');
  expect(plots).toHaveLength(2);
  for (const plot of plots) {
    expect(plot.getAttribute("d")?.match(/[ML]/g)).toEqual(["M", "L", "M", "L"]);
  }
});

it("marks missing valve position as unknown instead of closed", () => {
  const { container, rerender } = render(<Plant state={initial(false, 0)} source="Test" action={null} />);
  const valve = () => container.querySelector(".cooling-diagram .cooling-valve");
  expect(valve()?.querySelector("rect")).toBeNull();
  expect(valve()?.textContent).toContain("?");
  const state = append(initial(false, 0), { ...sample(0, false), valve: 0 }, 1000);
  rerender(<Plant state={state} source="Test" action={null} />);
  expect(valve()?.querySelector("rect")?.getAttribute("width")).toBe("0");
});

it("records brief signal loss, reconnects and restores unchanged feedback without inventing incidents", async () => {
  vi.useFakeTimers();
  vi.spyOn(GatewayClient.prototype, "login").mockResolvedValue({
    kind: "auth.result", session_token: "local", user_id: "viewer", roles: ["Viewer"], error: null,
  });
  const sockets: Socket[] = [];
  class Socket {
    readyState = 0;
    onopen?: () => void;
    onmessage?: (event: { data: string }) => void;
    onclose?: (event: { code: number }) => void;
    constructor() { sockets.push(this); }
    send = vi.fn();
    close() {
      this.readyState = 3;
      this.onclose?.({ code: 1006 });
    }
    deliver(frame: object) { this.onmessage?.({ data: JSON.stringify(frame) }); }
    supply(quality: string) { this.reading("supply", 24, quality); }
    reading(tag: string, value: number, quality: string) {
      this.deliver({ kind: "tag.update", path: "plant/" + tag, ts: Date.now(), quality, value: { type: "real", value } });
    }
    open() {
      this.readyState = 1;
      this.onopen?.();
      this.deliver({
        kind: "view.definition", project_id: "cooling-plant", view_id: "overview", version: 1,
        view: { id: "overview", title: "Overview", schema_version: 1,
          root: { id: "plant", kind: "Container", props: {}, bindings: [], children: [] } },
      });
      for (const tag of tags) this.reading(tag, tag === "supply" ? 24 : 0, "good");
    }
  }
  vi.stubGlobal("WebSocket", Socket);
  const { container } = render(<GatewayPlant url="ws://localhost" />);
  await act(async () => { fireEvent.submit(screen.getByLabelText("Password").closest("form")!); });
  const first = sockets[0];
  act(() => {
    first.open();
    vi.advanceTimersByTime(1200);
  });
  expect(screen.getByText("13 / 13 measurements available")).toBeTruthy();
  expect(screen.queryByText("Simulate high supply")).toBeNull();
  act(() => {
    for (let index = 0; index < 20; index++) {
      first.supply("bad");
      first.supply("good");
      first.reading("flow", 0, "bad");
      first.reading("flow", 0, "good");
      vi.advanceTimersByTime(1);
    }
  });
  expect(screen.getByText("11 / 13 measurements available")).toBeTruthy();
  act(() => { vi.advanceTimersByTime(1000); });
  expect(screen.getByText("13 / 13 measurements available")).toBeTruthy();
  act(() => first.supply("stale"));
  expect(screen.getByText("12 / 13 measurements available")).toBeTruthy();
  expect(screen.getByText("Supply unavailable")).toBeTruthy();
  expect(container.querySelector('.metrics [data-high="true"]')).toBeNull();
  act(() => {
    first.supply("bad");
    first.supply("good");
    vi.advanceTimersByTime(1000);
  });
  expect(screen.getByText("13 / 13 measurements available")).toBeTruthy();
  act(() => first.close());
  expect(screen.getByText("0 / 13 measurements available")).toBeTruthy();
  expect(screen.getByText("Disconnected")).toBeTruthy();
  act(() => {
    vi.advanceTimersByTime(500);
    sockets[1].open();
    vi.advanceTimersByTime(1000);
  });
  expect(screen.getByText("13 / 13 measurements available")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: /^Events/ }));
  expect(screen.getAllByText("Supply measurement unavailable")).toHaveLength(3);
  expect(screen.getAllByText("Supply measurement restored")).toHaveLength(3);
  expect(screen.getAllByText("Supply temperature high")).toHaveLength(1);
  expect(screen.queryByText("Supply returned to range")).toBeNull();
});

it("keeps website navigation on the demo and off the connected plant", () => {
  const props = { state: initial(true, 0), source: "Test", action: null };
  const { rerender } = render(<Plant {...props} demo />);
  const back = { name: "Back to OpenWebHMI" };
  expect(screen.getByRole("link", back).getAttribute("href")).toBe("/");
  rerender(<Plant {...props} />);
  expect(screen.queryByRole("link", back)).toBeNull();
});
