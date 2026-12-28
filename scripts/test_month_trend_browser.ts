import assert from "node:assert/strict";
import { checkMonthTrace } from "./month_trend_browser.ts";

// Constant good readings give a known midline, even with outliers in missing buckets.
const points = Array.from({ length: 500 }, (_, index) => ({
  ts_ms: 1_700_000_000_000 + index * 5_184_000,
  value: index === 120 || index === 370 ? 999 : 8,
  quality: index === 120 ? "bad" as const : index === 370 ? "stale" as const : "good" as const,
}));
const trace = points.flatMap((point, index) => {
  if (point.quality !== "good") return [];
  const position = (48 + 1.308 * index).toFixed(3) + " 125";
  return [index === 0 || index === 121 || index === 371 ? "M " + position + " h 0" : "L " + position];
}).join(" ");
const markers = "M 204.96 232 v -13 M 531.96 232 v -13";
const result = checkMonthTrace(points, trace, markers);
assert.deepEqual([result.buckets, result.plotted, result.segments, result.gaps], [500, 498, 3, 2]);
assert.throws(() => checkMonthTrace(points, trace.replace("M 206.268", "L 206.268"), markers), /connection/);
assert.throws(() => checkMonthTrace(points, trace.replace("48.000", "49.000"), markers), /timestamp/);
assert.throws(() => checkMonthTrace(points, trace.replace("125", "124"), markers), /value/);
assert.throws(() => checkMonthTrace(points, trace, markers.replace("531.96", "533")), /gap/);
assert.throws(() => checkMonthTrace(points.with(120, points[119]), trace, markers), /timestamp/);
assert.throws(() => checkMonthTrace(points.with(370, { ...points[370], quality: "good" }), trace, markers), /quality/);
console.log("PASS · month trend positions, quality and gap checks");
