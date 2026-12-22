/**
 * Build runtime-web with build:cell, then run node scripts/test_station_visuals.ts.
 * Requires Chrome or Chromium. Uses only an ephemeral loopback server and a new profile.
 */
import { strict as assert } from "node:assert";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";

const runtime = join(import.meta.dirname, "../apps/runtime-web");
const build = join(runtime, "build/automated-cell-1");
const fixture = join(runtime, "tests/station.html");
const references = join(runtime, "tests/station");
const artifacts = join(runtime, "build/station-diffs");
const update = process.argv[2] === "--update";
assert(process.argv.length === (update ? 3 : 2), "Only --update can replace approved PNGs");
assert(!update || !process.env.CI, "Review baseline updates locally");
const chrome = process.env.STATION_CHROME ?? (process.platform === "win32"
  ? join(process.env.ProgramFiles!, "Google/Chrome/Application/chrome.exe") : "google-chrome");

const assets = new Map(readdirSync(join(build, "assets")).map(file => [
  "/assets/" + file, join(build, "assets", file),
]));
assets.set("/tests/station.html", fixture);
assets.set("/automated-cell-1.html", join(build, "automated-cell-1.html"));
const server = createServer((request, response) => {
  const path = assets.get(request.url?.split("?")[0] ?? "");
  if (!path) return response.writeHead(404).end();
  const mime = path.endsWith(".html") ? "text/html" : path.endsWith(".css") ? "text/css" : "text/javascript";
  response.setHeader("Content-Type", mime + "; charset=utf-8");
  response.end(readFileSync(path));
});

async function launch() {
  const profile = mkdtempSync(join(tmpdir(), "station-chrome-"));
  const child = spawn(chrome, [
    "--headless", "--disable-gpu", "--disable-background-networking", "--no-first-run",
    "--force-color-profile=srgb", "--remote-debugging-port=0", "--user-data-dir=" + profile,
    ...(process.env.STATION_SINGLE_PROCESS === "1" ? ["--single-process", "--in-process-gpu"] : []),
    "about:blank",
  ], { stdio: ["ignore", "ignore", "pipe"], windowsHide: true });
  const deadline = AbortSignal.timeout(90_000);
  deadline.addEventListener("abort", () => child.kill());
  const exited = once(child, "exit");
  let socket: WebSocket | undefined;
  try {
    const ready = new Promise<string>((resolve, reject) => {
      const lines = createInterface({ input: child.stderr });
      lines.on("line", line => {
        const port = line.match(/DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)/);
        if (port) resolve(port[1]);
      });
      lines.on("close", () => reject(new Error("Chrome exited before it was ready")));
    });
    const port = await Promise.race([ready, exited.then(() => { throw Error("Chrome exited"); })]);
    const endpoint = "http://127.0.0.1:" + port;
    const { Browser } = await (await fetch(endpoint + "/json/version")).json();
    console.log(Browser);
    const page = await (await fetch(endpoint + "/json/new?about:blank", { method: "PUT" })).json();
    socket = new WebSocket(page.webSocketDebuggerUrl);
    await once(socket, "open");
    const browser = socket;
    let sequence = 0;
    function receive<Result>(matches: (message: { id?: number; method?: string }) => boolean) {
      return new Promise<Result>((resolve, reject) => {
        const onClose = () => reject(new Error("Chrome disconnected"));
        const listener = (event: MessageEvent) => {
          const message = JSON.parse(event.data);
          if (!matches(message)) return;
          browser.removeEventListener("message", listener);
          browser.removeEventListener("close", onClose);
          if (message.error) reject(new Error(message.error.message));
          else resolve(message.result);
        };
        browser.addEventListener("message", listener);
        browser.addEventListener("close", onClose, { once: true });
      });
    }
    function call<Result = void>(method: string, params = {}) {
      const id = ++sequence;
      const reply = receive<Result>(message => message.id === id);
      browser.send(JSON.stringify({ id, method, params }));
      return reply;
    }
    async function evaluate<Value = void>(expression: string) {
      const result = await call<{
        result: { value: Value };
        exceptionDetails?: { exception?: { description: string } };
      }>("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
      assert(!result.exceptionDetails, result.exceptionDetails?.exception?.description);
      return result.result.value;
    }
    await call("Page.enable");
    // Freeze the inspection and wall clocks in every new iframe. Leave layout frames real.
    await call("Page.addScriptToEvaluateOnNewDocument", { source: `
      window.Date = class extends Date {
        constructor(...args) { super(...(args.length ? args : [1704110400000])); }
        static now() { return 1704110400000; }
      };
      window.setInterval = () => 0;
    ` });
    await call("Emulation.setTimezoneOverride", { timezoneId: "UTC" });
    await call("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
    const address = server.address();
    assert(address && typeof address === "object");
    const base = "http://127.0.0.1:" + address.port;
    for (const mode of ["light", "dark"]) {
      await call("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: mode }] });
      const loaded = receive(message => message.method === "Page.loadEventFired");
      await call("Page.navigate", { url: base + "/tests/station.html?mode=" + mode });
      await loaded;
      const result = await evaluate<string>("window.stationChecks");
      assert.match(result, /^Passed all [1-9][0-9]* sizes$/, result);
      console.log(mode, result);
      for (const [width, height, state] of [
        [1920, 1080, "running"], [768, 1024, "stopped"], [390, 844, "alarm"],
      ] as const) {
        await call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
        await evaluate(`window.stationSample(${width}, ${height}, "${state}")`);
        const snapshot = (await call<{ data: string }>("Page.captureScreenshot", { format: "png" })).data;
        const name = `light-${width}-${state}.png`;
        const path = join(references, name);
        if (update && mode === "light") {
          mkdirSync(references, { recursive: true });
          writeFileSync(path, Buffer.from(snapshot, "base64"));
          console.log("Updated", name);
          continue;
        }
        assert(existsSync(path), "Missing station baseline " + name);
        const baseline = readFileSync(path, "base64");
        const comparison = await evaluate<{ failed: boolean; percent: number; diff: string }>(
          `window.compareScreens("${baseline}", "${snapshot}")`,
        );
        console.log(name, comparison.percent + "% changed");
        if (comparison.failed) {
          console.error("Station screenshot drift exceeds 0.5%:", name);
          mkdirSync(artifacts, { recursive: true });
          writeFileSync(join(artifacts, name), Buffer.from(snapshot, "base64"));
          writeFileSync(join(artifacts, "diff-" + name), Buffer.from(comparison.diff, "base64"));
          process.exitCode = 1;
        }
      }
    }
  } finally {
    socket?.close();
    child.kill();
    await exited;
    rmSync(profile, { recursive: true, force: true, maxRetries: 3 });
  }
}

try {
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  await launch();
} finally {
  server.close();
  server.closeAllConnections();
}
