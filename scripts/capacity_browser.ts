import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { join } from "node:path";
import { withChrome } from "./headless_chrome.ts";

type Fixture = { url: string; token: string; work: string };
type Sample = { sequence: number; latencyMs: number };
const path = "station1/tag0";

export function summarizeDisplay(samples: Sample[], finalGood: boolean, unavailableFrames = 0) {
  const expected = Array.from({ length: 10 }, (_, index) => index);
  const displayed = samples.map(sample => sample.sequence);
  const missing = expected.filter(sequence => !displayed.includes(sequence));
  // The initial zero predates browser startup and is not a timed transition.
  const latencyMs = samples.slice(1).map(sample => sample.latencyMs);
  const sorted = [...latencyMs].sort((left, right) => left - right);
  const percentile = (fraction: number) => sorted[Math.ceil(fraction * sorted.length) - 1] ?? null;
  return {
    path, displayed, missing, finalGood, unavailableFrames, latencyMs,
    complete: finalGood && unavailableFrames === 0 && displayed.length === expected.length &&
      displayed.every((sequence, index) => sequence === expected[index]) &&
      latencyMs.every(value => Number.isFinite(value) && value >= 0),
    p50Ms: percentile(0.5), p95Ms: percentile(0.95), p99Ms: percentile(0.99), maxMs: sorted.at(-1) ?? null,
  };
}

/** Gateway timestamp to a rendering opportunity in the same host's headless Chrome. */
export async function withCapacityBrowser(fixture: Fixture, runSource: () => Promise<void>) {
  assert.match(fixture.url, /^ws:\/\/127\.0\.0\.1:\d+$/);
  const root = join(import.meta.dirname, "..", "apps", "runtime-web");
  const vite = createRequire(join(root, "package.json"))("vite");
  const config = {
    root, logLevel: "error",
    build: { outDir: join(fixture.work, "web") },
    define: { "import.meta.env.VITE_GATEWAY_URL": JSON.stringify(fixture.url) },
  };
  await vite.build(config);
  const server = await vite.preview({
    ...config, preview: { host: "127.0.0.1", port: 0, strictPort: true, open: false },
  });
  try {
    const origin = "http://127.0.0.1:" + server.httpServer.address().port;
    let report: ReturnType<typeof summarizeDisplay> & { chrome: string } | undefined;
    await withChrome(async ({ call, evaluate, receive, version }) => {
      await call("Page.addScriptToEvaluateOnNewDocument", { source: `
        if (location.origin === ${JSON.stringify(origin)}) {
          localStorage.setItem("openwebhmi.sessionToken", ${JSON.stringify(fixture.token)});
          localStorage.setItem("openwebhmi.identity", JSON.stringify({ name: "viewer", roles: ["Viewer"] }));
        }
      ` });
      await call("Network.enable");
      const subscribed = receive((event: { method?: string; params?: { response?: { payloadData?: string } } }) => {
        if (event.method !== "Network.webSocketFrameSent") return false;
        const frame = JSON.parse(event.params?.response?.payloadData ?? "{}");
        return frame.kind === "tag.subscribe" && frame.paths.includes(path);
      });
      const loaded = receive(event => event.method === "Page.loadEventFired");
      await call("Page.navigate", { url: origin + "/?project=capacity&view=overview" });
      await Promise.all([loaded, subscribed]);
      await call("Network.disable");
      // The ValueDisplay title contains the exact tag.update.ts that produced
      // the visible number. Avoid pairing a newer socket frame with stale DOM.
      await evaluate(`new Promise((ready, reject) => {
        const samples = [];
        let done = false;
        let finalGood = false;
        let unavailableFrames = 0;
        let finish;
        window.capacityResult = new Promise(resolve => { finish = resolve; });
        window.endCapacity = () => {
          done = true;
          AbortSignal.timeout(10000).onabort = () => finish({ samples, finalGood, unavailableFrames });
          return window.capacityResult;
        };
        AbortSignal.timeout(15000).onabort = () => reject(Error("Missing visible station display"));
        function sample() {
          const output = document.querySelector('output[aria-label="Value display"]');
          const bounds = output?.getBoundingClientRect();
          const visible = output?.checkVisibility() && bounds.top >= 0 && bounds.bottom <= innerHeight &&
            bounds.left >= 0 && bounds.right <= innerWidth && !document.hidden;
          const value = output?.querySelector("span")?.textContent;
          const sequence = Number(value);
          const timestamp = Date.parse(output?.title.slice("good @ ".length));
          const good = Boolean(visible && output.dataset.quality === "good" && value &&
            Number.isInteger(sequence) && Number.isFinite(timestamp));
          finalGood = good && sequence === 9;
          if (!samples.length && good && sequence === 0 &&
              document.querySelectorAll('output[data-quality="good"]').length === 12) {
            ready(true);
          } else if (!samples.length) {
            requestAnimationFrame(sample);
            return;
          }
          if (!good) unavailableFrames++;
          if (good && samples.length < 11 && samples.at(-1)?.sequence !== sequence) {
            samples.push({ sequence, latencyMs: Date.now() - timestamp });
          }
          if (done && finalGood) finish({ samples, finalGood, unavailableFrames });
          else requestAnimationFrame(sample);
        }
        requestAnimationFrame(sample);
      })`);
      await runSource();
      const result = await evaluate<{ samples: Sample[]; finalGood: boolean; unavailableFrames: number }>(
        "window.endCapacity()",
      );
      report = { chrome: version, ...summarizeDisplay(result.samples, result.finalGood, result.unavailableFrames) };
    });
    assert(report);
    return report;
  } finally {
    await server.close();
  }
}
