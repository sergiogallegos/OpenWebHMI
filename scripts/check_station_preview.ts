import { withChrome } from "./headless_chrome.ts";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { readFileSync, writeFileSync } from "node:fs";
import assert from "node:assert/strict";
const name = process.argv[2];
const url =
  pathToFileURL(
    resolve(process.argv[3] ?? "apps/website/.demo/" + name + ".html"),
  ).href + "#investigate";
await withChrome(async ({ call, evaluate, receive, version }) => {
  await call("Network.enable");
  await call("Network.setBlockedURLs", {
    urls: ["http://*", "https://*", "ws://*", "wss://*"],
  });
  const loaded = receive((m) => m.method === "Page.loadEventFired");
  await call("Page.navigate", { url });
  await loaded;
  const frame = () =>
    evaluate(
      "new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done(true))))",
    );
  const viewports = [
    [1920, 1080],
    [2560, 1440],
    [1366, 768],
    [768, 1024],
    [390, 844],
  ];
  for (const [width, height] of viewports) {
    await call("Emulation.setDeviceMetricsOverride", {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    });
    await frame();
    const buttons = await evaluate<number>(
      "document.querySelectorAll('.kit nav button').length",
    );
    assert.equal(buttons, 12);
    const menuBounds = () =>
      evaluate<number[][]>(`[...document.querySelectorAll('.kit > nav, .kit > nav button')].map(node => {
        const { x, y, width, height } = node.getBoundingClientRect();
        return [x, y, width, height];
      })`);
    const initialMenu = await menuBounds();
    for (let index = 0; index < buttons; index++) {
      await evaluate(
        "document.querySelectorAll('.kit nav button')[" + index + "].click()",
      );
      await frame();
      assert.deepEqual(
        await menuBounds(),
        initialMenu,
        name + " menu moved on page " + (index + 1) + " at " + width + "×" + height,
      );
      const text = await evaluate<string>("document.body.innerText");
      assert.match(text, /TRAINING|SIMULATION/);
      if (name === "luma") {
        assert.match(text, /TRAINING • SYNTHETIC RECORD • NO PRODUCT RELEASE/);
        assert.match(text, /94 pending/);
        assert.match(text, /AWAITING_REVIEW/);
        assert.match(text, /24 received/);
        if (index === 0) assert.match(text, /COMPLETE/);
        if (index === 10) {
          assert.match(text, /14 items · 13 accepted · 1 rejected/);
          assert.doesNotMatch(text, /LOT-08-B11-015/);
        }
      }
      assert.ok(
        await evaluate(
          "document.documentElement.scrollWidth<=innerWidth && document.querySelector('.kit header').getBoundingClientRect().bottom<=innerHeight",
        ),
        width + " " + index,
      );
      if (index === 4 && name === "rio") {
        assert.match(text, /45 L\/s/);
        assert.match(text, /77 L\/s/);
        assert.match(text, /21 s old/);
      }
      if (index === 0 && name === "arroyo") assert.match(text, /RCV STALE/);
      if (
        (width === 1920 &&
          (index === 0 ||
            index === 4 ||
            (name === "rio" && [3, 10].includes(index)))) ||
        (width === 390 && index === 0)
      ) {
        const result = await call<{ data: string }>("Page.captureScreenshot", {
          format: "png",
        });
        writeFileSync(
          "apps/website/public/screenshots/" +
            name +
            "-" +
            (width === 390
              ? "phone"
              : index === 0
                ? "overview"
                : name === "arroyo"
                  ? "receipt"
                  : index === 3
                    ? "pressure"
                    : index === 10
                      ? "history"
                      : "process") +
            ".png",
          Buffer.from(result.data, "base64"),
        );
      }
    }
  }
  await call("Input.dispatchKeyEvent", {
    type: "keyDown",
    key: "Tab",
    windowsVirtualKeyCode: 9,
  });
  assert.ok(await evaluate("document.activeElement.matches(':focus-visible')"));
  if (name === "luma") {
    const click = async (label: string) => {
      await evaluate(
        "[...document.querySelectorAll('button')].find(b=>b.innerText.includes(" +
          JSON.stringify(label) +
          ")).click()",
      );
      await frame();
    };
    const body = () => evaluate<string>("document.body.innerText");
    await click("Order");
    await evaluate("document.querySelector('.panel details summary').click()");
    await click("Repeat with B11");
    assert.match(await body(), /200 · Existing order retained/);
    await click("Repeat with B00");
    assert.match(await body(), /409 · Conflicting request blocked/);
    assert.match(await body(), /WO-08-B11/);
    assert.match(await body(), /94 pending/);
    await click("Drain to 188 s");
    assert.match(await body(), /118 received/);
    assert.match(await body(), /\b0 pending/);
    assert.match(await body(), /AWAITING_REVIEW/);
    await click("Genealogy");
    assert.match(await body(), /100 matching/);
    await click("Rejected only");
    assert.match(await body(), /\b4 matching/);
    for (const serial of ["007", "028", "054", "090"])
      assert.ok((await body()).includes("LOT-08-B11-" + serial));
    await evaluate("document.querySelector('.panel details summary').click()");
    assert.match(await body(), /SIM-A17/);
    await click("Record");
    const exported = await evaluate<{ watermark: string; record: object }>(`
      new Promise((resolve,reject)=>{
        const create = URL.createObjectURL;
        const click = HTMLAnchorElement.prototype.click;
        URL.createObjectURL = blob => {
          blob.text().then(data=>resolve(JSON.parse(data))).catch(reject);
          return create.call(URL,blob);
        };
        HTMLAnchorElement.prototype.click = ()=>{};
        try {
          [...document.querySelectorAll("button")].find(b=>b.innerText==="Export received EBR").click();
        } finally {
          URL.createObjectURL = create;
          HTMLAnchorElement.prototype.click = click;
        }
      })
    `);
    assert.equal(
      exported.watermark,
      "TRAINING • SYNTHETIC RECORD • NO PRODUCT RELEASE",
    );
    assert.deepEqual(
      exported.record,
      JSON.parse(
        readFileSync(
          join(
            import.meta.dirname,
            "../examples/projects/luma-batch/Luma_Example_EBR.json",
          ),
          "utf8",
        ),
      ),
    );
    await click("Quality");
    await evaluate(`(() => {
      const role = document.querySelector('[aria-label="Preview role"]');
      role.value = "Observer";
      role.dispatchEvent(new Event("change",{bubbles:true}));
    })()`);
    await frame();
    assert.ok(
      await evaluate(
        `[...document.querySelectorAll("button")].some(b=>b.innerText.includes("Mark evidence seen")&&b.disabled)`,
      ),
    );
    assert.doesNotMatch(await body(), /Investigate B11/);
    const reloaded = receive((m) => m.method === "Page.loadEventFired");
    await call("Page.reload");
    await reloaded;
    await frame();
    assert.match(await body(), /94 pending/);
    assert.match(await body(), /24 received/);
    await click("Diagnostics");
    await click("Reset");
    await click("Quality");
    for (let second = 0; second < 65; second++) await click("+1 s");
    assert.match(await body(), /HELD · EQUIPMENT_HOLD/);
    assert.match(await body(), /Observed 65 s · Active · Unacknowledged/);
    await click("Acknowledge locally");
    await click("Desk");
    await click("Quality");
    assert.match(await body(), /HELD · EQUIPMENT_HOLD/);
    assert.match(await body(), /Observed 65 s · Active · Acknowledged 65 s/);
    for (let second = 65; second < 80; second++) await click("+1 s");
    assert.match(
      await body(),
      /Observed 65 s · Returned 80 s · Acknowledged 65 s/,
    );
    await click("Received events at 65 s");
    assert.match(await body(), /Electronic batch record/);
    assert.match(await body(), /\b0 matching/);
    await click("Drain to 188 s");
    assert.match(await body(), /HELD/);
    console.log(
      "B11 dispatch, backlog, drain, genealogy, EBR, Observer, reload and held acknowledgment passed",
    );
  }
  console.log(version, name, "12 pages × " + viewports.length + " viewports passed");
});
