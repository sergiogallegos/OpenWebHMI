import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { join } from "node:path";
import { withChrome } from "./headless_chrome.ts";

type Bucket = { ts_ms: number; value: number; quality: "good" | "bad" | "stale" };
const startMs = 1_700_000_000_000;
const interval = 5_184_000;
const endMs = startMs + 500 * interval;

/** Check the entire SVG, including transitions out of each missing interval. */
export function checkMonthTrace(points: Bucket[], trace: string, markers: string) {
  assert.equal(points.length, 500);
  for (const [index, point] of points.entries()) {
    const quality = index === 120 ? "bad" : index === 370 ? "stale" : "good";
    assert.equal(point.ts_ms, startMs + index * interval, "Unexpected timestamp at bucket " + index);
    assert.equal(point.quality, quality, "Unexpected quality at bucket " + index);
    assert(Number.isFinite(point.value));
  }
  const values = points.filter(point => point.quality === "good").map(point => point.value);
  const min = Math.min(...values);
  const max = Math.max(...values);
  const range = min === max ? 2 : (max - min) * 1.16;
  const lines = trace.split(" ");
  const gaps = markers.split(" ");
  let line = 0;
  let gap = 0;
  let segments = 0;
  for (const [index, point] of points.entries()) {
    // Trend uses a 720 × 260 viewBox with the plot at (48, 18) to (702, 232).
    const x = 48 + 654 * (point.ts_ms - startMs) / (endMs - startMs);
    if (point.quality !== "good") {
      assert.equal(gaps[gap++], "M");
      assert(Math.abs(Number(gaps[gap++]) - x) < 1e-6, "Misplaced gap at bucket " + index);
      assert.deepEqual(gaps.slice(gap, gap + 3), ["232", "v", "-13"]);
      gap += 3;
      continue;
    }
    const move = index === 0 || points[index - 1].quality !== "good";
    assert.equal(lines[line++], move ? "M" : "L", "Unexpected connection at bucket " + index);
    assert(Math.abs(Number(lines[line++]) - x) < 1e-6, "Misplaced timestamp at bucket " + index);
    const y = 125 - 214 * (point.value - (min + max) / 2) / range;
    assert(Math.abs(Number(lines[line++]) - y) < 1e-6, "Misplaced value at bucket " + index);
    if (move) {
      assert.deepEqual(lines.slice(line, line + 2), ["h", "0"]);
      line += 2;
      segments++;
    }
  }
  assert.equal(line, lines.length);
  assert.equal(gap, gaps.length);
  return { buckets: points.length, plotted: values.length, segments, gaps: points.length - values.length,
    startMs, endMs };
}

async function trendBundle() {
  const root = join(import.meta.dirname, "..", "apps", "runtime-web");
  const vite = createRequire(join(root, "package.json"))("vite");
  const entry = vite.normalizePath(join(root, "month-trend-entry.js"));
  const result = await vite.build({
    root, logLevel: "error",
    define: { "process.env.NODE_ENV": JSON.stringify("production") },
    build: { write: false, lib: { entry, formats: ["iife"], name: "MonthTrend" } },
    plugins: [{
      name: "month-trend-entry",
      resolveId(id: string) { if (vite.normalizePath(id) === entry) return entry; },
      load(id: string) {
        if (vite.normalizePath(id) !== entry) return;
        return `
          import { createElement } from "react";
          import { createRoot } from "react-dom/client";
          import { Trend } from "../../packages/component-library/src/components/Trend.tsx";
          export function mount(points, end) {
            Date.now = () => end;
            const props = { ...Trend.defaultProps, tagPaths: ["Monthly average"], windowSeconds: 2592000, maxPoints: 500 };
            const context = { mode: "runtime", onReadHistory: async () => points };
            createRoot(document.body).render(createElement(Trend.Render, { props, bindings: {}, context }));
          }
        `;
      },
    }],
  });
  const output = Array.isArray(result) ? result[0].output : result.output;
  const chunk = output.find((item: { type: string }) => item.type === "chunk");
  assert(chunk?.code, "Missing production Trend bundle");
  return chunk.code as string;
}

/** Replay measured averages in isolation. Trend itself requests raw history. */
export async function verifyMonthTrend(points: Bucket[]) {
  const bundle = await trendBundle();
  const history = points.map(({ ts_ms, quality, value }) => ({ ts_ms, quality, value: { type: "real", value } }));
  let report: ReturnType<typeof checkMonthTrace> & { chrome: string } | undefined;
  await withChrome(async ({ evaluate, version }) => {
    await evaluate(bundle + "\nMonthTrend.mount(" + JSON.stringify(history) + ", " + endMs + ")");
    const rendered = await evaluate<{ trace: string; markers: string }>(`new Promise((resolve, reject) => {
      const check = () => {
        const section = document.querySelector('section[aria-label="Trend"]');
        if (!section || section.querySelector('[role=status]')) return;
        const chart = section.querySelector('svg[aria-label="Trend chart"]');
        if (!chart?.checkVisibility() || !chart.getBoundingClientRect().width) return;
        resolve({
          trace: chart.querySelector('path:not([stroke-dasharray])').getAttribute("d"),
          markers: chart.querySelector('path[stroke-dasharray]').getAttribute("d")
        });
        observer.disconnect();
      };
      const observer = new MutationObserver(check);
      observer.observe(document.body, { subtree: true, childList: true, attributes: true });
      AbortSignal.timeout(15000).onabort = () => reject(Error("Missing rendered month trend"));
      check();
    })`);
    report = { chrome: version, ...checkMonthTrace(points, rendered.trace, rendered.markers) };
  });
  assert(report);
  return report;
}
