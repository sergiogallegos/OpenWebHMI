import assert from "node:assert/strict";
import { join } from "node:path";
import { withRuntime } from "./runtime_browser.ts";

type Fixture = Omit<Parameters<typeof withRuntime>[0], "username"> & {
  restart(): Promise<void>;
  snapshot(): { reads: number; writes: number; connections: number };
};
type Checks = Parameters<typeof withRuntime>[1];
type Page = Parameters<Checks>[0];
const users = ["operator", "peer", "viewer"];
const start = `document.querySelector('button[aria-label="Start"]')`;
const ack = `document.querySelector('[aria-label="Ack note"]')?.form.querySelector('button[type=submit]')`;
const screen = `(() => {
  const button = ${start};
  const status = button?.getAttribute("aria-description")?.split(" · ") ?? [];
  const observed = status.findIndex(part => part.startsWith("Observed "));
  const rows = document.querySelectorAll('[data-occurrence-id]');
  const row = rows[0];
  const [request, actual] = [...document.querySelectorAll('output[aria-label="Value display"]')]
    .map(node => node.dataset.quality === "good" ? node.querySelector("span").textContent : null);
  return {
    request, actual, pressed: button?.getAttribute("aria-pressed"),
    start: button && !button.disabled,
    readOnly: button?.innerText.includes("Read only"),
    decision: button?.innerText.match(/Request (accepted|rejected)/)?.[1],
    requestId: status[0] === "Request accepted" ? status[1] : status[0] === "Request rejected" ? status[2] : undefined,
    observedId: observed >= 0 ? status[observed + 1] : undefined,
    observedOutcome: status[observed]?.slice("Observed ".length),
    alarms: rows.length,
    occurrenceId: row?.textContent.includes("Request latched") && row.dataset.occurrenceId,
    state: row?.querySelectorAll('[role=cell]')[3]?.textContent,
    ack: ${ack} && !${ack}.disabled,
    signed: ${ack}?.form.innerText.includes("operator")
  };
})()`;

// A retained screen can look identical throughout a restart. Require a new snapshot on the wire.
async function restored(page: Page, occurrenceId: string) {
  let disconnected = false;
  let alarm = false;
  let login = false;
  const samples = new Set<string>();
  await page.receive((event: { method?: string; params?: { response?: { payloadData?: string } } }) => {
    if (event.method === "Network.webSocketClosed") disconnected = true;
    const data = event.params?.response?.payloadData;
    if (!disconnected || !data) return false;
    const frame = JSON.parse(data);
    if (frame.kind === "auth.login") login = true;
    if (frame.kind === "alarm.event" && frame.occurrence_id === occurrenceId &&
        frame.state === "active" && frame.quality === "good" && frame.value.value === true) alarm = true;
    if (frame.kind === "tag.update" && frame.quality === "good" &&
        ((frame.path === "cell/request" && frame.value.value === true) ||
         (frame.path === "cell/actual" && frame.value.value === false))) samples.add(frame.path);
    return alarm && samples.size === 2;
  });
  assert.equal(login, false, "Unexpected password login after restart");
}

async function exercise(fixture: Fixture, pages: Page[]) {
  const [operator, peer, viewer] = pages;
  const check = (page: Page, condition: string, phase: string) =>
    page.until(`(s => ${condition})(${screen})`, users[pages.indexOf(page)] + " " + phase);
  async function record(phase: string, occurrenceId?: string) {
    const screens = await Promise.all(pages.map(async (page, index) => ({
      user: users[index],
      ...await page.evaluate<{
        occurrenceId?: string; decision?: string; requestId?: string;
        observedId?: string; observedOutcome?: string;
      }>(screen),
    })));
    const counters = fixture.snapshot();
    console.log(JSON.stringify({ phase, screens, counters }));
    assert.equal(counters.writes, phase === "ready" ? 0 : 1);
    for (const state of screens) assert.equal(state.occurrenceId, occurrenceId);
    return screens;
  }
  const feedback = 's.actual === "false" && s.pressed === "false"';
  const latched = `${feedback} && s.request === "true" && s.alarms === 1 && s.occurrenceId`;
  const active = `${latched} && s.state === "active"`;
  const readOnly = "s.readOnly && s.start === false";
  await Promise.all(pages.map(page => check(page,
    `${feedback} && s.request === "false" && !s.alarms && ${page === viewer ? readOnly : "s.start"}`, "ready")));
  await record("ready");

  await viewer.call("Page.setWebLifecycleState", { state: "frozen" });
  try {
    await Promise.all([operator, peer].map(page => page.evaluate(`${start}.click()`)));
    await Promise.all([operator, peer].map(page => check(page, `${active} && s.decision`, "Start result")));
  } finally {
    await viewer.call("Page.setWebLifecycleState", { state: "active" });
  }
  await check(viewer, `${active} && ${readOnly} && s.observedId`, "resumed");
  const occurrenceId = await operator.evaluate<string>(`${screen}.occurrenceId`);
  const raced = await record("raced", occurrenceId);
  assert.deepEqual(raced.slice(0, 2).map(state => state.decision).sort(), ["accepted", "rejected"]);
  const winner = raced[0].decision === "accepted" ? "operator" : "peer";
  assert(raced[0].requestId && raced[1].requestId);
  const requestIds: [string, string] = [raced[0].requestId, raced[1].requestId];
  function checkDecision(state: typeof raced[number]) {
    assert(state.observedId);
    const index = requestIds.indexOf(state.observedId);
    assert(index >= 0);
    assert.equal(state.observedOutcome, raced[index].decision);
  }
  checkDecision(raced[2]);

  await Promise.all([...pages.map(page => restored(page, occurrenceId)), fixture.restart()]);
  await Promise.all(pages.map(async page => {
    await check(page, `${active} && s.observedId`, "restored alarm and command");
    await page.evaluate(`document.querySelector('[data-occurrence-id]').click()`);
    await check(page, page === viewer ? `${readOnly} && s.ack === false` : "s.ack", "ack permission");
  }));
  const restarted = await record("restarted", occurrenceId);
  for (const state of restarted) {
    checkDecision(state);
    assert.equal(state.observedId, restarted[0].observedId);
  }
  await operator.evaluate(`${ack}.click()`);
  await Promise.all(pages.map(page => check(page,
    `${latched} && s.state === "acked" && s.signed && s.ack === false`, "operator acknowledgment")));
  await record("acked", occurrenceId);
  return { occurrenceId, winner, requestIds };
}

export async function runBrowser(fixture: Fixture) {
  const launch = (username: string, checks: Checks) =>
    withRuntime({ ...fixture, username, work: join(fixture.work, username) }, checks);
  let result: Awaited<ReturnType<typeof exercise>> | undefined;
  await launch("operator", operator => launch("peer", peer => launch("viewer", async viewer => {
    result = await exercise(fixture, [operator, peer, viewer]);
  })));
  assert(result);
  return result;
}
