import assert from "node:assert/strict";
import { summarizeDisplay } from "./capacity_browser.ts";

const samples = [10_000, 4, 9, 7, 6, 3, 2, 8, 1, 5].map((latencyMs, sequence) => ({ sequence, latencyMs }));
const result = summarizeDisplay(samples, true);
assert(result.complete);
assert.deepEqual(result.displayed, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
assert.deepEqual(result.missing, []);
assert.deepEqual(result.latencyMs, [4, 9, 7, 6, 3, 2, 8, 1, 5]);
assert.deepEqual([result.p50Ms, result.p95Ms, result.p99Ms, result.maxMs], [5, 9, 9, 9]);

const missing = summarizeDisplay(samples.toSpliced(2, 1), true);
assert.deepEqual(missing.missing, [2]);
assert(!missing.complete);
assert(!summarizeDisplay(samples.toSpliced(3, 2, samples[4], samples[3]), true).complete);
assert(!summarizeDisplay(samples.toSpliced(4, 0, samples[3]), true).complete);
assert(!summarizeDisplay(samples.with(2, { sequence: 2, latencyMs: -1 }), true).complete);
assert(!summarizeDisplay(samples, false).complete);
assert(!summarizeDisplay(samples, true, 1).complete);
assert.equal(summarizeDisplay([], false).p50Ms, null);
console.log("PASS · browser sequence, quality, timing and percentile checks");
