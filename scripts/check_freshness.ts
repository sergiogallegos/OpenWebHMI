/** Browser checks for the isolated gateway and Modbus fixtures in verify_freshness.ts. */
import { strict as assert } from "node:assert";
import { withRuntime } from "./runtime_browser.ts";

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
  await withRuntime(
    { ...fixture, url, project: "freshness", view: "home" },
    async ({ evaluate, until, version }) => {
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
    },
  );
}
