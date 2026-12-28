/** Deterministic controls for scripts/capacity_clients.ts. Run with Node 24 --test. */
import assert from "node:assert/strict";
import { test } from "node:test";
import { deliveryReport, deliveryWindow } from "./capacity_clients.ts";

function update(index: number, sequence: number) {
  const slot = index % 20;
  const value = slot === 19 ? { type: "string", value: "value-" + sequence }
    : slot >= 16 ? { type: "bool", value: Boolean(sequence & 1) }
    : { type: "int", value: sequence };
  return {
    path: `station${index % 9 + 1}/tag${index}`,
    ts: 2_000_000, driver_ts_ms: 1_700_000_000_000 + sequence, quality: "good", value,
  };
}

function collect(client: number, corrupt = false) {
  const window = deliveryWindow(client);
  const start = 500 * (client % 4);
  for (let offset = 0; offset < 500; offset++) {
    const index = start + offset;
    const seed = update(index, 0);
    window.record(seed, seed.ts + 1_000_000);
    for (let round = 1; round <= 9; round++) {
      let sequence = round;
      if (corrupt) {
        // Preserve the overall count while losing one sample and repeating another.
        if (offset === 0 && round === 3) sequence = 2;
        // Equal boolean values cannot reveal this swap without an independent sequence.
        if (offset === 16 && (round === 1 || round === 3)) sequence = 4 - round;
      }
      const sample = update(index, sequence);
      if (corrupt && offset === 17 && round === 9) sample.quality = "bad";
      if (corrupt && offset === 19 && round === 2) sample.value.value = "wrong";
      const latency = client * 4500 + offset * 9 + round;
      window.record(sample, sample.ts + latency);
    }
  }
  return window;
}

test("four 500-path windows wrap at client five and aggregate nearest ranks exclude seeds", () => {
  const windows = Array.from({ length: 20 }, (_, client) => collect(client));
  const report = deliveryReport(windows);
  assert(report.ok && windows.every(window => window.complete()));
  assert.equal(report.seeds, 10_000);
  assert.equal(report.received, 90_000);
  assert.equal(report.expected, 90_000);
  assert.deepEqual(report.latencyMs, { p50: 45_000, p95: 85_500, p99: 89_100 });
  assert.deepEqual(report.perClient[0].latencyMs, { p50: 2250, p95: 4275, p99: 4455 });
  assert.deepEqual(report.perClient.slice(0, 5).map(client => client.start), [0, 500, 1000, 1500, 0]);
  assert.equal(new Set(windows.flatMap(window => window.paths)).size, 2000);
  assert.deepEqual(windows[0].paths, windows[4].paths);
});

test("equal delivery totals cannot mask a gap, duplicate, reorder, bad quality or corrupt value", () => {
  const report = deliveryReport([collect(0), collect(1, true)]);
  assert.equal(report.received, report.expected);
  assert(!report.ok && report.perClient[0].ok && !report.perClient[1].ok);
  assert.equal(report.gaps, 1);
  assert.equal(report.duplicates, 1);
  assert.equal(report.reordered, 2);
  assert.equal(report.badQuality, 1);
  assert.equal(report.wrongValues, 1);
  assert.equal(report.finalMismatches, 1);
});

test("a missing terminal and a delayed old duplicate both leave the wrong final state", () => {
  const window = deliveryWindow(0);
  for (let index = 0; index < 500; index++) {
    for (let sequence = 0; sequence <= 9; sequence++) {
      if (index === 0 && sequence === 9) continue;
      const sample = update(index, sequence);
      window.record(sample, sample.ts);
    }
  }
  const delayed = update(1, 8);
  window.record(delayed, delayed.ts);
  const report = deliveryReport([window]);
  assert(!window.complete() && !report.ok);
  assert.equal(report.finalMismatches, 2);
  assert.equal(report.gaps, 1);
  assert.equal(report.duplicates, 1);
});

test("rejects incorrect seeds, unknown paths, invalid sequence stamps and timestamps", () => {
  const window = deliveryWindow(0);
  const seed = update(0, 0);
  assert.throws(() => window.record(update(0, 1), seed.ts), /seed/);
  assert.throws(() => window.record({ ...seed, quality: "bad" }, seed.ts), /seed/);
  assert.throws(() => window.record(update(500, 0), seed.ts), /outside/);
  window.record(seed, seed.ts);
  assert.throws(() => window.record(update(0, 10), seed.ts));
  assert.throws(() => window.record({ ...update(0, 1), ts: 0 }, seed.ts), /timestamp/);
});

test("clock inversion preserves delivery evidence and excludes the invalid latency", () => {
  const window = deliveryWindow(0);
  const sample = update(0, 1);
  window.record(update(0, 0), sample.ts);
  window.record(sample, sample.ts - 1);
  const report = deliveryReport([window]);
  assert.equal(report.received, 1);
  assert.equal(report.clockInversions, 1);
  assert.equal(report.latencyMs.p50, null);
});
