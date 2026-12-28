import { describe, expect, it, vi } from "vitest";
import { DesignerClient } from "./designerClient";

function fixture() {
  const sockets: Socket[] = [];
  class Socket {
    readyState: number = WebSocket.CONNECTING;
    onopen?: () => void;
    onerror?: () => void;
    onclose?: (event?: { code: number }) => void;
    onmessage?: (event: { data: string }) => void;
    sent: { kind: string; project_id?: string; request_id?: string }[] = [];
    constructor(readonly url: string) {
      sockets.push(this);
    }
    send = vi.fn((data: string) => {
      this.sent.push(JSON.parse(data));
    });
    open() {
      this.readyState = WebSocket.OPEN;
      this.onopen?.();
    }
    close() {
      this.readyState = WebSocket.CLOSED;
      this.onclose?.();
    }
    receive(frame: object) {
      this.onmessage?.({ data: JSON.stringify(frame) });
    }
  }
  const client = new DesignerClient(
    "ws://localhost",
    "session",
    Socket as unknown as typeof WebSocket,
  );
  return { client, sockets };
}

describe("Designer gateway transport", () => {
  it("does not open the full Designer for DraftAuthor credentials", async () => {
    const { client, sockets } = fixture();
    const login = client.login("author", "test");
    sockets[0].open();
    sockets[0].receive({
      kind: "auth.result", session_token: "temporary", user_id: "author", roles: ["DraftAuthor"],
    });
    await expect(login).rejects.toThrow(/DraftAuthor/);
    expect(sockets[0].readyState).toBe(WebSocket.CLOSED);
  });

  it("locks on session expiry and pins renewal to the same author ID", async () => {
    const { client, sockets } = fixture();
    const states: string[] = [];
    client.onConnectionChange((state) => states.push(state));
    const initial = client.login("owner", "initial");
    const result = {
      kind: "auth.result",
      user_id: "original",
      session_token: "first",
      roles: ["Designer"],
    };
    sockets[0].open();
    sockets[0].receive(result);
    await initial;
    const opening = client.connect();
    sockets[1].open();
    await opening;
    const state = { version: 1, generation: 1, managed: false, draft: null, previous: null };
    const review = client.revise("demo", "review", state, null);
    sockets[1].receive({ kind: "error", code: "auth.required", message: "expired" });
    expect(states.at(-1)).toBe("authentication-required");
    await expect(review).rejects.toThrow("expired");
    await expect(client.reconnect()).rejects.toThrow();
    expect(sockets).toHaveLength(2);
    const renew = (response: object) => {
      const request = client.reauthenticate("fresh", true);
      const socket = sockets[sockets.length - 1];
      socket.open();
      expect(socket.sent).toEqual([{ kind: "auth.login", username: "owner", password: "fresh" }]);
      socket.receive({ ...result, ...response });
      return request;
    };
    await expect(renew({ user_id: "replacement" })).rejects.toThrow(/original/i);
    await expect(renew({ roles: ["Viewer"] })).rejects.toThrow(/author/i);
    await renew({ session_token: "renewed" });
    const renewed = client.reconnect();
    const socket = sockets[sockets.length - 1];
    socket.open();
    await renewed;
    expect(new URL(socket.url).searchParams.get("token")).toBe("renewed");
    expect(socket.sent).toEqual([]);
    const denied = (action: "publish" | "review", project_id = "demo") => {
      const request = client.revise("demo", action, state, null);
      socket.receive({
        kind: "project.revision_result",
        request_id: socket.sent.at(-1)?.request_id,
        project_id,
        state: null,
        error: "permission denied",
      });
      return request;
    };
    await expect(denied("review", "different")).rejects.toThrow("different project");
    await expect(denied("publish")).rejects.toThrow("permission denied");
    expect(states.at(-1)).toBe("connected");
    await expect(denied("review")).rejects.toThrow("permission denied");
    expect(states.at(-1)).toBe("authentication-required");
  });

  it("requires authentication after policy close without a preceding error frame", async () => {
    const { client, sockets } = fixture();
    const states: string[] = [];
    client.onConnectionChange((state) => states.push(state));
    const opening = client.connect();
    sockets[0].open();
    await opening;
    sockets[0].onclose?.({ code: 1008 });
    expect(states.at(-1)).toBe("authentication-required");
    await expect(client.reconnect()).rejects.toThrow("Sign in again");
    expect(sockets).toHaveLength(1);
  });

  it("coalesces opens, rejects a closed handshake and ignores obsolete socket events", async () => {
    const { client, sockets } = fixture();
    const opening = client.connect();
    const same = client.connect();
    expect(sockets).toHaveLength(1);
    sockets[0].close();
    await expect(opening).rejects.toThrow("closed");
    await expect(same).rejects.toThrow("closed");
    const retry = client.reconnect();
    sockets[1].open();
    await retry;
    const users = client.listUsers();
    sockets[0].receive({ kind: "error", code: "stale", message: "late" });
    sockets[0].close();
    sockets[1].receive({ kind: "user.list", users: [] });
    await expect(users).resolves.toEqual([]);
  });

  it("supports immediate recovery after loss and only restores active subscriptions", async () => {
    const { client, sockets } = fixture();
    const states: string[] = [];
    let retry: Promise<void> | undefined;
    const stop = client.onConnectionChange((state) => {
      if (state === "disconnected" && states.at(-1) === "connected") {
        states.push(state);
        retry = client.reconnect();
      } else states.push(state);
    });
    const observed: string[] = [];
    const stopObserving = client.onConnectionChange((state) => observed.push(state));
    const connected = client.connect();
    sockets[0].open();
    await connected;
    const change = vi.fn();
    const other = vi.fn();
    const script = vi.fn();
    client.subscribeProject("demo", change);
    const removeExtra = client.subscribeProject("demo", other);
    client.subscribeProject("second", other);
    client.subscribeScriptEvents("demo", script);
    const removeScript = client.subscribeScriptEvents("second", other);
    const interrupted = client.saveScriptSource("demo", "flow", "edited", "base");
    sockets[0].close();
    expect(sockets).toHaveLength(2);
    removeExtra();
    removeScript();
    await expect(interrupted).rejects.toThrow("closed");
    await expect(client.loadScriptSource("demo", "flow")).rejects.toThrow("not connected");
    sockets[1].open();
    await retry;
    expect(sockets[1].url).toBe(sockets[0].url);
    expect(sockets[1].sent).toEqual([
      { kind: "project.subscribe", project_id: "demo" },
      { kind: "project.subscribe", project_id: "second" },
      { kind: "script.subscribe", project_id: "demo" },
    ]);
    sockets[1].receive({
      kind: "project.changed",
      project_id: "demo",
      artifact: { kind: "view", id: "home" },
      version: 7,
      action: "updated",
    });
    sockets[1].receive({
      kind: "script.event",
      project_id: "demo",
      script_id: "flow",
      event_kind: "started",
    });
    expect(change).toHaveBeenCalledTimes(1);
    expect(script).toHaveBeenCalledTimes(1);
    expect(other).not.toHaveBeenCalled();
    stop();
    stopObserving();
    expect(observed).toEqual(states);
    client.disconnect();
    expect(states).toEqual([
      "disconnected",
      "connecting",
      "connected",
      "disconnected",
      "connecting",
      "connected",
    ]);
  });

  it("settles pending work before a delayed close and handles replay failure", async () => {
    const { client, sockets } = fixture();
    const states: string[] = [];
    client.onConnectionChange((state) => states.push(state));
    const opening = client.connect();
    sockets[0].open();
    await opening;
    client.subscribeProject("demo", vi.fn());
    const request = client.loadProject("demo");
    sockets[0].onclose = undefined;
    client.disconnect();
    await expect(request).rejects.toThrow("closed");
    const retry = client.reconnect();
    sockets[1].send.mockImplementationOnce(() => {
      throw Error("subscription failed");
    });
    sockets[1].open();
    await expect(retry).rejects.toThrow("subscription failed");
    expect(states.slice(-2)).toEqual(["connecting", "disconnected"]);
    const reconnect = client.reconnect();
    sockets[2].onerror?.();
    await expect(reconnect).rejects.toThrow("failed");
    expect(states.at(-1)).toBe("disconnected");
  });
});
