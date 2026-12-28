import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { cpus, release, tmpdir, totalmem } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { withCapacityBrowser } from "./capacity_browser.ts";
import { capacityClients } from "./capacity_clients.ts";

const windows = process.platform === "win32";
const executable = resolve(process.env.CARGO_TARGET_DIR ?? "target", "debug", "examples",
  windows ? "capacity.exe" : "capacity");

function configure(work: string) {
  const project = join(work, "projects", "capacity");
  mkdirSync(join(project, "views"), { recursive: true });
  writeFileSync(join(project, "project.toml"), 'schema_version = 1\nname = "capacity"\n');
  const children = Array.from({ length: 20 }, (_, index) => index * 9)
    .filter(index => index % 20 < 16).slice(0, 12).map(index => ({
      id: "value-" + index, kind: "ValueDisplay", props: { format: "auto" }, children: [],
      bindings: [{ prop: "value", source: { kind: "tag", path: "station1/tag" + index } }],
    }));
  writeFileSync(join(project, "views", "overview.json"), JSON.stringify({
    id: "overview", title: "Station 1", schema_version: 1,
    root: { id: "root", kind: "Container", props: { direction: "column", gap: 8 }, bindings: [], children },
  }));
}

function resources(pid: number) {
  if (!windows) return null;
  return JSON.parse(execFileSync("pwsh.exe", ["-NoProfile", "-NonInteractive", "-Command",
    "$p = Get-Process -Id " + pid + " -ErrorAction Stop; " +
    "[pscustomobject]@{cpuMs=$p.TotalProcessorTime.TotalMilliseconds;rssBytes=$p.WorkingSet64;" +
    "peakRssBytes=$p.PeakWorkingSet64;privateBytes=$p.PrivateMemorySize64} | ConvertTo-Json -Compress",
  ], { windowsHide: true, encoding: "utf8" })) as {
    cpuMs: number; rssBytes: number; peakRssBytes: number; privateBytes: number;
  };
}

async function trial(clients: number, browser: boolean) {
  const work = mkdtempSync(join(tmpdir(), "openwebhmi-capacity-"));
  try {
    configure(work);
    const signal = AbortSignal.timeout(90_000);
    const child = spawn(executable, [], {
      cwd: work, windowsHide: true, stdio: ["pipe", "pipe", "inherit"],
      env: { SystemRoot: process.env.SystemRoot, PATH: process.env.PATH, TEMP: work, TMP: work },
    });
    const exited = new Promise<number | null>(resolve => child.once("close", resolve));
    child.on("error", error => console.error(error.message));
    const terminate = () => child.kill();
    signal.addEventListener("abort", terminate, { once: true });
    const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
    async function read(kind: string) {
      const line = await lines.next();
      assert(!line.done, "Gateway stopped before " + kind);
      const message = JSON.parse(line.value);
      assert(message.kind === kind, "Unexpected gateway message");
      return message;
    }
    try {
      const { url, token } = await read("ready");
      assert(child.pid);
      const pid = child.pid;
      const probe = await capacityClients({ url, token, clients, signal });
      try {
        const result: {
          before?: ReturnType<typeof resources>;
          source?: Record<string, unknown>;
          delivery?: Awaited<ReturnType<typeof probe.finish>>;
        } = {};
        const run = async () => {
          result.before = resources(pid);
          child.stdin.write("start\n");
          result.source = await read("done");
          result.delivery = await probe.finish();
        };
        const display = browser ? await withCapacityBrowser({ url, token, work }, run) : await run();
        const after = resources(pid);
        child.stdin.end("stop\n");
        assert.equal(await exited, 0);
        const { before, source, delivery } = result;
        assert(source && delivery);
        const ok = source.connections === clients + Number(browser) &&
          typeof source.seed_dropped === "number" && source.published === 18000 && source.final_mismatches === 0 &&
          source.dropped === 0 && source.history_admitted === 1800 && source.history_rows === 2000 &&
          source.history_complete === true && source.history_gaps === 0 && source.history_mismatches === 0 &&
          delivery.ok && (!browser || display?.complete === true);
        return { clients, ok, source, delivery, display, gateway: { before, after } };
      } finally {
        probe.close();
      }
    } finally {
      signal.removeEventListener("abort", terminate);
      if (child.exitCode === null) terminate();
      await exited;
    }
  } finally {
    rmSync(work, { recursive: true, force: true, maxRetries: 5 });
  }
}

const mode = process.argv.slice(2);
assert(mode.length === 0 || (mode.length === 1 && mode[0] === "--browser"),
  "Usage: node scripts/verify_capacity.ts [--browser]");
const trials = [];
for (const clients of mode.length ? [20] : [1, 5, 20]) {
  console.error("Measuring", clients, "clients", mode[0] ?? "");
  trials.push(await trial(clients, Boolean(mode.length)));
}
console.log(JSON.stringify({
  fixture: "nine-station-v1", build: "debug", node: process.version, platform: process.platform,
  release: release(), arch: process.arch, cpu: cpus()[0].model, threads: cpus().length,
  memoryBytes: totalmem(), trials,
}, null, 2));
if (!trials.every(result => result.ok)) process.exitCode = 1;
