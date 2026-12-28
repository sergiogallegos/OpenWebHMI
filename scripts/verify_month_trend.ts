/** Run a fresh historian process per read so the seed and previous peaks cannot affect RSS. */
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { cpus, release, tmpdir, totalmem } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { resources } from "./capacity_resources.ts";

const executable = resolve(process.env.CARGO_TARGET_DIR ?? "target", "debug", "examples",
  process.platform === "win32" ? "month_trend.exe" : "month_trend");
const options = process.argv.slice(2);
assert(!options.length || (options.length === 1 && options[0] === "--browser"),
  "Usage: node scripts/verify_month_trend.ts [--browser]");

type Point = { ts_ms: number; value: number; quality: "good" | "bad" | "stale" };
type Report = { kind: string; rows: number; elapsed_ms: number; bytes: number; points?: Point[] };

function validate(report: Report, kind: string) {
  assert.equal(report.kind, kind);
  assert.equal(report.rows, 2_592_000);
  assert(Number.isFinite(report.elapsed_ms) && report.elapsed_ms >= 0 && report.bytes > 0);
}

async function measure(work: string) {
  const child = spawn(executable, ["query"], {
    cwd: work, windowsHide: true, stdio: ["pipe", "pipe", "inherit"],
    timeout: 180_000,
  });
  const exited = new Promise<number | null>(resolve => child.once("close", resolve));
  child.on("error", error => console.error(error.message));
  try {
    const lines = createInterface({ input: child.stdout });
    const line = await lines[Symbol.asyncIterator]().next();
    assert(!line.done && child.pid, "Historian exited before reporting the query");
    const snapshot = resources(child.pid);
    child.stdin.end("stop\n");
    assert.equal(await exited, 0);
    const report: Report = JSON.parse(line.value);
    validate(report, "query");
    assert(report.points && report.points.length === 500);
    return { points: report.points, elapsedMs: report.elapsed_ms, snapshot };
  } finally {
    if (child.exitCode === null) child.kill();
    await exited;
  }
}

const work = mkdtempSync(join(tmpdir(), "openwebhmi-month-"));
try {
  console.error("Seeding 30 days at 1 Hz");
  const seed: Report = JSON.parse(execFileSync(executable, ["seed"], {
    cwd: work, encoding: "utf8", windowsHide: true, timeout: 180_000,
  }));
  validate(seed, "seed");
  const trials = [];
  let baseline: Point[] | undefined;
  for (let index = 1; index <= 3; index++) {
    console.error("Reading month", index);
    const { points, ...metrics } = await measure(work);
    baseline ??= points;
    assert.deepEqual(points, baseline);
    trials.push(metrics);
  }
  assert(baseline);
  const display = options.length
    ? await (await import("./month_trend_browser.ts")).verifyMonthTrend(baseline)
    : undefined;
  console.log(JSON.stringify({
    fixture: "month-trend-v1", build: "debug", node: process.version,
    platform: process.platform, release: release(), arch: process.arch,
    cpu: cpus()[0].model, threads: cpus().length, memoryBytes: totalmem(),
    seed, trials, outputPoints: baseline.length, display,
  }, null, 2));
} finally {
  rmSync(work, { recursive: true, force: true, maxRetries: 5 });
}
