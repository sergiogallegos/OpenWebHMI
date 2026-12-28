import assert from "node:assert/strict";
import { on, once } from "node:events";

interface Revocation {
  url: string;
  project: string;
  view: string;
  password: string;
  signal: AbortSignal;
  demote(): Promise<void>;
  snapshot(): { reads: number; writes: number; connections: number };
}

export async function runRevocation({ url, project, view, password, signal, demote, snapshot }: Revocation) {
  const sockets = new Set<WebSocket>();
  const open = { kind: "view.open", project_id: project, view_id: view };
  const subscribe = { kind: "alarm.subscribe", project_id: project };

  async function connect(token?: string) {
    const endpoint = new URL(url);
    if (token) endpoint.searchParams.set("token", token);
    const socket = new WebSocket(endpoint);
    sockets.add(socket);
    let closeCode: number | undefined;
    socket.onclose = event => { closeCode = event.code; };
    // A rejected token can receive an error and close before any client request.
    const messages = on(socket, "message", { signal, close: ["close"] });
    await once(socket, "open", { signal });
    function send(message: object) {
      socket.send(JSON.stringify(message));
    }
    async function next(kind: string) {
      const event = await messages.next();
      assert(!event.done, "Socket closed before " + kind);
      const message = JSON.parse(event.value[0].data);
      assert.equal(message.kind, kind, "Expected " + kind + ", received " +
        [message.kind, message.code, message.state, message.outcome, message.reason].filter(Boolean).join(" "));
      return message;
    }
    async function revoked(existing: boolean) {
      assert.equal((await next("error")).code, "auth.required");
      assert((await messages.next()).done, "Unexpected traffic after revocation");
      if (existing) assert.equal(closeCode, 1008);
    }
    return { send, next, revoked, isOpen: () => socket.readyState === WebSocket.OPEN };
  }

  async function login(role: "Operator" | "Viewer") {
    const client = await connect();
    client.send({ kind: "auth.login", username: "operator", password });
    const auth = await client.next("auth.result");
    assert.deepEqual(auth.roles, [role]);
    const token: string = auth.session_token;
    assert(token);
    return { ...client, token };
  }

  async function pending(client: Awaited<ReturnType<typeof connect>>) {
    client.send(subscribe);
    const alarm = await client.next("alarm.event");
    assert.equal(alarm.alarm_id, "request-latched");
    assert.equal(alarm.state, "active");
    assert.equal(alarm.quality, "good");
    assert.equal(alarm.acknowledged_at_ms ?? null, null);
    const occurrenceId: string = alarm.occurrence_id;
    assert(occurrenceId);
    return occurrenceId;
  }

  try {
    const operator = await login("Operator");
    operator.send(open);
    const offer = await operator.next("command.ready");
    assert.deepEqual(offer.actions, ["machine.start"]);
    assert(offer.request_id);
    await operator.next("view.definition");

    // Each mutation goes to its own existing session so the first policy close
    // cannot mask failure to revoke the other operation.
    const monitor = await connect(operator.token);
    const occurrenceId = await pending(monitor);
    const request = { kind: "command.request", request_id: offer.request_id, action: "machine.start" };
    const acknowledge = { kind: "alarm.ack", alarm_id: "request-latched", occurrence_id: occurrenceId };
    assert.equal(snapshot().writes, 0);
    await demote();
    if (operator.isOpen()) operator.send(request);
    if (monitor.isOpen()) monitor.send(acknowledge);
    // Rejection is unsolicited. Writing during teardown can reset the socket
    // before the client receives auth.required on Windows.
    const reconnect = await connect(operator.token);
    const results = await Promise.allSettled([
      operator.revoked(true), monitor.revoked(true), reconnect.revoked(false),
    ]);
    const paths = ["outstanding command", "pending acknowledgment", "old token reconnect"];
    const failures = results.flatMap((result, index) => result.status === "rejected"
      ? [paths[index] + " — " + result.reason.message] : []);
    assert(!failures.length, failures.join("\n") + "\nModbus writes " + snapshot().writes);
    const viewer = await login("Viewer");
    viewer.send(open);
    await viewer.next("view.definition");
    assert.equal(await pending(viewer), occurrenceId);
    viewer.send(request);
    const denied = await viewer.next("command.result");
    assert.equal(denied.request_id, request.request_id);
    assert.equal(denied.outcome, "rejected");
    assert.equal(denied.reason, "not_authorized");
    viewer.send(acknowledge);
    assert.equal((await viewer.next("error")).code, "auth.forbidden");
    const observer = await connect(viewer.token);
    assert.equal(await pending(observer), occurrenceId);
    assert.equal(snapshot().writes, 0);
    console.log(JSON.stringify({ phase: "operatorDemoted", occurrenceId, revokedSessions: 2,
      oldTokenRejected: true, viewerReadOnly: true, acknowledged: false }));
    return { occurrenceId };
  } finally {
    for (const socket of sockets) socket.close();
  }
}
