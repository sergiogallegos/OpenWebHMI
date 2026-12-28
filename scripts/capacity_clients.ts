/** Local capacity probe. Node message delivery is measured separately from browser rendering. */
import assert from "node:assert/strict";
import { once } from "node:events";

const width = 500;
const rounds = 9;
const epoch = 1_700_000_000_000;

interface Update {
  path: string;
  ts: number;
  driver_ts_ms: number;
  quality: string;
  value: { type: string; value: unknown };
}

function matches(index: number, sequence: number, value: Update["value"]) {
  const slot = index % 20;
  if (slot < 16) return value.type === "int" && value.value === sequence;
  if (slot < 19) return value.type === "bool" && value.value === (sequence % 2 === 1);
  return value.type === "string" && value.value === "value-" + sequence;
}

export function deliveryWindow(client: number) {
  const start = client % 4 * width;
  const paths = new Map(Array.from({ length: width }, (_, offset) => {
    const index = start + offset;
    const path = "station" + (index % 9 + 1) + "/tag" + index;
    const state = { index, seen: 0, highest: 0, final: false };
    return [path, state] as const;
  }));
  const counts = {
    seeds: 0, expected: width * rounds, received: 0, gaps: width * rounds,
    duplicates: 0, reordered: 0, badQuality: 0, wrongValues: 0, clockInversions: 0,
  };
  const latencies: number[] = [];
  let terminals = 0;

  function record(update: Update, now: number) {
    const path = paths.get(update.path);
    assert(path, "Update outside client window");
    // The generator encodes the round independently of the payload, including repeated booleans.
    const sequence = update.driver_ts_ms - epoch;
    assert(Number.isSafeInteger(update.driver_ts_ms) && sequence >= 0 && sequence <= rounds);
    const correct = matches(path.index, sequence, update.value);
    const good = update.quality === "good";
    if (!path.seen) {
      assert(sequence === 0 && good && correct, "Expected a Good round-zero seed for " + update.path);
      counts.seeds++;
      path.seen = 1;
      return;
    }
    assert(Number.isSafeInteger(update.ts) && update.ts > 0, "Invalid gateway timestamp");
    counts.received++;
    if (!good) counts.badQuality++;
    if (!correct) counts.wrongValues++;
    path.final = sequence === rounds && good && correct;
    const bit = 1 << sequence;
    if (path.seen & bit) {
      counts.duplicates++;
      return;
    }
    // Only first deliveries of each update contribute to latency, bounded by 500 Ã— 9.
    // Independent system clock readings can invert close events on Windows.
    if (now < update.ts) counts.clockInversions++;
    else latencies.push(now - update.ts);
    counts.gaps--;
    if (sequence < path.highest) counts.reordered++;
    if (sequence === rounds) terminals++;
    path.seen |= bit;
    path.highest = Math.max(path.highest, sequence);
  }
  return {
    client, start, counts, latencies, record,
    paths: [...paths.keys()],
    complete: () => terminals === width,
    finalMismatches: () => [...paths.values()].filter(path => !path.final).length,
  };
}

type Window = ReturnType<typeof deliveryWindow>;

function summarize(windows: Window[]) {
  const samples = windows.flatMap(window => window.latencies).sort((a, b) => a - b);
  const percentile = (rank: number) => samples[Math.ceil(samples.length * rank / 100) - 1] ?? null;
  const totals = { ...windows[0].counts };
  for (const key of Object.keys(totals) as (keyof typeof totals)[])
    totals[key] = windows.reduce((sum, window) => sum + window.counts[key], 0);
  const finalMismatches = windows.reduce((sum, window) => sum + window.finalMismatches(), 0);
  const ok = totals.seeds === windows.length * width && totals.received === totals.expected &&
    !totals.gaps && !totals.duplicates && !totals.reordered && !totals.badQuality &&
    !totals.wrongValues && !finalMismatches;
  return {
    ok, ...totals, finalMismatches,
    latencyMs: { p50: percentile(50), p95: percentile(95), p99: percentile(99) },
  };
}

export function deliveryReport(windows: Window[]) {
  return {
    ...summarize(windows),
    perClient: windows.map(window => ({
      client: window.client, start: window.start, ...summarize([window]),
    })),
  };
}

export async function capacityClients({ url, token, clients, signal }: {
  url: string;
  token: string;
  clients: number;
  signal: AbortSignal;
}) {
  assert([1, 5, 20].includes(clients));
  const address = new URL(url);
  assert(token && address.protocol === "ws:" && address.hostname === "127.0.0.1");
  address.searchParams.set("token", token);
  signal.throwIfAborted();
  const sockets: WebSocket[] = [];
  const stopped = Promise.withResolvers<void>();
  let failure: Error | undefined;
  function fail(reason: Error) {
    failure ??= reason;
    stopped.resolve();
  }
  const abort = () => fail(signal.reason);
  signal.addEventListener("abort", abort, { once: true });
  function close() {
    signal.removeEventListener("abort", abort);
    for (const socket of sockets) socket.close();
  }
  async function waitFor(work: Promise<unknown>) {
    await Promise.race([work, stopped.promise]);
    if (failure) throw failure;
  }

  function subscribe(client: number) {
    const window = deliveryWindow(client);
    const seeded = Promise.withResolvers<void>();
    const delivered = Promise.withResolvers<void>();
    const drained = Promise.withResolvers<void>();
    const socket = new WebSocket(address);
    sockets.push(socket);
    const send = (kind: string) => socket.send(JSON.stringify({ kind, paths: window.paths }));
    socket.onopen = () => send("tag.subscribe");
    socket.onerror = () => fail(Error("WebSocket error on client " + client));
    socket.onclose = () => fail(Error("Disconnected client " + client));
    socket.onmessage = event => {
      const now = Date.now();
      try {
        const message = JSON.parse(event.data);
        if (message.kind === "pong") return drained.resolve();
        assert.equal(message.kind, "tag.update", message.code ?? message.kind);
        window.record(message, now);
        if (window.counts.seeds === width && !window.counts.received) seeded.resolve();
        if (window.complete()) delivered.resolve();
      } catch (error) {
        fail(error as Error);
      }
    };
    function drain() {
      send("tag.unsubscribe");
      socket.send(JSON.stringify({ kind: "ping" }));
      return drained.promise;
    }
    return { window, seeded: seeded.promise, delivered: delivered.promise, drain };
  }

  try {
    const participants = Array.from({ length: clients }, (_, index) => subscribe(index));
    await waitFor(Promise.all(participants.map(client => client.seeded)));
    async function finish() {
      // An intentionally missing terminal must still yield a diagnostic report.
      await waitFor(Promise.race([
        Promise.all(participants.map(client => client.delivered)),
        once(AbortSignal.timeout(10_000), "abort"),
      ]));
      await waitFor(Promise.all(participants.map(client => client.drain())));
      return deliveryReport(participants.map(client => client.window));
    }
    return { finish, close };
  } catch (error) {
    close();
    throw error;
  }
}
