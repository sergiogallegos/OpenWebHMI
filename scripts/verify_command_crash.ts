// Node 24+. Build openwebhmi-gateway and sim-modbus before running this script.
import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createConnection, createServer, type Server, type Socket } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { loopbackFixture } from "./loopback_fixture.ts";

const browser = process.argv[2] === "--browser";
assert.equal(process.argv.length, browser ? 3 : 2, "Usage: node scripts/verify_command_crash.ts [--browser]");
const work = mkdtempSync(join(tmpdir(), "openwebhmi-command-"));
const signal = AbortSignal.timeout(120_000);
const { start, reader } = loopbackFixture(work, signal);
const host = "127.0.0.1";
const project = "crash-test";
const view = "machine";
const action = "machine.start";
const username = "operator";
const password = randomUUID();
const viewerPassword = randomUUID();
const root = join(work, "projects", project);
const policy = join(work, "policy.json");
const viewId = { project_id: project, view_id: view };

function configure(port: number) {
  mkdirSync(join(root, "views"), { recursive: true });
  writeFileSync(join(root, "project.toml"), `schema_version = 1
name = "Command recovery"
[[drivers]]
id = "cell"
type = "modbus"
[drivers.config]
transport = "tcp"
host = "${host}"
port = ${port}
poll_rate_ms = 100
request_timeout_ms = 10000
` + ["allowed", "request", "actual"].map((name, index) => `
[[tags]]
path = "cell/${name}"
driver = "cell"
address = "1/coils/${index}"
`).join(""));
  writeFileSync(join(root, "views", view + ".json"), JSON.stringify({
    id: view, title: "Command recovery", schema_version: 1,
    root: { id: "start", kind: "MachineCommand", props: { action, label: "Start" },
      bindings: [
        { prop: "permitted", source: { kind: "tag", path: "cell/allowed" } },
        { prop: "actual", source: { kind: "tag", path: "cell/actual" } },
      ], children: [] },
  }));
  writeFileSync(policy, JSON.stringify({ project, commands: [{
    action, view, roles: ["Operator"], request: "cell/request",
    feedback: "cell/actual", permissive: "cell/allowed", timeout_ms: 5000,
  }] }));
}

type Process = Awaited<ReturnType<typeof start>>;
let simulator: Process | undefined;
let gateway: Process | undefined;
let destination = Promise.withResolvers<number>();
const clients = new Set<Socket>();

async function listen(server: Server) {
  server.listen(0, host);
  await once(server, "listening", { signal });
  const address = server.address();
  assert(address && typeof address === "object");
  return address.port;
}

function upstream(client: Socket, port: number) {
  const source = createConnection({ host, port });
  clients.add(client);
  client.on("close", () => { clients.delete(client); source.destroy(); });
  client.on("error", () => source.destroy());
  source.on("close", () => client.destroy());
  source.on("error", () => client.destroy());
  return source;
}

// Runtime reconnects to one URL even though each gateway gets a new ephemeral listener.
const web = createServer(async client => {
  clients.add(client);
  client.once("close", () => clients.delete(client));
  client.once("error", () => client.destroy());
  const port = await destination.promise;
  if (!client.destroyed) client.pipe(upstream(client, port)).pipe(client);
});

// Modbus TCP can fragment or combine frames. The MBAP length includes the unit ID.
function frames(socket: Socket, receive: (frame: Buffer) => void) {
  let input = Buffer.alloc(0);
  socket.on("data", chunk => {
    assert(Buffer.isBuffer(chunk));
    input = Buffer.concat([input, chunk]);
    while (input.length >= 7) {
      const length = 6 + input.readUInt16BE(4);
      assert(length >= 8 && length <= 260);
      if (input.length < length) break;
      receive(input.subarray(0, length));
      input = input.subarray(length);
    }
  });
}

const applied = Promise.withResolvers<void>();
const writes: Buffer[] = [];
const modbus = createServer(client => {
  assert(simulator);
  const source = upstream(client, simulator.port);
  frames(client, frame => {
    if (frame[7] !== 1) writes.push(frame);
    source.write(frame);
  });
  frames(source, frame => {
    if (frame[7] === 5) {
      // FC5 echoes a successful write after the simulator updates the coil.
      assert.equal(writes.length, 1);
      assert.deepEqual(frame, writes[0]);
      assert.deepEqual([...frame.subarray(6)], [1, 5, 0, 1, 255, 0]);
      applied.resolve();
      return;
    }
    client.write(frame);
  });
});

async function probe(request: boolean) {
  assert(simulator);
  const socket = createConnection({ host, port: simulator.port, signal });
  try {
    const response = new Promise<Buffer>((resolve, reject) => {
      frames(socket, resolve);
      socket.once("error", reject);
      socket.once("close", () => reject(Error("Simulator closed before readback")));
    });
    socket.write(Buffer.from([0, 1, 0, 0, 0, 6, 1, 1, 0, 0, 0, 3]));
    // Allowed stays true and independent feedback stays false.
    assert.deepEqual([...(await response)], [0, 1, 0, 0, 0, 4, 1, 1, 1, request ? 3 : 1]);
  } finally {
    socket.destroy();
  }
}

async function boot() {
  gateway = await start("openwebhmi-gateway", [
    "--project", join(root, "project.toml"), "--machine-commands", policy,
  ]);
  destination.resolve(gateway.port);
  return gateway.password;
}

async function restart() {
  assert(gateway);
  destination = Promise.withResolvers<number>();
  await gateway.stop("SIGKILL");
  await probe(true);
  assert(!(await boot()), "Restart bootstrapped a new user database");
}

async function crashAndRestart(earlyReply: Promise<never>) {
  signal.throwIfAborted();
  await Promise.race([
    applied.promise,
    earlyReply,
    once(signal, "abort").then(() => signal.throwIfAborted()),
  ]);
  await restart();
}

async function operator(url: string) {
  const client = await reader(url, username, password);
  client.send({ kind: "view.open", ...viewId });
  const offer = await client.next();
  assert.equal(offer.kind, "command.ready");
  assert.deepEqual(offer.actions, [action]);
  assert.equal((await client.next()).kind, "view.definition");
  return { ...client, id: offer.request_id };
}

async function verifyRecovery(url: string, request_id: string, retry: boolean) {
  const client = await operator(url);
  try {
    assert.notEqual(client.id, request_id);
    const lookup = { kind: "command.lookup", request_id, action };
    const status = { kind: "command.status", request_id, action, outcome: "timeout", reason: "gateway_interrupted" };
    client.send(lookup);
    assert.deepEqual(await client.next(), status);
    client.send({ kind: "command.watch", ...viewId });
    assert.deepEqual(await client.next(), status);
    if (retry) {
      client.send({ kind: "command.request", request_id, action });
      assert.deepEqual(await client.next(), {
        kind: "command.result", request_id, outcome: "rejected", reason: "not_authorized",
      });
      client.send(lookup);
      assert.deepEqual(await client.next(), status);
    }
  } finally {
    client.close();
  }
}

function verifyAudit() {
  const audit = new DatabaseSync(join(work, "data", "openwebhmi-audit.sqlite"), { readOnly: true });
  try {
    const rows = audit.prepare("SELECT user, payload FROM audit_log WHERE kind='MachineCommand' ORDER BY id")
      .all().map(row => ({ user: row.user, ...JSON.parse(String(row.payload)) }));
    const expected = [["request", "received"], ["authorization", "allowed"]];
    if (!browser) expected.push(["request", "received"], ["authorization", "denied"], ["result", "not_authorized"]);
    assert.deepEqual(rows.map(row => [row.stage, row.reason]), expected);
    assert(rows.every(row => row.user === username && row.action === action &&
      row.request_id === rows[0].request_id && !row.decision));
    assert(rows[1].dispatch_intent);
  } finally {
    audit.close();
  }
}

try {
  simulator = await start("sim-modbus");
  await probe(false);
  configure(await listen(modbus));
  const url = "ws://" + host + ":" + await listen(web);
  const admin = await reader(url, "admin", await boot());
  try {
    admin.send({ kind: "user.upsert", username, password, roles: ["Operator"] });
    assert.equal((await admin.next()).kind, "user.list");
    if (browser) {
      admin.send({ kind: "user.upsert", username: "viewer", password: viewerPassword, roles: ["Viewer"] });
      assert.equal((await admin.next()).kind, "user.list");
    }
    admin.send({ kind: "tag.subscribe", paths: ["cell/allowed"] });
    const allowed = await admin.next();
    assert.equal(allowed.quality, "good");
    assert.deepEqual(allowed.value, { type: "bool", value: true });
  } finally {
    admin.close();
  }
  if (browser) {
    const { runBrowser } = await import("./check_command_crash.ts");
    await runBrowser({ work, username, password, viewerPassword, url, project, view, action, crashAndRestart });
  } else {
    const first = await operator(url);
    first.send({ kind: "command.request", action, request_id: first.id });
    await crashAndRestart(first.next().then(message => {
      throw Error(`Gateway returned ${message.kind} (${message.reason}) before the held reply, writes: ${writes.length}`);
    }));
    await verifyRecovery(url, first.id, true);
    await restart();
    await verifyRecovery(url, first.id, false);
  }
  await gateway?.stop();
  gateway = undefined;
  verifyAudit();
  await probe(true);
  assert.equal(writes.length, 1);
  console.log("PASS · one applied Modbus write, held reply, gateway crash, retained audit and independent feedback");
} finally {
  if (web.listening) web.close();
  if (modbus.listening) modbus.close();
  for (const client of clients) client.destroy();
  await gateway?.stop();
  await simulator?.stop();
  rmSync(work, { recursive: true, force: true });
}
