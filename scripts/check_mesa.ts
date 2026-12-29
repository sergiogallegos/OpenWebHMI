import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { withChrome } from "./headless_chrome.ts";

await withChrome(async ({ call, receive, evaluate, version }) => {
  const url = pathToFileURL(
    resolve(process.argv[2] ?? "apps/website/.demo/mesa.html"),
  ).href;
  await call("Network.enable");
  await call("Network.setBlockedURLs", {
    urls: ["http://*", "https://*", "ws://*", "wss://*"],
  });
  async function frame() {
    await evaluate(
      "new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done(true))))",
    );
  }
  async function size(width: number, height: number) {
    await call("Emulation.setDeviceMetricsOverride", {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    });
    await frame();
  }
  async function shot(name: string) {
    const { data } = await call<{ data: string }>("Page.captureScreenshot", {
      format: "png",
    });
    writeFileSync(
      "apps/website/public/screenshots/mesa-" + name + ".png",
      Buffer.from(data, "base64"),
    );
  }
  const loaded = receive((m) => m.method === "Page.loadEventFired");
  await call("Page.navigate", { url });
  await loaded;
  await frame();
  const body = () => evaluate<string>("document.body.innerText");
  const click = async (name: string) => {
    await evaluate(
      "[...document.querySelectorAll('button')].find(b=>b.innerText.includes(" +
        JSON.stringify(name) +
        ")).click()",
    );
    await frame();
  };
  await size(1920, 1080);
  await call("Input.dispatchKeyEvent", {
    type: "keyDown",
    key: "Tab",
    windowsVirtualKeyCode: 9,
  });
  assert.ok(await evaluate("document.activeElement.matches(':focus-visible')"));
  await click("Pump failover");
  await click("Pause");
  assert.match(await body(), /Reserve lost/);
  const before = await evaluate<number>("performance.now()");
  await click("+1 s");
  await click("+1 s");
  const latency = ((await evaluate<number>("performance.now()")) - before) / 2;
  await shot("overview");
  await click("Cooling");
  await click("P03");
  assert.match(await body(), /RunProof/);
  await shot("cooling");
  await click("Close");
  for (let step = 0; step < 13; step++) await click("+1 s");
  await click("Overview");
  assert.match(await body(), /Serving load/);
  assert.match(await body(), /zero spare/);
  await click("Events");
  await shot("events");
  const rows = () =>
    evaluate<number>("document.querySelectorAll('tbody tr').length");
  const count = await rows();
  await evaluate(
    "const role=document.querySelector('[aria-label=\"Preview role\"]');role.value='Viewer';role.dispatchEvent(new Event('change',{bubbles:true}))",
  );
  await frame();
  assert.ok(
    await evaluate(
      "[...document.querySelectorAll('button')].some(b=>b.innerText==='Acknowledge'&&b.disabled)",
    ),
  );
  for (const [width, height] of [
    [1920, 1080],
    [1366, 768],
    [768, 1024],
    [390, 844],
  ]) {
    await size(width, height);
    for (const label of [
      "Overview",
      "Cooling",
      "Halls",
      "Power",
      "Trends",
      "System",
      "Events",
    ]) {
      await click(label);
      assert.ok(
        await evaluate(
          "document.documentElement.scrollWidth<=innerWidth && document.querySelector('header').getBoundingClientRect().bottom<=innerHeight && [...document.querySelectorAll('.pump')].every(b=>b.getBoundingClientRect().right<=innerWidth && b.lastElementChild.getBoundingClientRect().right<=b.getBoundingClientRect().right)",
        ),
        width + " " + label,
      );
      assert.match(await body(), /SIMULATION • MC01/);
      if (width === 390 && label === "Overview") await shot("phone");
    }
    assert.equal(await rows(), count);
  }
  await click("Cooling");
  await evaluate(
    "document.querySelector('details[data-native] summary').click()",
  );
  await frame();
  assert.match(await body(), /FWS\.Flow/);
  assert.ok(
    await evaluate(
      "document.querySelectorAll('details[data-native] .ow-kpi[data-quality=good]').length > 0",
    ),
  );
  console.log({
    version,
    count,
    latencyMsIncludingTwoFrames: latency,
    heap: await call("Runtime.getHeapUsage"),
  });
});
