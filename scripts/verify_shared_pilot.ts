// Node 24+. Run from the repository root with Chrome and the debug gateway and sim-modbus.
import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { runBrowser } from "./check_shared_pilot.ts";
import { runRevocation } from "./check_revocation.ts";
import { loopbackFixture } from "./loopback_fixture.ts";
import { verifyEvidence, verifyRoleChange } from "./pilot_evidence.ts";
import { pilotTransport } from "./pilot_transport.ts";

const project = "shared-pilot";
const view = "home";
const mode = process.argv[2];
assert(process.argv.length === 2 || (process.argv.length === 3 &&
  (mode === "--revocation" || mode === "--revocation-browser" || mode === "--draft-browser")));
const work = mkdtempSync(join(tmpdir(), "openwebhmi-pilot-"));
const root = join(work, "projects", project);
const policy = join(work, "policy.json");
const password = randomUUID();
const deadline = AbortSignal.timeout(150_000);
const { start, reader } = loopbackFixture(work, deadline);

function configure(port: number) {
  mkdirSync(join(root, "views"), { recursive: true });
  mkdirSync(join(root, "alarms"));
  writeFileSync(join(root, "project.toml"), `schema_version = 1
name = "Shared gateway pilot"
[[drivers]]
id = "cell"
type = "modbus"
[drivers.config]
transport = "tcp"
host = "127.0.0.1"
port = ${port}
poll_rate_ms = 100
` + ["allowed", "request", "actual"].map((name, coil) => `
[[tags]]
path = "cell/${name}"
driver = "cell"
address = "1/coils/${coil}"
`).join(""));

  const action = "machine.start";
  const binding = (prop: string, path: string) => ({ prop, source: { kind: "tag", path } });
  const children = [
    { id: "start", kind: "MachineCommand", props: { action, label: "Start" }, children: [],
      bindings: [binding("permitted", "cell/allowed"), binding("actual", "cell/actual")] },
    ...["request", "actual"].map(id => ({
      id, kind: "ValueDisplay", props: { format: "auto" }, children: [],
      bindings: [binding("value", "cell/" + id)],
    })),
    { id: "alarms", kind: "AlarmTable", props: {}, children: [], bindings: [] },
  ];
  writeFileSync(join(root, "views", view + ".json"), JSON.stringify({
    id: view, title: mode === "--draft-browser" ? "Original screen" : "Shared gateway", schema_version: 1,
    root: { id: "root", kind: "Container", props: { direction: "column", gap: 8 }, bindings: [], children },
  }));
  // A request latches on this simulator. A separate coil is the only actual-state signal.
  writeFileSync(join(root, "alarms", "alarms.json"), JSON.stringify([{
    id: "request-latched", label: mode ? "Permission present" : "Request latched",
    priority: 2, tag_path: mode ? "cell/allowed" : "cell/request",
    condition: { kind: "equals", value: { type: "bool", value: true } },
    message: "Check independent feedback", enabled: true, require_ack: true,
  }]));
  writeFileSync(policy, JSON.stringify({ project, commands: [{
    action, view, roles: ["Operator"], request: "cell/request", feedback: "cell/actual",
    permissive: "cell/allowed", timeout_ms: 5000,
  }] }));
}

type Process = Awaited<ReturnType<typeof start>>;
let gateway: Process | undefined;
let simulator: Process | undefined;
let transport: Awaited<ReturnType<typeof pilotTransport>> | undefined;

async function run() {
  simulator = await start("sim-modbus");
  const relay = await pilotTransport(simulator.port, deadline);
  transport = relay;
  configure(relay.modbusPort);
  const boot = async () => {
    gateway = await start("openwebhmi-gateway", [
      "--project", join(root, "project.toml"), "--machine-commands", policy,
    ]);
    relay.route(gateway.port);
    return gateway.password;
  };
  const bootstrap = await boot();
  const admin = await reader(relay.url, "admin", bootstrap);
  try {
    for (const username of ["operator", "peer", "viewer"]) {
      const role = username === "viewer" ? "Viewer" : "Operator";
      admin.send({ kind: "user.upsert", username, password, roles: [role] });
      assert.equal((await admin.next()).kind, "user.list");
    }
    if (mode) {
      const demote = async () => {
        admin.send({ kind: "user.upsert", username: "operator", roles: ["Viewer"] });
        assert.equal((await admin.next()).kind, "user.list");
      };
      const fixture = {
        url: relay.url, project, view, password, signal: deadline, demote, snapshot: relay.snapshot,
      };
      if (mode === "--draft-browser") {
        const { runDraftPilot } = await import("./draft_pilot.ts");
        await runDraftPilot({ work, url: relay.url, project, view, username: "operator", password }, admin);
      } else if (mode === "--revocation-browser") {
        const { checkBrowserRevocation } = await import("./check_browser_revocation.ts");
        await checkBrowserRevocation({ ...fixture, work, holdPermissive: relay.holdPermissive });
      } else {
        await runRevocation(fixture);
        admin.send({ kind: "user.upsert", username: "peer", roles: ["Operator", "Viewer"] });
        assert.equal((await admin.next()).kind, "user.list");
        verifyRoleChange(work, "peer", {
          type: "RolesChanged", from: ["Operator"], to: ["Operator", "Viewer"],
        });
      }
      assert.equal(relay.snapshot().writes, 0);
      console.log(JSON.stringify({ phase: mode.slice(2), ...relay.snapshot() }));
      return;
    }
  } finally {
    admin.close();
  }

  let previousScans = 0;
  async function restart() {
    assert(gateway);
    const before = relay.snapshot();
    assert.equal(before.connections, 1);
    assert.equal(before.writes, 1);
    assert(before.groupReads > 0);
    previousScans = before.groupReads;
    console.log(JSON.stringify({ phase: "beforeRestart", ...before }));
    relay.disconnect();
    await gateway.stop("SIGKILL");
    assert.equal(await boot(), "", "Gateway lost the original accounts");
  }
  const { occurrenceId, winner, requestIds } = await runBrowser({
    work, project, view, url: relay.url, password, restart, snapshot: () => relay.snapshot(),
  });
  // The latest watch snapshot can show either decision depending on commit order.
  // Check both IDs through a new read-only session after the browser profiles close.
  const decisions = verifyEvidence(work, occurrenceId, winner);
  assert.deepEqual(decisions.map(decision => decision.request_id), requestIds);
  const observer = await reader(relay.url, "viewer", password);
  try {
    observer.send({ kind: "view.open", project_id: project, view_id: view });
    assert.equal((await observer.next()).kind, "view.definition");
    for (const decision of decisions) {
      observer.send({ kind: "command.lookup", request_id: decision.request_id, action: decision.action });
      assert.deepEqual(await observer.next(), { kind: "command.status", ...decision });
    }
  } finally {
    observer.close();
  }
  assert(gateway);
  await gateway.stop();
  gateway = undefined;
  const after = relay.snapshot();
  assert.equal(after.connections, 2);
  assert(after.groupReads > previousScans);
  // Only the winning request should preflight request, actual and permissive individually.
  assert.equal(after.reads - after.groupReads, 3);
  assert.equal(after.writes, 1);
  console.log(JSON.stringify({
    phase: "verified", winner, occurrenceId, acknowledgedBy: "operator", ...after,
    decisions: decisions.map((decision, index) => ({
      actor: index === 0 ? "operator" : "peer", authorization: "allowed", ...decision,
    })),
  }));
}

try {
  await run();
} finally {
  transport?.close();
  await gateway?.stop();
  await simulator?.stop();
  rmSync(work, { recursive: true, force: true });
}
