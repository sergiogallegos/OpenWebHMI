import assert from "node:assert/strict";
import { once } from "node:events";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { verifyRoleChange } from "./pilot_evidence.ts";
import { withRuntime } from "./runtime_browser.ts";

type Fixture = Omit<Parameters<typeof withRuntime>[0], "username"> & {
  demote(): Promise<void>;
  holdPermissive(): Promise<() => void>;
  snapshot(): { writes: number };
};

export async function checkBrowserRevocation(fixture: Fixture) {
  const username = "operator";
  const start = `document.querySelector('button[aria-label="Start"]')`;
  const row = `document.querySelector('[data-occurrence-id]')`;
  const ack = `document.querySelector('[aria-label="Ack note"]')?.form.querySelector('button[type=submit]')`;
  await withRuntime({ ...fixture, username }, async ({ evaluate, until, signIn }) => {
    await until(`${start}?.disabled === false && ${row}`, "Missing live Start offer or alarm");
    const occurrence = await evaluate<string>(`${row}.dataset.occurrenceId`);
    await evaluate(`${row}.click()`);
    await until(`${ack}?.disabled === false`, "Operator cannot acknowledge");
    const held = fixture.holdPermissive();
    await evaluate(`${start}.click()`);
    const release = await Promise.race([
      held, once(AbortSignal.timeout(10_000), "abort").then(() => assert.fail("Preflight not observed")),
    ]);
    try {
      await until(`${start}.disabled && ${start}.innerText.includes("pending")`, "Missing pending command");
      await fixture.demote();
    } finally {
      release();
    }
    await until(`document.querySelector('input[type=password]') && !${start}`, "Revoked Runtime still open");
    assert.equal(await evaluate(`document.body.innerText.includes("Session ended. Sign in again.")`), true);
    assert.equal(fixture.snapshot().writes, 0);
    assert.equal(await evaluate(`localStorage.getItem("openwebhmi.sessionToken")`), null);
    assert.equal(await evaluate(`localStorage.getItem("openwebhmi.identity")`), null);
    await signIn();
    await until(`${start}?.disabled && ${start}.innerText.includes("Read only") && ${row}`,
      "Expected Viewer controls after signing back in");
    assert.equal(await evaluate(`${row}.dataset.occurrenceId`), occurrence);
    await evaluate(`${row}.click()`);
    await until(`${ack}?.disabled === true`, "Viewer can acknowledge");
    await until(`[...document.querySelectorAll("output[data-quality=good]")].map(
      node => node.textContent.trim()).join(",") === "false,false"`, "Missing independent feedback");
    assert.equal(fixture.snapshot().writes, 0);
    console.log(JSON.stringify({ occurrence, role: "Viewer", start: false, acknowledge: false }));
  });

  const audit = new DatabaseSync(join(fixture.work, "data", "openwebhmi-audit.sqlite"), { readOnly: true, timeout: 5000 });
  try {
    const events = audit.prepare("SELECT user, payload FROM audit_log WHERE kind='MachineCommand' ORDER BY id")
      .all().map(row => ({ user: row.user, ...JSON.parse(String(row.payload)) }));
    assert.deepEqual(events.map(event => event.stage), ["request", "authorization", "result"]);
    assert(events.every(event => event.user === username && event.request_id === events[0].request_id));
    assert.equal(events[1].reason, "allowed");
    assert.equal(events[2].decision.outcome, "rejected");
    assert.equal(events[2].reason, "authorization_changed");
  } finally {
    audit.close();
  }
  verifyRoleChange(fixture.work, username, { type: "RoleChanged", from: "Operator", to: "Viewer" });
}
