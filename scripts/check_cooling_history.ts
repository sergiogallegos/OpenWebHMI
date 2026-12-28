/** Viewer-only OPC UA and historian acceptance for the temporary cooling simulation. */
import assert from "node:assert/strict";
import { on, once } from "node:events";

interface CoolingCheck {
  url: string;
  paths: readonly string[];
  historyPaths: readonly string[];
  signal: AbortSignal;
  interrupt(): Promise<void>;
  resume(): Promise<void>;
  recovered(): Promise<void>;
}

type Reading = {
  value: { type: "real"; value: number };
  quality: "good" | "bad";
};
type Sample = Reading & { path: string; ts: number; driver_ts_ms: number };
type Point = Reading & { ts_ms: number };

function checkReading(path: string, reading: Reading) {
  assert.equal(reading.value.type, "real", path);
  const value = reading.value.value;
  assert(Number.isFinite(value), path);
  if (path === "plant/pumpB") assert.equal(value, 0);
  if (path === "plant/supply") assert(value >= 18 && value <= 24);
}

export async function checkCoolingHistory({
  url, paths, historyPaths, signal, interrupt, resume, recovered,
}: CoolingCheck) {
  const endpoint = new URL(url);
  assert(endpoint.protocol === "ws:" && endpoint.hostname === "127.0.0.1");
  assert.equal(new Set(paths).size, 13);
  assert.deepEqual(new Set(historyPaths), new Set(["plant/supply", "plant/pumpB"]));
  assert(historyPaths.every(path => paths.includes(path)));
  const sockets = new Set<WebSocket>();

  async function connect() {
    const socket = new WebSocket(url);
    sockets.add(socket);
    const messages = on(socket, "message", { signal, close: ["close"] });
    await once(socket, "open", { signal });
    const send = (message: object) => socket.send(JSON.stringify(message));
    async function next(kind: string) {
      const event = await messages.next();
      assert(!event.done, "Cooling gateway disconnected before " + kind);
      const message = JSON.parse(event.value[0].data);
      assert.equal(message.kind, kind, message.code ?? message.kind);
      return message;
    }
    return { send, next };
  }

  async function subscribe() {
    const client = await connect();
    client.send({ kind: "tag.subscribe", paths });
    return async (): Promise<Sample> => {
      const sample: Sample = await client.next("tag.update");
      assert(paths.includes(sample.path));
      checkReading(sample.path, sample);
      assert(Number.isSafeInteger(sample.ts) && sample.ts > 0);
      assert(Number.isSafeInteger(sample.driver_ts_ms) && sample.driver_ts_ms > 0);
      return sample;
    };
  }

  try {
    const live = await subscribe();
    const latest = new Map<string, Sample>();
    while (latest.size < paths.length) {
      const sample = await live();
      assert.equal(sample.quality, "good", sample.path);
      latest.set(sample.path, sample);
    }
    await interrupt();

    const lost = new Map<string, Sample>();
    while (lost.size < paths.length) {
      const sample = await live();
      const path = sample.path;
      assert(!lost.has(path), "Unexpected update during source loss for " + path);
      if (sample.quality === "good") {
        latest.set(path, sample);
        continue;
      }
      assert.equal(sample.quality, "bad", path);
      const previous = latest.get(path);
      assert(previous && sample.ts >= previous.ts, path);
      assert.deepEqual(sample.value, previous.value, path);
      assert.equal(sample.driver_ts_ms, previous.driver_ts_ms, path);
      lost.set(path, sample);
    }

    const late = await subscribe();
    const pending = new Set(paths);
    while (pending.size) {
      const sample = await late();
      assert(pending.delete(sample.path), sample.path);
      assert.deepEqual(sample, lost.get(sample.path));
    }
    await resume();
    const restored = new Map<string, Sample>();
    while (restored.size < paths.length) {
      const sample = await live();
      assert.equal(sample.quality, "good", sample.path);
      const previous = lost.get(sample.path);
      assert(previous && sample.ts > previous.ts, sample.path);
      assert(sample.driver_ts_ms > previous.driver_ts_ms, sample.path);
      if (!restored.has(sample.path)) restored.set(sample.path, sample);
    }
    await recovered();

    const historian = await connect();
    for (const path of historyPaths) {
      const loss = lost.get(path);
      const recovery = restored.get(path);
      assert(loss && recovery);
      const deadline = once(AbortSignal.timeout(10_000), "abort").then(() => {
        throw Error("Missing raw Bad → Good history for " + path);
      });
      for (;;) {
        historian.send({
          kind: "history.read", request_id: path, tag_path: path, aggregation: "raw",
          t_start_ms: 0, t_end_ms: recovery.ts, max_points: 1000,
        });
        const history = await Promise.race([historian.next("history.result"), deadline]);
        assert.equal(history.request_id, path);
        assert.equal(history.tag_path, path);
        const points: Point[] = history.points;
        if (points.at(-1)?.ts_ms === recovery.ts) {
          assert(points.length >= 3, path);
          const before = points[points.length - 3];
          assert(before.ts_ms <= loss.ts && before.quality === "good", path);
          checkReading(path, before);
          assert.deepEqual(points.slice(-2), [loss, recovery].map(sample => ({
            ts_ms: sample.ts, value: sample.value, quality: sample.quality,
          })));
          break;
        }
        // The recorder commits independently. A changing flow sample paces retries
        // even when the standby pump stays at zero.
        for (;;) {
          const sample = await Promise.race([live(), deadline]);
          assert.equal(sample.quality, "good");
          if (sample.path === "plant/flow" && sample.ts > recovery.ts) break;
        }
      }
    }
    console.log("PASS · 13 signals Good → Bad → Good · late Viewer · supply and idle pump history");
  } finally {
    for (const socket of sockets) socket.close();
  }
}
