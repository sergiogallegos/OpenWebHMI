/** Read-only Viewer verification for the local PackML ADS fixture. */
import assert from "node:assert/strict";
import { on, once } from "node:events";

// Keep the wire contract independent of both the simulator and Runtime decoder.
const paths = [
  "signature", "state", "mode", "station", "phase", "accepted", "airFault",
  "lowStock", "lastRequest", "heartbeat", "requestAccepted", "feed", "track",
  "sortX", "sortY", "inspection", "rejected", "missingSeal", "indexing", "bright",
  "continuous",
].map(key => "cell/" + key);
const heartbeat = "cell/heartbeat";

interface Sample {
  path: string;
  quality: "good" | "bad";
  value: { type: "int"; value: number };
  ts: number;
  driver_ts_ms: number;
}

export async function packmlRecovery({ url, password, signal }: {
  url: string;
  password: string;
  signal: AbortSignal;
}) {
  const endpoint = new URL(url);
  assert(endpoint.protocol === "ws:" && endpoint.hostname === "127.0.0.1");
  const sockets = new Set<WebSocket>();
  const latest = new Map<string, Sample>();
  function close() {
    for (const socket of sockets) socket.close();
    sockets.clear();
  }

  async function subscribe(token?: string) {
    const address = new URL(endpoint);
    if (token) address.searchParams.set("token", token);
    const socket = new WebSocket(address);
    sockets.add(socket);
    const events = on(socket, "message", { signal, close: ["close"] });
    await once(socket, "open", { signal });
    const send = (message: object) => socket.send(JSON.stringify(message));
    async function next() {
      const event = await events.next();
      assert(!event.done, "PackML Viewer lost its gateway connection");
      const message = JSON.parse(event.value[0].data);
      if (message.kind === "error") throw Error("Gateway rejected Viewer request " + message.code);
      return message;
    }
    if (!token) {
      send({ kind: "auth.login", username: "viewer", password });
      const auth = await next();
      assert.equal(auth.kind, "auth.result");
      assert.deepEqual(auth.roles, ["Viewer"]);
      token = auth.session_token;
      assert(token);
    }
    send({ kind: "view.open", project_id: "packml-ads", view_id: "overview" });
    assert.equal((await next()).kind, "view.definition");
    send({ kind: "tag.subscribe", paths });
    function decode(message: Sample & { kind: string }) {
      assert.equal(message.kind, "tag.update");
      assert(paths.includes(message.path));
      assert.equal(message.value.type, "int", message.path);
      assert(Number.isInteger(message.value.value), message.path);
      assert(Number.isSafeInteger(message.ts) && message.ts > 0, message.path);
      assert(Number.isSafeInteger(message.driver_ts_ms) && message.driver_ts_ms > 0, message.path);
      return message;
    }
    async function fence(accept: (sample: Sample) => void) {
      send({ kind: "ping" });
      for (;;) {
        const message = await next();
        if (message.kind === "pong") return;
        accept(decode(message));
      }
    }
    return { token, sample: async () => decode(await next()), fence, socket };
  }

  const viewer = await subscribe().catch(error => {
    close();
    throw error;
  });

  async function good(status: readonly number[]) {
    const expected = [...status];
    assert.equal(expected.length, paths.length);
    assert(expected.every(Number.isInteger));
    const matches = () => paths.every((path, index) => {
      const sample = latest.get(path);
      return sample?.quality === "good" && (path === heartbeat || sample.value.value === expected[index]);
    });
    function observe(sample: Sample) {
      const previous = latest.get(sample.path);
      assert.equal(sample.quality, "good", sample.path);
      if (previous?.quality === "bad") {
        assert(sample.ts > previous.ts, sample.path);
        assert(sample.driver_ts_ms > previous.driver_ts_ms, sample.path);
      }
      latest.set(sample.path, sample);
    }
    // Pre-existing queued heartbeat updates cannot prove a frozen source resumed.
    await viewer.fence(observe);
    let firstBeat: Sample | undefined;
    for (;;) {
      const sample = await viewer.sample();
      observe(sample);
      if (!matches()) {
        firstBeat = undefined;
        continue;
      }
      if (sample.path !== heartbeat) continue;
      if (!firstBeat) {
        firstBeat = sample;
        continue;
      }
      assert(sample.driver_ts_ms > firstBeat.driver_ts_ms, "Expected fresh ADS heartbeat");
      assert(sample.value.value > firstBeat.value.value, "Expected advancing ADS heartbeat");
      return;
    }
  }

  async function bad() {
    assert.equal(latest.size, paths.length);
    const pending = new Set(paths);
    while (pending.size) {
      const sample = await viewer.sample();
      const previous = latest.get(sample.path);
      assert(previous?.quality === "good", sample.path);
      if (sample.quality !== "good") {
        assert.equal(sample.quality, "bad", sample.path);
        assert(sample.ts >= previous.ts, sample.path);
        assert.deepEqual(sample.value, previous.value, sample.path);
        assert.equal(sample.driver_ts_ms, previous.driver_ts_ms, sample.path);
        pending.delete(sample.path);
      }
      latest.set(sample.path, sample);
    }
    const late = await subscribe(viewer.token);
    try {
      const remaining = new Set(paths);
      while (remaining.size) {
        const sample = await late.sample();
        assert(remaining.delete(sample.path), sample.path);
        assert.deepEqual(sample, latest.get(sample.path), sample.path);
      }
    } finally {
      late.socket.close();
      sockets.delete(late.socket);
    }
  }

  return { good, bad, close };
}
