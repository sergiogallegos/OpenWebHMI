/** Browser leg of test_portable.py. Read the temporary credential only from stdin. */
import { strict as assert } from "node:assert";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { withChrome } from "./headless_chrome.ts";

const password = readFileSync(0, "utf8");
const home = pathToFileURL(join(process.argv[2], "index.html"));
await withChrome(async ({ call, receive, evaluate, version }) => {
  const navigate = async (url: URL) => {
    const loaded = receive((message) => message.method === "Page.loadEventFired");
    await call("Page.navigate", { url: url.href });
    await loaded;
  };
  const waitFor = (expression: string) => evaluate<string>(`
    new Promise((resolve, reject) => {
      const check = () => {
        const value = ${expression};
        if (value) { observer.disconnect(); resolve(String(value)); }
      };
      const observer = new MutationObserver(check);
      observer.observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true });
      AbortSignal.timeout(15000).onabort = () => reject(Error("Missing browser state: " + document.body.innerText.slice(0, 280)));
      check();
    })`);
  await navigate(home);
  await waitFor("document.querySelector('input[type=password]')");
  const cell = await evaluate<string>("document.querySelector('a[href*=\"cell/index.html\"]').href");
  assert.equal(cell, new URL("cell/index.html", home).href);
  await evaluate(`(() => {
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    const fields = document.querySelectorAll("form input");
    for (const [field, value] of [[fields[0], "admin"], [fields[1], ${JSON.stringify(password)}]]) {
      set.call(field, value);
      field.dispatchEvent(new Event("input", {bubbles: true}));
    }
    document.querySelector("form").requestSubmit();
  })()`);
  const counter = "document.querySelector('output[data-quality=good] span')?.textContent";
  const first = await waitFor(counter);
  await waitFor(`Number(${counter}) > ${Number(first)}`);
  assert.equal(await evaluate("document.querySelectorAll('output[data-quality=good]').length"), 2);
  await navigate(new URL("?screen=history", cell));
  const row = "document.querySelector('tbody tr')?.textContent";
  const before = await waitFor(row);
  await waitFor(`(${row}) && (${row}) !== ${JSON.stringify(before)}`);
  console.log(version, "passed local sign-in, live signals and an offline inspection cycle");
});
