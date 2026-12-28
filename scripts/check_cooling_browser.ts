import assert from "node:assert/strict";
import { checkCoolingHistory } from "./check_cooling_history.ts";
import { withChrome } from "./headless_chrome.ts";
import { runtimeLogin } from "./runtime_browser.ts";

type Fixture = Omit<Parameters<typeof checkCoolingHistory>[0], "recovered"> & {
  page: string;
  password: string;
};

export async function checkCoolingBrowser({ page, password, ...source }: Fixture) {
  assert.match(page, /^http:\/\/127\.0\.0\.1:\d+\/$/);
  await withChrome(async browser => {
    const { receive, call, evaluate } = browser;
    const loaded = receive(event => event.method === "Page.loadEventFired");
    await call("Page.navigate", { url: page });
    await loaded;
    const { until } = await runtimeLogin(browser, { username: "viewer", password });
    const count = 'document.querySelector(".cooling .status span")?.textContent';
    const supply = 'document.querySelector(".metrics [data-tag=supply] strong")?.textContent';
    const standby = 'document.querySelector(".equipment [data-tag=pumpB] b")?.textContent';
    const line = `document.querySelector('.metrics [data-tag=supply] .spark path[stroke="currentColor"]')?.getAttribute("d")`;
    async function observe(phase: string, available: boolean) {
      const total = available ? 13 : 0;
      await until(`${count} === "${total} / 13 measurements available"`, phase + " quality");
      const values = await evaluate<string[]>(`[${supply}, ${standby}, document.querySelector(".source").textContent]`);
      assert.equal(values[2], "OPC UA · Simulator");
      assert.equal(values[1], available ? "0 rpm" : "— rpm");
      if (available) {
        const temperature = Number.parseFloat(values[0]);
        assert(temperature >= 18 && temperature <= 24);
      } else {
        assert.equal(values[0], "— °C");
        assert.equal(await evaluate('document.querySelector(".condition [aria-live]").textContent'), "Supply unavailable");
      }
      console.log(JSON.stringify({ phase, available: total, supply: values[0], pumpB: values[1] }));
    }
    await checkCoolingHistory({
      ...source,
      async interrupt() {
        await observe("before", true);
        await until(`${line}?.includes("L")`, "Missing baseline trend");
        await source.interrupt();
      },
      async resume() {
        await observe("interrupted", false);
        await source.resume();
      },
      async recovered() {
        await observe("recovered", true);
        await until(`/L[^M]*M[^M]*L/.test(${line})`, "Missing break in supply trend");
        await evaluate('document.querySelector(".condition").click()');
        await until('document.querySelector(".detail ol")', "Missing supply events");
        const events = await evaluate<string[]>(`[...document.querySelectorAll(".detail li")]
          .map(item => item.textContent).filter(text => text.includes("Supply measurement"))`);
        assert.equal(events.length, 2);
        assert.match(events[0], /Supply measurement restored/);
        assert.match(events[1], /Supply measurement unavailable.*— °C/);
      },
    });
  });
}
