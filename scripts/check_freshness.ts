/** Browser checks for the isolated gateway and Modbus fixtures in verify_freshness.ts. */
import { strict as assert } from "node:assert";
import { createRequire } from "node:module";
import { join } from "node:path";
import { withChrome } from "./headless_chrome.ts";

type Fixture = {
  work: string;
  username: string;
  password: string;
  restartFrozen(): Promise<string>;
  freeze(): Promise<void>;
  release(): Promise<void>;
  loseSource(): Promise<void>;
};

type Quality = "unavailable" | "good" | "stale" | "bad";

export async function runBrowser(fixture: Fixture) {
  const url = await fixture.restartFrozen();
  assert.match(url, /^ws:\/\/127\.0\.0\.1:\d+$/);
  const root = join(import.meta.dirname, "..", "apps", "runtime-web");
  const vite = createRequire(join(root, "package.json"))("vite");
  const config = {
    root,
    logLevel: "error",
    build: { outDir: join(fixture.work, "web") },
    define: { "import.meta.env.VITE_GATEWAY_URL": JSON.stringify(url) },
  };
  await vite.build(config);
  const server = await vite.preview({
    ...config,
    preview: { host: "127.0.0.1", port: 0, strictPort: true, open: false },
  });
  try {
    const port = server.httpServer.address().port;
    await withChrome(async ({ call, evaluate, receive, version }) => {
      const loaded = receive((message) => message.method === "Page.loadEventFired");
      await call("Page.navigate", {
        url: `http://127.0.0.1:${port}/?project=freshness&view=home`,
      });
      await loaded;
      const until = (condition: string, description: string) =>
        evaluate(`new Promise((resolve, reject) => {
          const check = () => {
            if (${condition}) { observer.disconnect(); resolve(true); }
          };
          const observer = new MutationObserver(check);
          observer.observe(document.body, { subtree: true, attributes: true, childList: true, characterData: true });
          AbortSignal.timeout(15000).onabort = () => {
            observer.disconnect();
            reject(Error(${JSON.stringify(description)} + ": " + document.body.innerText.slice(0, 300)));
          };
          check();
        })`);
      await until("document.querySelector('form input[type=password]')", "Missing sign-in form");
      const credentials = JSON.stringify([fixture.username, fixture.password]);
      await evaluate(`(() => {
        const form = document.querySelector("form");
        const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
        form.querySelectorAll("input").forEach((field, index) => {
          set.call(field, ${credentials}[index]);
          field.dispatchEvent(new Event("input", { bubbles: true }));
        });
        form.requestSubmit();
      })()`);

      async function readings(periodic: Quality, reference: Quality) {
        // Wait for the live bindings, then check the actual text separately from quality metadata.
        await until(
          `[...document.querySelectorAll('output[aria-label="Value display"]')].map(
            node => node.dataset.quality
          ).join(",") === "${periodic},${reference}"`,
          `Expected ${periodic} and ${reference}`,
        );
        const rendered = await evaluate(`(() => {
          const displays = document.querySelectorAll('output[aria-label="Value display"]');
          const widgets = [
            ...displays,
            document.querySelector('[aria-label="Gauge"]'),
            document.querySelector('[aria-label="Progress bar"]'),
            document.querySelector('[role="status"][aria-label^="Indicator "]')
          ];
          return widgets.map(node => [node?.dataset.quality, node?.textContent.trim()]);
        })()`);
        const display = (quality: Quality) => [
          quality,
          quality === "unavailable" ? "--UNAVAILABLE" : quality === "good" ? "0" : "0" + quality.toUpperCase(),
        ];
        const widget = (good: string) => [periodic, periodic === "good" ? good : periodic.toUpperCase()];
        assert.deepEqual(rendered, [
          display(periodic), display(reference), widget("0"), widget("0%"), widget("0"),
        ]);
      }

      await readings("unavailable", "unavailable");
      await fixture.release();
      await readings("good", "good");
      await fixture.freeze();
      await readings("stale", "good");
      await fixture.release();
      await readings("good", "good");
      await fixture.loseSource();
      await readings("bad", "bad");
      console.log(version, "passed cold start, zero, expiry, unchanged recovery and source loss");
    });
  } finally {
    await server.close();
  }
}
