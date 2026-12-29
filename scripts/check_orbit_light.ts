import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { withChrome } from "./headless_chrome.ts";

const url = pathToFileURL(
  resolve(process.argv[2] ?? "apps/website/.demo/cnc.html"),
).href;

await withChrome(async ({ call, evaluate, receive, version }) => {
  await call("Network.enable");
  await call("Network.setBlockedURLs", {
    urls: ["http://*", "https://*", "ws://*", "wss://*"],
  });
  const paint = () =>
    evaluate(
      "new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => done(true))))",
    );
  const click = async (label: string) => {
    await evaluate(
      "[...document.querySelectorAll('button')].find(button => button.textContent.includes(" +
        JSON.stringify(label) +
        ")).click()",
    );
    await paint();
  };
  const capture = async (name: string) => {
    const result = await call<{ data: string }>("Page.captureScreenshot", {
      format: "png",
    });
    writeFileSync(
      "apps/website/public/screenshots/cnc-" + name + ".png",
      Buffer.from(result.data, "base64"),
    );
  };
  for (const [width, height] of [
    [1440, 900],
    [1366, 768],
    [1024, 768],
    [768, 1024],
    [390, 844],
    [320, 640],
  ]) {
    await call("Emulation.setDeviceMetricsOverride", {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    });
    const loaded = receive(
      (message) => message.method === "Page.loadEventFired",
    );
    await call("Page.navigate", { url });
    await loaded;
    await paint();
    assert.match(
      await evaluate<string>(
        "document.querySelector('.code .active').textContent",
      ),
      /N30/,
    );
    const palette =
      await evaluate<boolean>(`['.nc','.readout','.graphics'].every(selector => {
      const surface = getComputedStyle(document.querySelector(selector)).backgroundColor;
      return surface.startsWith('rgb(') && surface.match(/\\d+/g).every(channel => Number(channel) >= 210);
    })`);
    assert.ok(palette, "The three readout surfaces use the light CNC palette");
    const fits = () =>
      evaluate<boolean>(`document.documentElement.scrollWidth <= innerWidth &&
      [...document.querySelectorAll('section,button,.code div')].every(el => el.scrollWidth <= el.clientWidth + 1)`);
    assert.ok(await fits(), width + " program");
    const deckTop = () =>
      evaluate<number>(
        "document.querySelector('.deck').getBoundingClientRect().top",
      );
    const programTop = await deckTop();
    if (width === 1440) await capture("orbit");
    await click("Feed Hold");
    assert.match(
      await evaluate<string>("document.querySelector('.ribbon').innerText"),
      /Feed hold/,
    );
    await click("TOP");
    assert.equal(
      await evaluate(
        "document.querySelector('.graphics [aria-pressed=true]').textContent",
      ),
      "TOP",
    );
    await click("ISO");
    await click("MDI");
    if (width >= 1024)
      assert.equal(
        await deckTop(),
        programTop,
        "Mode change moves the control deck",
      );
    await evaluate(
      "document.querySelector('input[aria-label=\"MDI block\"]').focus()",
    );
    await call("Input.insertText", { text: "G00 X50" });
    await paint();
    assert.ok(await fits(), width + " MDI");
    if (width === 1440) await capture("mdi");
    await click("Enter");
    assert.equal(
      await evaluate("document.querySelector('.axis output').textContent"),
      "50.000",
    );
    await click("Reset");
    await call("Input.dispatchKeyEvent", {
      type: "keyDown",
      key: "Tab",
      windowsVirtualKeyCode: 9,
    });
    assert.ok(
      await evaluate("document.activeElement.matches(':focus-visible')"),
    );
  }
  console.log(
    version,
    "Orbit 03 light panel, program, hold, TOP, MDI and keyboard at six widths passed",
  );
});
