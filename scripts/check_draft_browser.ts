import assert from "node:assert/strict";
import { withRuntime } from "./runtime_browser.ts";

type Fixture = Parameters<typeof withRuntime>[0] & {
  stage(): Promise<void>;
  publish(): Promise<void>;
  rollback(): Promise<void>;
};

export async function checkDraftBrowser(fixture: Fixture) {
  await withRuntime(fixture, async ({ call, evaluate, receive, until }) => {
    const original = "Original screen";
    const reviewed = "Reviewed screen";
    const title = 'document.querySelector("header h1")?.textContent';
    const operator = JSON.stringify(fixture.username + " · Operator");
    const check = async (phase: string, expected: string) => {
      await until(`${title} === ${JSON.stringify(expected)} &&
        document.querySelector("header")?.textContent.includes(${operator}) &&
        document.querySelector('button[aria-label="Start"]')?.disabled === false &&
        document.querySelectorAll('output[data-quality="good"]').length === 2`,
        "Missing active Operator screen after " + phase);
      console.log(JSON.stringify({ phase, title: await evaluate<string>(title), role: "Operator" }));
    };
    const reload = async () => {
      const loaded = receive(event => event.method === "Page.loadEventFired");
      await call("Page.reload", { ignoreCache: true });
      await loaded;
    };
    await check("login", original);
    await fixture.stage();
    assert.equal(await evaluate<string>(title), original);
    await reload();
    await check("stage", original);
    await fixture.publish();
    await reload();
    await check("publish", reviewed);
    await fixture.rollback();
    await reload();
    await check("rollback", original);
  });
}
