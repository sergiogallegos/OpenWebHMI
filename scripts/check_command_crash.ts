import assert from "node:assert/strict";
import { withRuntime } from "./runtime_browser.ts";

type Fixture = Parameters<typeof withRuntime>[0] & {
  action: string;
  viewerPassword: string;
  crashAndRestart(earlyReply: Promise<never>): Promise<void>;
};

type NetworkEvent = {
  method?: string;
  params?: { response?: { payloadData?: string } };
};

export async function runBrowser(fixture: Fixture) {
  const start = `document.querySelector('button[aria-label="Start"]')`;
  const requests: string[] = [];
  await withRuntime(fixture, async ({ evaluate, receive, until, version }) => {
    await until(`${start}?.disabled === false`, "Waiting for an authorized Start offer");
    const lookups: string[] = [];
    const earlyReply = Promise.withResolvers<never>();
    // Observe real WebSocket frames without replacing the Runtime transport.
    const recovered = receive((event: NetworkEvent) => {
      const outgoing = event.method === "Network.webSocketFrameSent";
      if (!outgoing && event.method !== "Network.webSocketFrameReceived") return false;
      const data = event.params?.response?.payloadData;
      if (!data) return false;
      const frame = JSON.parse(data);
      if (!outgoing && frame.kind === "command.result" && frame.request_id === requests[0]) {
        earlyReply.reject(Error("Gateway completed before interruption: " + frame.reason));
      }
      if (frame.action !== fixture.action) return false;
      if (outgoing && frame.kind === "command.request") requests.push(frame.request_id);
      if (outgoing && frame.kind === "command.lookup") lookups.push(frame.request_id);
      return !outgoing && frame.kind === "command.status" &&
        frame.request_id === requests[0] && frame.outcome === "timeout" &&
        frame.reason === "gateway_interrupted";
    });
    await Promise.all([recovered, (async () => {
      await Promise.all([fixture.crashAndRestart(earlyReply.promise), evaluate(`${start}.click()`)]);
      await until(
        `${start}?.innerText.includes("Gateway interrupted") && ${start}.getAttribute("aria-pressed") === "false"`,
        "Missing interruption or independent feedback after restart",
      );
    })()]);
    assert.equal(requests.length, 1);
    assert.deepEqual(lookups, requests);
    const status = await evaluate<string>(`${start}.innerText`);
    assert(status.includes(requests[0]));
    assert.match(status, /Outcome unknown.*Check actual state/);
    assert.doesNotMatch(status, /accepted|rejected/i);
    console.log(version, "passed one Start, lookup of the original ID, unknown outcome and independent feedback");
  });

  // A new browser profile has no local command state. It must recover via the watch snapshot.
  const viewer = { ...fixture, username: "viewer", password: fixture.viewerPassword };
  await withRuntime(viewer, async ({ evaluate, until, version }) => {
    await until(
      `${start}?.innerText.includes("Observed timeout") && ${start}.getAttribute("aria-pressed") === "false"`,
      "Missing Viewer watch snapshot or independent feedback",
    );
    const status = await evaluate<string>(`${start}.innerText`);
    assert(status.includes(requests[0]));
    assert.match(status, /Outcome unknown.*Check actual state.*Gateway interrupted/);
    assert.match(status, /Read only/);
    assert.equal(await evaluate<boolean>(`${start}.disabled`), true);
    console.log(version, "passed read-only Viewer recovery of the same interrupted request");
  });
}
