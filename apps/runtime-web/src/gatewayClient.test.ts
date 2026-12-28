import { ControlStatus, type MachineAction } from "@openwebhmi/component-library";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { GatewayClient } from "./gatewayClient";

class MockWebSocket {
  static instances: MockWebSocket[] = [];

  readonly url: string;
  readyState = 0;
  onopen: ((event: Event) => void) | null = null;
  onmessage: ((event: MessageEvent<string>) => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  sent: string[] = [];

  constructor(url: string) {
    this.url = url;
    MockWebSocket.instances.push(this);
  }

  send(data: string) {
    this.sent.push(data);
  }

  close() {
    this.readyState = 3;
    this.onclose?.(new Event("close") as CloseEvent);
  }

  open() {
    this.readyState = 1;
    this.onopen?.(new Event("open"));
  }
}

function reading(socket: MockWebSocket, path: string, quality = "good") {
  socket.onmessage?.(new MessageEvent("message", {
    data: JSON.stringify({ kind: "tag.update", path, value: { type: "int", value: 10 }, quality, ts: 1 }),
  }));
}

describe("GatewayClient", () => {
  it("keeps driver time separate from gateway time when supplied", () => {
    const client = new GatewayClient({ url: "ws://localhost", webSocketImpl: MockWebSocket });
    const receive = vi.fn();
    client.subscribe("pressure", receive);
    client.connect();
    const socket = MockWebSocket.instances.at(-1)!;
    socket.open();
    const sample = { ts: 55, quality: "good", value: { type: "real", value: 0 } };
    for (const times of [{ driver_ts_ms: 30 }, {}]) {
      socket.onmessage?.(new MessageEvent("message", {
        data: JSON.stringify({ kind: "tag.update", path: "pressure", ...sample, ...times }),
      }));
      expect(receive).toHaveBeenLastCalledWith({ ...sample, ...times });
    }
    client.disconnect();
  });

  it.each(["close", "error", "disconnect", "replace"])(
    "invalidates each reading on %s until its own snapshot, without replaying writes",
    (loss) => {
      const client = new GatewayClient({ url: "ws://localhost", webSocketImpl: MockWebSocket });
      const qualities: string[] = [];
      client.subscribe("speed", (update) => qualities.push(update.quality));
      client.subscribe("pressure", vi.fn());
      client.subscribe("empty", vi.fn());
      client.connect();
      const first = MockWebSocket.instances.at(-1)!;
      first.open();
      reading(first, "speed");
      reading(first, "pressure");
      const write = (path: string) => client.writeTag(path, { type: "int", value: 12 });
      write("speed");
      if (loss === "close") first.close();
      if (loss === "error") first.onerror?.(new Event("error"));
      if (loss === "disconnect") client.disconnect();
      if (loss === "replace") client.connect();
      expect(qualities).toEqual(["good", "bad"]);
      write("speed");
      write("stop");
      expect(first.sent.filter((frame) => frame.includes("tag.write"))).toHaveLength(1);
      if (loss !== "replace") client.connect();
      const second = MockWebSocket.instances.at(-1)!;
      second.open();
      reading(first, "speed");
      expect(qualities).toEqual(["good", "bad"]);
      const late = vi.fn();
      client.subscribe("speed", late);
      expect(late).toHaveBeenCalledWith(expect.objectContaining({ quality: "bad" }));
      write("speed");
      reading(second, "pressure");
      write("pressure");
      write("empty");
      reading(second, "speed", "uncertain");
      write("speed");
      write("stop");
      reading(second, "speed");
      write("speed");
      expect(second.sent.map((frame) => JSON.parse(frame))).toEqual([
        { kind: "tag.subscribe", paths: ["speed", "pressure", "empty"] },
        ...["pressure", "stop", "speed"].map((path) => ({ kind: "tag.write", path, value: { type: "int", value: 12 } })),
      ]);
      expect(qualities).toEqual(["good", "bad", "uncertain", "good"]);
      client.disconnect();
    },
  );

  it("ignores readings received after the last listener leaves", () => {
    const client = new GatewayClient({ url: "ws://localhost", webSocketImpl: MockWebSocket });
    client.connect();
    const socket = MockWebSocket.instances.at(-1)!;
    socket.open();
    const stop = client.subscribe("speed", vi.fn());
    reading(socket, "speed");
    stop();
    reading(socket, "speed");
    const listener = vi.fn();
    client.subscribe("speed", listener);
    expect(listener).not.toHaveBeenCalled();
    reading(socket, "speed");
    expect(listener).toHaveBeenCalledTimes(1);
    client.disconnect();
  });

  it("rejects interrupted reports and never replays a start on reconnect", async () => {
    const client = new GatewayClient({ url: "ws://localhost", webSocketImpl: MockWebSocket });
    client.connect();
    const first = MockWebSocket.instances.at(-1)!;
    first.open();
    const pending = client.reports.request("station", { action: "start" });
    const start = JSON.parse(first.sent.at(-1)!);
    expect(start.command).toEqual({ action: "start" });
    client.disconnect();
    await expect(pending).rejects.toThrow("Disconnected");
    client.connect();
    const second = MockWebSocket.instances.at(-1)!;
    second.open();
    expect(second.sent).toEqual([]);
    const refreshed = client.reports.request("station", { action: "list" });
    const list = JSON.parse(second.sent.at(-1)!);
    const report = { name: "Flow", revision: "release", jobs: [], data: null };
    const reply = (request_id: string, name: string) => second.onmessage?.(new MessageEvent("message", {
      data: JSON.stringify({ kind: "report.result", project_id: "station", request_id,
        error: null, report: { ...report, name } }),
    }));
    reply(start.request_id, "Old response");
    reply(list.request_id, report.name);
    await expect(refreshed).resolves.toEqual(report);
    client.disconnect();
  });

  it("sends logout before closing the authenticated connection", () => {
    const client = new GatewayClient({ url: "ws://localhost", webSocketImpl: MockWebSocket });
    client.connect();
    const socket = MockWebSocket.instances.at(-1)!;
    socket.open();
    client.logout();
    expect(socket.sent).toEqual(['{"kind":"auth.logout"}']);
    expect(socket.readyState).toBe(3);
  });
  it("connects, multiplexes subscriptions, dispatches updates, and unsubscribes", () => {
    MockWebSocket.instances = [];

    const states: string[] = [];
    const updates: unknown[] = [];
    const client = new GatewayClient({
      url: "ws://127.0.0.1:8080",
      webSocketImpl: MockWebSocket,
    });
    client.onStateChange((state) => states.push(state));

    client.connect();
    expect(states).toEqual(["connecting"]);

    const first = MockWebSocket.instances[0]!;
    first.open();
    expect(states).toEqual(["connecting", "connected"]);

    const unsubscribeOne = client.subscribe("system/sim/sin", (update) =>
      updates.push(update),
    );
    const unsubscribeTwo = client.subscribe("system/sim/sin", (update) =>
      updates.push(update),
    );
    expect(first.sent).toEqual([
      '{"kind":"tag.subscribe","paths":["system/sim/sin"]}',
    ]);

    first.onmessage?.({
      data: '{"kind":"tag.update","path":"system/sim/sin","value":{"type":"real","value":0.5},"quality":"good","ts":1}',
    } as MessageEvent<string>);
    expect(updates).toHaveLength(2);

    unsubscribeOne();
    expect(first.sent).toHaveLength(1);
    unsubscribeTwo();
    expect(first.sent.at(-1)).toBe(
      '{"kind":"tag.unsubscribe","paths":["system/sim/sin"]}',
    );

    client.disconnect();
  });

  it("reconnects with backoff and resubscribes after close", async () => {
    vi.useFakeTimers();
    vi.spyOn(Math, "random").mockReturnValue(0.5);
    MockWebSocket.instances = [];

    const states: string[] = [];
    const client = new GatewayClient({
      url: "ws://127.0.0.1:8080",
      webSocketImpl: MockWebSocket,
    });
    client.onStateChange((state) => states.push(state));

    client.connect();
    client.subscribe("system/sim/sin", () => undefined);

    const first = MockWebSocket.instances[0]!;
    first.open();
    expect(first.sent).toContain(
      '{"kind":"tag.subscribe","paths":["system/sim/sin"]}',
    );

    first.close();
    expect(states).toContain("reconnecting");

    await vi.advanceTimersByTimeAsync(250);

    const second = MockWebSocket.instances[1]!;
    second.open();
    expect(second.url).toBe("ws://127.0.0.1:8080");
    expect(second.sent).toContain(
      '{"kind":"tag.subscribe","paths":["system/sim/sin"]}',
    );

    client.disconnect();
    vi.mocked(Math.random).mockRestore();
    vi.useRealTimers();
  });

  it("doubles reconnect backoff up to the cap and resets on open", async () => {
    vi.useFakeTimers();
    vi.spyOn(Math, "random").mockReturnValue(0.5);
    MockWebSocket.instances = [];

    const client = new GatewayClient({
      url: "ws://127.0.0.1:8080",
      webSocketImpl: MockWebSocket,
    });

    client.connect();
    MockWebSocket.instances[0]!.close();
    await vi.advanceTimersByTimeAsync(250);

    MockWebSocket.instances[1]!.close();
    await vi.advanceTimersByTimeAsync(500);

    MockWebSocket.instances[2]!.open();
    MockWebSocket.instances[2]!.close();
    await vi.advanceTimersByTimeAsync(250);

    expect(MockWebSocket.instances).toHaveLength(4);

    client.disconnect();
    vi.mocked(Math.random).mockRestore();
    vi.useRealTimers();
  });

  it("routes view definitions to openView callbacks", () => {
    MockWebSocket.instances = [];

    const definitions: unknown[] = [];
    const client = new GatewayClient({
      url: "ws://127.0.0.1:8080",
      webSocketImpl: MockWebSocket,
    });

    client.connect();
    const socket = MockWebSocket.instances[0]!;
    socket.open();

    client.openView("phase1-demo", "home", (definition) =>
      definitions.push(definition),
    );

    expect(socket.sent).toContain(
      '{"kind":"view.open","project_id":"phase1-demo","view_id":"home"}',
    );

    socket.onmessage?.({
      data: JSON.stringify({
        kind: "view.definition",
        project_id: "phase1-demo",
        view_id: "home",
        version: 2,
        view: {
          id: "home",
          title: "Home",
          schema_version: 1,
          root: {
            id: "root",
            kind: "Container",
            props: {},
            bindings: [],
            children: [],
          },
        },
      }),
    } as MessageEvent<string>);

    socket.onmessage?.({
      data: JSON.stringify({
        kind: "view.definition",
        project_id: "phase1-demo",view_id: "home",version:1,
        view:{id:"home",title:"Stale",schema_version:1,root:{id:"root",kind:"Container",props:{},bindings:[],children:[]}}
      })
    } as MessageEvent<string>);
    expect(definitions).toHaveLength(1);
    expect(definitions[0]).toMatchObject({
      project_id: "phase1-demo",
      view_id: "home",
      version: 2,
    });

    client.disconnect();
  });

  it("stops routing view definitions after openView unsubscriber", () => {
    MockWebSocket.instances = [];

    const definitions: unknown[] = [];
    const client = new GatewayClient({
      url: "ws://127.0.0.1:8080",
      webSocketImpl: MockWebSocket,
    });

    client.connect();
    const socket = MockWebSocket.instances[0]!;
    socket.open();

    const unsubscribe = client.openView("phase1-demo", "home", (definition) =>
      definitions.push(definition),
    );
    unsubscribe();

    expect(socket.sent.at(-1)).toBe(
      '{"kind":"view.close","project_id":"phase1-demo","view_id":"home"}',
    );

    socket.onmessage?.({
      data: JSON.stringify({
        kind: "view.definition",
        project_id: "phase1-demo",
        view_id: "home",
        version: 2,
        view: {
          id: "home",
          title: "Home",
          schema_version: 1,
          root: {
            id: "root",
            kind: "Container",
            props: {},
            bindings: [],
            children: [],
          },
        },
      }),
    } as MessageEvent<string>);

    expect(definitions).toEqual([]);

    client.disconnect();
  });

  it("reports unsent raw writes during transport loss and recovery without replay", () => {
    const client = new GatewayClient({ url: "ws://localhost", webSocketImpl: MockWebSocket });
    const notify = vi.fn();
    client.onError(notify);
    client.subscribe("cell/speed", vi.fn());
    client.connect();
    const first = MockWebSocket.instances.at(-1)!;
    first.open();
    reading(first, "cell/speed");
    first.readyState = 2;
    const write = () => client.writeTag("cell/speed", { type: "int", value: 8 });
    write();
    first.close();
    write();
    client.connect();
    const second = MockWebSocket.instances.at(-1)!;
    second.open();
    write();
    reading(second, "cell/speed");
    expect(second.sent.some((frame) => frame.includes("tag.write"))).toBe(false);
    write();
    expect(second.sent.filter((frame) => frame.includes("tag.write"))).toHaveLength(1);
    expect(notify).toHaveBeenCalledTimes(3);
    for (const [error] of notify.mock.calls) {
      expect(error.code).toBe("tag.write.failed");
      expect(error.message).toContain("cell/speed");
    }
    client.disconnect();
  });

  it("sends tag.write frames", () => {
    MockWebSocket.instances = [];

    const client = new GatewayClient({
      url: "ws://127.0.0.1:8080",
      webSocketImpl: MockWebSocket,
    });

    client.connect();
    const socket = MockWebSocket.instances[0]!;
    socket.open();

    client.writeTag("rockwell-1/Setpoint", { type: "real", value: 42.5 });

    expect(socket.sent.at(-1)).toBe(
      '{"kind":"tag.write","path":"rockwell-1/Setpoint","value":{"type":"real","value":42.5}}',
    );

    client.disconnect();
  });

  it("resolves a matching history.result even after an unrelated write failed", async () => {
    vi.spyOn(Math, "random").mockReturnValue(0.5);
    MockWebSocket.instances = [];

    const client = new GatewayClient({
      url: "ws://127.0.0.1:8080",
      webSocketImpl: MockWebSocket,
    });

    client.connect();
    const socket = MockWebSocket.instances[0]!;
    socket.open();

    const request = client.readHistory({
      tagPath: "rockwell-1/Pressure",
      tStartMs: 10,
      tEndMs: 20,
      aggregation: "raw",
      maxPoints: 100,
    });
    const frame = JSON.parse(socket.sent.at(-1) ?? "{}");
    expect(frame).toMatchObject({
      kind: "history.read",
      tag_path: "rockwell-1/Pressure",
      t_start_ms: 10,
      t_end_ms: 20,
      aggregation: "raw",
      max_points: 100,
    });

    socket.onmessage?.(new MessageEvent("message", {
      data: JSON.stringify({ kind: "error", code: "tag.write.failed", message: "Check cell/speed" }),
    }));
    socket.onmessage?.({
      data: JSON.stringify({
        kind: "history.result",
        request_id: frame.request_id,
        tag_path: "rockwell-1/Pressure",
        points: [
          {
            ts_ms: 10,
            value: { type: "real", value: 42 },
            quality: "good",
          },
        ],
      }),
    } as MessageEvent<string>);

    await expect(request).resolves.toEqual([
      {
        ts_ms: 10,
        value: { type: "real", value: 42 },
        quality: "good",
      },
    ]);

    client.disconnect();
    vi.mocked(Math.random).mockRestore();
  });

  it("subscribes to alarms, routes events, resubscribes, and sends ack", async () => {
    vi.useFakeTimers();
    vi.spyOn(Math, "random").mockReturnValue(0.5);
    MockWebSocket.instances = [];

    const events: unknown[] = [];
    const client = new GatewayClient({
      url: "ws://127.0.0.1:8080",
      webSocketImpl: MockWebSocket,
    });

    client.connect();
    const first = MockWebSocket.instances[0]!;
    first.open();

    client.subscribeAlarms(
      { projectId: "phase1-demo", priorityMin: 1, priorityMax: 2 },
      (event) => events.push(event),
    );
    expect(first.sent.at(-1)).toBe(
      '{"kind":"alarm.subscribe","project_id":"phase1-demo","priority_min":1,"priority_max":2}',
    );

    first.onmessage?.({
      data: JSON.stringify({
        kind: "alarm.event",
        alarm_id: "pressure-high",
        occurrence_id: "trip-1",
        label: "High pressure",
        priority: 2,
        state: "active",
        tag_path: "rockwell-1/Pressure",
        value: { type: "real", value: 250 },
        quality: "good",
        activated_at_ms: 1,
        transitioned_at_ms: 1,
        who: null,
        note: null,
        message: "High pressure",
      }),
    } as MessageEvent<string>);
    expect(events).toHaveLength(1);

    client.ackAlarm("pressure-high", "trip-1", "seen");
    expect(first.sent.at(-1)).toBe(
      '{"kind":"alarm.ack","alarm_id":"pressure-high","occurrence_id":"trip-1","note":"seen"}',
    );

    first.close();
    await vi.advanceTimersByTimeAsync(250);
    const second = MockWebSocket.instances[1]!;
    second.open();
    client.ackAlarm("pressure-high", "trip-1", "late");
    expect(second.sent.some((frame) => frame.includes("alarm.ack"))).toBe(false);
    expect(second.sent).toContain(
      '{"kind":"alarm.subscribe","project_id":"phase1-demo","priority_min":1,"priority_max":2}',
    );

    client.disconnect();
    vi.mocked(Math.random).mockRestore();
    vi.useRealTimers();
  });

  it("replays open occurrences only and resets them on alarm resync", () => {
    const client = new GatewayClient({ url: "ws://localhost", webSocketImpl: MockWebSocket });
    const options = { projectId: "station" };
    client.connect();
    const socket = MockWebSocket.instances.at(-1)!;
    socket.open();
    const deliver = (frame: object) => socket.onmessage?.(
      new MessageEvent("message", { data: JSON.stringify(frame) }),
    );
    const trip = {
      kind: "alarm.event", alarm_id: "pressure", label: "Pressure", priority: 1,
      state: "active", tag_path: "tank/pressure", value: { type: "real", value: 15 },
      quality: "good", transitioned_at_ms: 1, message: "High",
    };
    const remove = client.subscribeAlarms(options, vi.fn());
    deliver({ ...trip, occurrence_id: "one", cleared_at_ms: 2 });
    deliver({ ...trip, occurrence_id: "two" });
    remove();
    deliver({ ...trip, occurrence_id: "one", state: "cleared", acknowledged_at_ms: 3 });
    const receive = vi.fn();
    client.subscribeAlarms(options, receive);
    expect(receive).toHaveBeenCalledExactlyOnceWith({ ...trip, occurrence_id: "two" });
    client.ackAlarm("pressure", "one");
    client.ackAlarm("other", "two");
    client.ackAlarm("pressure", "");
    deliver({ ...trip, occurrence_id: "two", state: "acked", acknowledged_at_ms: 4 });
    client.ackAlarm("pressure", "two");
    expect(socket.sent.some((frame) => frame.includes("alarm.ack"))).toBe(false);
    deliver({ kind: "error", code: "alarm.resync_required", message: "lag" });
    expect(client.state).toBe("reconnecting");
    expect(socket.readyState).toBe(3);
    client.connect();
    const next = MockWebSocket.instances.at(-1)!;
    next.open();
    const late = vi.fn();
    client.subscribeAlarms(options, late);
    expect(late).not.toHaveBeenCalled();
    expect(next.sent.map((frame) => JSON.parse(frame).kind)).toEqual(["alarm.subscribe"]);
    client.disconnect();
  });
});

function commandSession() {
  const client = new GatewayClient({ url: "ws://localhost", webSocketImpl: MockWebSocket });
  const action = "pump.speed";
  const view = { project_id: "cell", view_id: "main" };
  const definition = {
    kind: "view.definition", ...view, version: 1,
    view: { id: "main", title: "Main", schema_version: 1, root: {
      id: "root", kind: "Container", props: {}, bindings: [], children: [
        { id: "speed", kind: "MachineCommand", props: { action }, bindings: [], children: [] },
      ],
    } },
  };
  const policy = { unit: "rpm", min: 1, max: 80, scale: 2, offset: 10 };
  const ready = { kind: "command.ready", ...view, request_id: "first", actions: [action], setpoints: { [action]: policy } };
  const decision = { kind: "command.status", request_id: "first", action, outcome: "accepted",
    reason: "sent", requested: 15.5, accepted: 15.5, unit: "rpm" };
  let state: MachineAction | undefined;
  client.onMachineActions("cell", "main", (actions) => { state = actions.get(action); });
  const open = () => {
    client.connect();
    const socket = MockWebSocket.instances.at(-1)!;
    socket.open();
    return {
      socket,
      frames: () => socket.sent.map((raw) => JSON.parse(raw)),
      deliver: (message: object) => socket.onmessage?.(new MessageEvent("message", { data: JSON.stringify(message) })),
    };
  };
  const first = open();
  client.openView("cell", "main", vi.fn());
  return { client, first, open, definition, ready, decision, action, state: () => state };
}

it("watches command screens as a Viewer without acquiring dispatch authority", () => {
  const { client, first, definition, decision, state } = commandSession();
  first.deliver(definition);
  expect(first.frames().at(-1)).toEqual({ kind: "command.watch", project_id: "cell", view_id: "main" });
  expect(state()?.unavailable).toBe("Read only");
  first.deliver(decision);
  expect(state()?.observed).toMatchObject(decision);
  expect(state()?.unavailable).toBeTruthy();
  state()!.request();
  expect(first.frames()).toHaveLength(2);
  client.disconnect();
});

it("submits a confirmed setpoint once and accepts its own status without the direct reply", () => {
  const { client, first, definition, ready, decision, action, state } = commandSession();
  first.deliver(ready);
  first.deliver(definition);
  const send = state()!.request;
  send();
  send(15.5, false);
  send(Number.NaN, true);
  send(81, true);
  send(15.5, true);
  send(17, true);
  expect(first.frames().filter((frame) => frame.kind !== "view.open" && frame.kind !== "command.watch")).toEqual([
    { kind: "command.setpoint", request_id: "first", value: 15.5, confirmed: true, unit: "rpm", action },
  ]);
  first.deliver({ ...decision, request_id: "other" });
  expect(state()?.result).toBe("pending");
  first.deliver(decision);
  expect(state()).toMatchObject({ result: "accepted", requested: 15.5, accepted: 15.5 });
  expect(state()?.observed).toBeUndefined();
  first.deliver({ ...ready, request_id: "next" });
  expect(first.frames().some((frame) => frame.kind === "command.lookup")).toBe(false);
  client.disconnect();
});

it.each(["driver_timeout", "audit_unavailable", "unknown_request"])(
  "checks a %s decision exactly once per reconnect and never downgrades a later receipt",
  (reason) => {
    const { client, first, open, definition, ready, decision, state } = commandSession();
    first.deliver(ready);
    first.deliver(definition);
    state()!.request(15.5, true);
    const timeout = { ...decision, outcome: "timeout", reason, accepted: undefined };
    first.deliver(timeout);
    expect(state()?.result).toBe("timeout");
    first.socket.close();
    expect(state()?.result).toBe("unknown");
    const second = open();
    second.deliver({ ...ready, request_id: "next" });
    second.deliver(definition);
    second.deliver(timeout);
    second.deliver({ ...ready, request_id: "third" });
    expect(second.frames().filter((frame) => frame.kind === "command.lookup")).toEqual([
      { kind: "command.lookup", action: "pump.speed", request_id: "first" },
    ]);
    second.deliver(decision);
    second.deliver(timeout);
    expect(state()?.result).toBe("accepted");
    client.disconnect();
  },
);

it("reconnects for command resync and restores the watch without resubmitting", () => {
  const { client, first, open, definition, ready, state } = commandSession();
  first.deliver(ready);
  first.deliver(definition);
  state()!.request(15.5, true);
  first.deliver({ kind: "error", code: "command.resync_required", message: "lag" });
  expect(client.state).toBe("reconnecting");
  expect(first.socket.readyState).toBe(3);
  const second = open();
  second.deliver({ ...ready, request_id: "new" });
  second.deliver(definition);
  expect(second.frames().map((frame) => frame.kind)).toEqual([
    "view.open", "command.lookup", "command.watch",
  ]);
  client.disconnect();
});

it("keeps a gateway interruption distinct from a receipt across reconnect and watch", () => {
  const { client, first, open, definition, ready, action, state } = commandSession();
  const status = () => renderToStaticMarkup(createElement(ControlStatus, {
    connected: client.state === "connected",
    actions: new Map([[action, state()!]]),
  }));
  first.deliver(ready);
  first.deliver(definition);
  const send = state()!.request;
  send(15.5, true);
  first.socket.close();
  expect(status()).toContain("Gateway disconnected");
  expect(status()).toContain("Request unknown");

  const restarted = open();
  restarted.deliver({ ...ready, request_id: "new" });
  restarted.deliver(definition);
  const interrupted = { kind: "command.status", request_id: "first", action,
    outcome: "timeout", reason: "gateway_interrupted", requested: 15.5, unit: "rpm" };
  restarted.deliver(interrupted);
  send(15.5, true);
  expect(restarted.frames().map(frame => frame.kind)).toEqual(["view.open", "command.lookup", "command.watch"]);
  expect(state()).toMatchObject({ requestId: "first", requested: 15.5, result: "timeout" });
  expect(state()?.accepted).toBeUndefined();
  expect(status()).toContain("Outcome unknown · Check actual state · Gateway interrupted");
  client.disconnect();

  const viewer = commandSession();
  viewer.first.deliver(viewer.definition);
  viewer.first.deliver(interrupted);
  expect(viewer.state()?.observed).toEqual(interrupted);
  expect(viewer.state()?.unavailable).toBe("Read only");
  const watched = renderToStaticMarkup(createElement(ControlStatus, {
    connected: true, actions: new Map([[action, viewer.state()!]]),
  }));
  expect(watched).toContain("Observed timeout · first · Requested 15.5 rpm");
  expect(watched).toContain("Outcome unknown · Check actual state · Gateway interrupted");
  viewer.client.disconnect();
});

it.each(["auth.required", "policy close"])("ends a revoked session on %s without reconnecting or carrying a pending request into Viewer access", (cause) => {
  vi.useFakeTimers();
  const { client, first, open, definition, ready, decision, state } = commandSession();
  try {
    const error = vi.fn();
    client.onError(error);
    first.deliver(ready);
    first.deliver(definition);
    const oldRequest = state()!.request;
    oldRequest(15.5, true);
    expect(state()?.result).toBe("pending");
    const revoked = { kind: "error", code: "auth.required", message: "Session expired" };
    if (cause === "auth.required") first.deliver(revoked);
    else first.socket.onclose?.({ code: 1008, reason: revoked.message } as CloseEvent);
    expect(error).toHaveBeenCalledWith(revoked);
    expect(client.state).toBe("closed");
    expect(state()).toBeUndefined();
    first.socket.close();
    vi.runAllTimers();
    expect(MockWebSocket.instances.at(-1)).toBe(first.socket);

    const viewer = open();
    viewer.deliver(definition);
    first.deliver(ready);
    first.deliver(decision);
    oldRequest(15.5, true);
    state()!.request(15.5, true);
    expect(state()?.unavailable).toBe("Read only");
    expect(state()?.result).toBeUndefined();
    expect(viewer.frames().map(frame => frame.kind)).toEqual(["view.open", "command.watch"]);
  } finally {
    client.disconnect();
    vi.useRealTimers();
  }
});

it("looks up only the interrupted request on a fresh offer without replaying it", () => {
  const { client, first, open, definition, ready, decision, action, state } = commandSession();
  first.deliver(ready);
  first.deliver(definition);
  const send = state()!.request;
  send(15.5, true);
  first.socket.close();
  expect(state()).toMatchObject({ requestId: "first", result: "unknown", requested: 15.5 });
  const second = open();
  second.deliver({ ...ready, request_id: "next" });
  second.deliver(definition);
  first.deliver(decision);
  second.deliver({ ...decision, action: "wrong" });
  second.deliver({ ...decision, request_id: "someone-else" });
  expect(state()?.result).toBe("unknown");
  send(15.5, true);
  state()!.request(12, true);
  expect(second.frames().filter((frame) => frame.kind !== "view.open" && frame.kind !== "command.watch")).toEqual([
    { kind: "command.lookup", request_id: "first", action },
  ]);
  second.deliver({ ...decision, outcome: "timeout", reason: "unknown_request", accepted: undefined });
  expect(state()).toMatchObject({ result: "timeout", detail: "unknown_request", requested: 15.5 });
  client.disconnect();
  expect(state()).toBeUndefined();
});

it("consumes each command offer once, correlates results and never replays on reconnect", () => {
  vi.useFakeTimers();
  try {
    MockWebSocket.instances = [];
    const client = new GatewayClient({
      url: "ws://localhost",
      webSocketImpl: MockWebSocket,
    });
    let action: MachineAction | undefined;
    client.onMachineActions("cell", "main", (actions) => {
      action = actions.get("machine.start");
    });
    client.connect();
    const first = MockWebSocket.instances[0]!;
    first.open();
    client.openView("cell", "main", vi.fn());
    const deliver = (socket: MockWebSocket, message: unknown) =>
      socket.onmessage?.(
        new MessageEvent("message", { data: JSON.stringify(message) }),
      );
    const offer = {
      kind: "command.ready",
      project_id: "cell",
      view_id: "main",
      request_id: "one",
      actions: ["machine.start"],
    };
    deliver(first, offer);
    const original = action!.request;
    original();
    original();
    expect(
      first.sent
        .map((frame) => JSON.parse(frame))
        .filter((frame) => frame.kind === "command.request"),
    ).toEqual([
      { kind: "command.request", request_id: "one", action: "machine.start" },
    ]);
    expect(action!.result).toBe("pending");
    const result = {
      kind: "command.result",
      request_id: "other",
      outcome: "accepted",
      reason: "accepted",
    };
    deliver(first, result);
    expect(action!.result).toBe("pending");
    deliver(first, { ...result, request_id: "one" });
    expect(action!.result).toBe("accepted");
    deliver(first, { ...offer, request_id: "two" });
    action!.request();
    vi.advanceTimersByTime(8000);
    expect(action!.result).toBe("timeout");
    first.close();
    vi.advanceTimersByTime(1000);
    const second = MockWebSocket.instances[1]!;
    second.open();
    deliver(first, offer);
    original();
    expect(action).toMatchObject({ result: "unknown", requestId: "two" });
    deliver(second, { ...offer, request_id: "three" });
    expect(second.sent.map((frame) => JSON.parse(frame))).toContainEqual({
      kind: "command.lookup", action: "machine.start", request_id: "two",
    });
    deliver(second, { ...result, kind: "command.status", action: "machine.start", request_id: "two" });
    expect(action).toMatchObject({ result: "accepted", requestId: "two" });
    expect(second.sent.some((frame) => frame.includes("command.request"))).toBe(
      false,
    );
    client.disconnect();
  } finally {
    vi.useRealTimers();
  }
});

it("authenticates on the dedicated login socket before the command session exists", async () => {
  MockWebSocket.instances = [];
  const client = new GatewayClient({
    url: "ws://localhost",
    webSocketImpl: MockWebSocket,
  });
  const login = client.login("operator", "test-only");
  const socket = MockWebSocket.instances[0]!;
  socket.open();
  expect(socket.sent).toEqual([
    JSON.stringify({
      kind: "auth.login",
      username: "operator",
      password: "test-only",
    }),
  ]);
  socket.onmessage?.(
    new MessageEvent("message", {
      data: JSON.stringify({
        kind: "auth.result",
        session_token: "temporary",
        user_id: "operator",
        roles: ["Operator"],
        error: null,
      }),
    }),
  );
  expect((await login).session_token).toBe("temporary");
});
