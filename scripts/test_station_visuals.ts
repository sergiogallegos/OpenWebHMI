/**
 * Build runtime-web with build:cell, then run node scripts/test_station_visuals.ts.
 * Requires Chrome or Chromium. Uses only an ephemeral loopback server and a new profile.
 */
import { strict as assert } from "node:assert";
import { withChrome } from "./headless_chrome.ts";
import { once } from "node:events";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";

const runtime = join(import.meta.dirname, "../apps/runtime-web");
const build = join(runtime, "build/automated-cell-1");
const fixture = join(runtime, "tests/station.html");
const references = join(runtime, "tests/station");
const artifacts = join(runtime, "build/station-diffs");
const update = process.argv[2] === "--update";
assert(process.argv.length === (update ? 3 : 2), "Only --update can replace approved PNGs");
assert(!update || !process.env.CI, "Review baseline updates locally");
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

try {
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  await withChrome(async ({ call, evaluate, receive, version }) => {
    console.log(version);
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
  });
} finally {
  server.close();
  server.closeAllConnections();
}
