import { act, cleanup, renderHook } from "@testing-library/react";
import type { ComponentNode, View } from "@openwebhmi/protocol";
import { afterEach, expect, it, vi } from "vitest";
import { useLiveInspection } from "./liveInspection";
import { parseSnapshot } from "./agentPreview";
import preview from "../../../../examples/authoring/assembly.preview.json";

it("reads explicit KPI units from the validated draft", () => {
  const draft = structuredClone(preview);
  Object.assign(draft.view.root.children[1].children[0].props, { unit: "pcs" });
  expect(
    parseSnapshot(JSON.stringify(draft)).view.root.children[1].children[0]
      .props,
  ).toMatchObject({ unit: "pcs" });
});

const sockets: Socket[] = [];
class Socket {
  constructor(readonly url: string) {
    sockets.push(this);
  }
  onopen?: () => void;
  onmessage?: (event: { data: string }) => void;
  onclose?: () => void;
  close = vi.fn();
  sent: { kind: string; paths?: string[] }[] = [];
  send = (data: string) => this.sent.push(JSON.parse(data));
  receive(data: object) {
    this.onmessage?.({ data: JSON.stringify(data) });
  }
  login(token: string | null = null) {
    this.onopen?.();
    this.receive({
      kind: "auth.result",
      session_token: token,
      user_id: "reader",
      roles: ["Viewer"],
      error: null,
    });
  }
  sample(path: string) {
    this.receive({
      kind: "tag.update",
      path,
      value: { type: "int", value: 42 },
      quality: "good",
      ts: Date.now(),
    });
  }
}

const node = (path: string): ComponentNode => ({
  id: path,
  kind: "Label",
  props: {},
  children: [],
  bindings: [{ prop: "text", source: { kind: "tag", path } }],
});
const view: View = {
  id: "machine",
  title: "Machine",
  schema_version: 1,
  root: {
    ...node("cell/header"),
    kind: "MachineLayout",
    children: [
      node("cell/bar"),
      node("cell/a"),
      {
        ...node("cell/b"),
        kind: "IoMonitor",
        props: { tagPaths: ["cell/b", "cell/c"] },
      },
    ],
  },
};
function setup() {
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", Socket);
  const hook = renderHook((draft) => useLiveInspection(draft), {
    initialProps: view,
  });
  const login = (url = "ws://127.0.0.1:8080") =>
    act(() => hook.result.current.connect(url, "reader", "secret"));
  login();
  return { ...hook, login, socket: sockets.at(-1)! };
}
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.useRealTimers();
  sockets.length = 0;
});

it("does not subscribe a DraftAuthor to live tags", () => {
  const { socket, result } = setup();
  act(() => {
    socket.onopen?.();
    socket.receive({
      kind: "auth.result", user_id: "author", roles: ["DraftAuthor"], session_token: null, error: null,
    });
  });
  expect(socket.sent.map(frame => frame.kind)).toEqual(["auth.login"]);
  expect(result.current.error).toContain("DraftAuthor");
});

it("switches only visible subscriptions, drops late updates and clears stale data on reconnect", () => {
  const { result, socket, login, unmount, rerender } = setup();
  expect(socket.url).toBe("ws://127.0.0.1:8080/preview");
  act(() => socket.login());
  expect(socket.sent[1]).toEqual({
    kind: "tag.subscribe",
    paths: ["cell/a", "cell/bar", "cell/header"],
  });
  act(() => result.current.selectPage(1));
  expect(socket.sent.slice(-2)).toEqual([
    { kind: "tag.unsubscribe", paths: ["cell/a"] },
    { kind: "tag.subscribe", paths: ["cell/b", "cell/c"] },
  ]);
  act(() => {
    socket.sample("cell/a");
    socket.sample("cell/b");
  });
  expect(result.current.boundValues["cell/a"]).toBeUndefined();
  expect(result.current.boundValues["cell/b"]?.quality).toBe("good");
  act(() => vi.advanceTimersByTime(11000));
  expect(result.current.boundValues["cell/b"]?.quality).toBe("stale");
  act(() => {
    socket.sample("cell/b");
    socket.onclose?.();
  });
  expect(result.current.status).toBe("disconnected");
  expect(result.current.boundValues["cell/b"]?.quality).toBe("stale");
  login();
  act(() => {
    socket.sample("cell/b");
    sockets[1].login();
  });
  expect(result.current.boundValues["cell/b"]).toBeUndefined();
  rerender({ ...view, title: "Changed" });
  expect(result.current.paths).toContain("cell/a");
  unmount();
  expect(sockets[1].close).toHaveBeenCalled();
  expect(vi.getTimerCount()).toBe(0);
});

it("expires a stalled login without disturbing a second editor", () => {
  const first = setup();
  const second = renderHook(() => useLiveInspection(view));
  act(() =>
    second.result.current.connect("wss://gateway.test", "operator", "secret"),
  );
  const ready = sockets[1];
  act(() => ready.login());
  act(() => vi.advanceTimersByTime(15_000));
  expect(first.result.current.status).toBe("error");
  expect(first.socket.close).toHaveBeenCalledOnce();
  act(() => {
    first.socket.login();
    ready.sample("cell/a");
  });
  expect(first.result.current.status).toBe("error");
  expect(second.result.current.boundValues["cell/a"]?.quality).toBe("good");
  first.unmount();
  expect(ready.close).not.toHaveBeenCalled();
  act(() =>
    ready.receive({ kind: "error", code: "auth.forbidden", message: "Denied" }),
  );
  expect(second.result.current.status).toBe("error");
  expect(second.result.current.boundValues["cell/a"]?.quality).toBe("stale");
  expect(ready.close).toHaveBeenCalledOnce();
});

it("rejects full gateway sessions, insecure remote endpoints and oversized pages", () => {
  const { result, socket, login, rerender } = setup();
  act(() => socket.login("ordinary-token"));
  expect(result.current.status).toBe("error");
  expect(socket.sent.map((frame) => frame.kind)).toEqual(["auth.login"]);
  login("ws://example.org");
  login("wss://example.org?token=other");
  expect(sockets).toHaveLength(1);
  rerender({
    ...view,
    root: {
      ...node("cell/large"),
      kind: "IoMonitor",
      props: { tagPaths: Array.from({ length: 65 }, (_, i) => "cell/" + i) },
    },
  });
  login();
  expect(result.current.error).toContain("64");
  expect(sockets).toHaveLength(1);
});
