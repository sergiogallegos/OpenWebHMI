/** Exercise the generated offline page and a separate day of automatic operation. */
import { strict as assert } from "node:assert";
import { readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { join } from "node:path";
import { withChrome } from "./headless_chrome.ts";
import {
  initial,
  advance,
  alarms,
  pressure,
} from "../apps/runtime-web/src/pump/model.ts";

const folder = process.argv[2];
const snapshot = JSON.parse(readFileSync(join(folder, "preview.json"), "utf8"));
const { pump, revision } = snapshot;
const observations: string[] = [];
await withChrome(async ({ call, receive, evaluate, version }) => {
  await call("Emulation.setScrollbarsHidden", { hidden: true });
  const loaded = receive((message) => message.method === "Page.loadEventFired");
  await call("Page.navigate", {
    url: pathToFileURL(join(folder, "index.html")).href,
  });
  await loaded;
  await evaluate(`new Promise(resolve=>{
 const ready=()=>{ if(document.querySelector('main')){observer.disconnect();resolve(true)} };
 const observer=new MutationObserver(ready);
 observer.observe(document.body,{subtree:true,childList:true});ready();
 })`);
  assert.equal(
    await evaluate("document.querySelector('main').dataset.revision"),
    revision,
  );
  async function click(label: string) {
    await evaluate(`(()=>{
 const button=Array.from(document.querySelectorAll("button")).find(item=>item.textContent===${JSON.stringify(label)});
 if(!button||button.disabled) throw Error("Unavailable button");
 button.click();
 })()`);
  }
  const overflow = () =>
    evaluate<string[]>(`Array.from(document.querySelectorAll(
    'body,button,h1,h2,.vessel,.pipes span,.totals strong'
  )).filter(item=>item.scrollWidth>item.clientWidth+1).map(item=>item.tagName)`);
  async function capture(name: string, width: number, height: number) {
    await call("Emulation.setDeviceMetricsOverride", {
      width,
      height,
      deviceScaleFactor: 1,
      mobile: false,
    });
    await evaluate("document.fonts.ready.then(()=>true)");
    const clipped = await overflow();
    assert.deepEqual(clipped, [], name + " has clipped content: " + clipped);
    const image = await call<{ data: string }>("Page.captureScreenshot", {
      format: "png",
      captureBeyondViewport: true,
    });
    writeFileSync(
      join(folder, name + ".png"),
      Buffer.from(image.data, "base64"),
      { flag: "wx" },
    );
  }
  const reading = () =>
    evaluate<string>(
      "document.querySelector('[data-reading=pressure]').textContent",
    );
  const running = () =>
    evaluate<string | null>(
      `document.querySelector('[data-state=Running] b')?.textContent??null`,
    );
  const status = () =>
    evaluate<string>("document.querySelector('[role=status]').textContent");
  assert.equal(await running(), pump.pumps[0]);
  assert.equal(await reading(), 100 + pump.speed_pct * 2 + " kPa");
  // Prove the layout check catches a real clipping defect before taking evidence.
  await evaluate(
    `document.querySelector('h1').style.cssText='width:1px;white-space:nowrap;overflow:hidden'`,
  );
  assert.ok((await overflow()).includes("H1"));
  await evaluate(`document.querySelector('h1').removeAttribute('style')`);
  observations.push(
    "Detected a clipped heading and verified the restored layout",
  );
  await click("+15 min");
  await capture("overview", 1440, 1000);
  await click("Trip " + pump.pumps[0]);
  assert.equal(await running(), pump.pumps[1]);
  observations.push("Duty transferred after pump fault");
  await click("Manual");
  assert.equal(await running(), null);
  await click("Start " + pump.pumps[2]);
  assert.equal(await running(), pump.pumps[2]);
  await evaluate(`(()=>{
    const slider=document.querySelector('input[type=range]');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(slider,"55");
    slider.dispatchEvent(new Event("input",{bubbles:true}));
  })()`);
  assert.equal(await reading(), "210 kPa");
  await click("Stop");
  assert.equal(await running(), null);
  observations.push("Manual start, speed change and stop confirmed");
  await click("High pressure");
  await click("+1 min");
  assert.equal(await reading(), pump.pressure_limit_kpa + 40 + " kPa");
  assert.match(await status(), /High pressure/);
  await capture("alarm", 390, 844);
  await click("Normalize pressure");
  assert.equal(await status(), pump.pumps[0] + " fault");
  await click("Lose signal");
  assert.equal(await reading(), "— kPa");
  await click("Maintenance");
  const count = (quality: string) =>
    evaluate<number>(
      `document.querySelectorAll('td[data-quality=${quality}]').length`,
    );
  assert.equal(await count("stale"), 10);
  await capture("stale", 1024, 900);
  await click("Overview");
  await click("Restore signal");
  await click("Maintenance");
  assert.equal(await count("good"), 10);
  observations.push(
    "High pressure raised and cleared",
    "Ten bindings stale and recovered",
  );
  await click("Reset simulation");
  await click("Overview");
  let state = initial(pump);
  const samples = [];
  for (let minute = 0; minute < 1440; minute++) {
    const before = state;
    state = advance(state, 1);
    if (state.minute % 60 === 0) {
      await click("+60 min");
      const total = await evaluate<string>(
        "document.querySelector('[data-reading=total]').textContent",
      );
      assert.equal(total, state.transferred + " L");
      assert.equal(
        await running(),
        state.active === null ? null : pump.pumps[state.active],
      );
    }
    samples.push({
      minute: state.minute,
      litres: state.transferred - before.transferred,
      active: before.active,
      pressure_kpa: pressure(before),
      alarm: alarms(before).length > 0,
    });
  }
  observations.push("Browser totals and duty matched all 24 simulated hours");
  assert.equal(state.minute, 1440);
  assert.equal(
    state.transferred,
    (state.minutes.reduce((sum, count) => sum + count, 0) * pump.speed_pct) / 4,
  );
  writeFileSync(
    join(folder, "day.json"),
    JSON.stringify({ revision, samples }),
    { flag: "wx" },
  );
  console.log(JSON.stringify({ version, revision, observations }));
});
