// Node 24+. Build sim-rockwell and openwebhmi-gateway first.
// Both gateways use ephemeral loopback ports and disposable databases.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { DatabaseSync } from "node:sqlite";

const work = mkdtempSync(join(tmpdir(), "station-alarms-"));
const binaries = resolve(process.env.CARGO_TARGET_DIR ?? "target", "debug");
const children: ReturnType<typeof spawn>[] = [];
const sockets: WebSocket[] = [];
const project = "cell1-station";
const source = resolve("examples/projects", project);
const password = randomUUID();
let phase = "starting";

async function launch(cwd: string, name: string, args: string[], marker: string) {
  const binary = name === "node" ? process.execPath : join(binaries, name + (process.platform === "win32" ? ".exe" : ""));
  const child = spawn(binary, args, {
    cwd,
    env: { ...process.env, OPENWEBHMI_JWT_SECRET: randomUUID(), RUST_LOG: "info" },
    stdio: ["ignore", "pipe", "inherit"],
  });
  children.push(child);
  const lines = createInterface({ input: child.stdout });
  return new Promise<string>((resolve, reject) => {
    child.once("error", reject);
    child.once("exit", () => reject(Error(name + " exited before readiness")));
    lines.on("line", line => {
      const match = line.match(/127\.0\.0\.1:(\d+)/);
      if (match && line.includes(marker)) resolve(match[1]);
    });
  });
}

async function connect(port: string, username: string) {
  const socket = new WebSocket("ws://127.0.0.1:" + port);
  sockets.push(socket);
  const messages: MessageEvent[] = [];
  let wake: (() => void) | undefined;
  socket.onmessage = event => { messages.push(event); wake?.(); };
  socket.onclose = () => wake?.();
  await once(socket, "open");
  function send(kind: string, fields: object = {}) {
    socket.send(JSON.stringify({ kind, ...fields }));
  }
  async function next(kind: string) {
    if (!messages.length && socket.readyState === WebSocket.OPEN)
      await new Promise<void>(resolve => { wake = resolve; });
    const event = messages.shift();
    assert.ok(event, "gateway closed");
    const message = JSON.parse(event.data);
    assert.equal(message.kind, kind, message.code ?? "unexpected response");
    return message;
  }
  send("auth.login", { username, password });
  const result = await next("auth.result");
  assert.ok(result.session_token);
  return { send, next, token: result.session_token };
}

async function run() {
  const port = await launch(work, "sim-rockwell", [
    "--bind", "127.0.0.1", "--port", "0", "--config", join(source, "Sim.toml"),
  ], "sim-rockwell listening");
  const endpoint = "127.0.0.1:" + port;
  const sample = join(work, "projects", project);
  mkdirSync(sample, { recursive: true });
  for (const path of ["views", "commands.json", "alarms"])
    cpSync(join(source, path), join(sample, path), { recursive: true });
  const config = readFileSync(join(source, "project.toml"), "utf8");
  assert.deepEqual(config.match(/^host = .*$/gm), ['host = "127.0.0.1"']);
  assert.equal(config.match(/^\[\[drivers\]\]/gm)?.length, 1);
  writeFileSync(join(sample, "project.toml"), config.replace("127.0.0.1", endpoint));

  // Inject a DINT into the simulator through a separate, minimal gateway.
  // The station's command policy and client roles never gain raw write access.
  const injector = join(work, "injector");
  const folder = join(injector, "projects", "fixture");
  mkdirSync(join(folder, "views"), { recursive: true });
  writeFileSync(join(folder, "project.toml"), `schema_version = 1
name = "fixture"
[[drivers]]
id = "cell"
type = "rockwell"
[drivers.config]
host = "${endpoint}"
slot = 0
poll_rate_ms = 100
[[tags]]
path = "cell/Cell_faultCode"
driver = "cell"
address = "Cell_faultCode"
`);
  writeFileSync(join(folder, "views/set.json"), JSON.stringify({
    id: "set", title: "Fixture", schema_version: 1,
    root: { id: "set", kind: "NumericInput", props: { tagPath: "cell/Cell_faultCode" }, bindings: [], children: [] },
  }));
  const args = ["--bind", "127.0.0.1:0", "--admin-password", password, "--project"];
  const stationPort = await launch(work, "openwebhmi-gateway", [
    ...args, join(sample, "project.toml"), "--machine-commands", join(sample, "commands.json"),
  ], "gateway listening");
  const injectorPort = await launch(injector, "openwebhmi-gateway", [
    ...args, join(folder, "project.toml"),
  ], "gateway listening");

  phase = "login and authorization";
  const admin = await connect(stationPort, "admin");
  for (const role of ["Viewer", "Operator"]) {
    admin.send("user.upsert", { username: role.toLowerCase(), roles: [role], password });
    await admin.next("user.list");
  }
  const viewer = await connect(stationPort, "viewer");
  const operator = await connect(stationPort, "operator");
  const machine = { project_id: project, view_id: "machine" };
  viewer.send("view.open", machine);
  await viewer.next("view.definition");
  operator.send("view.open", machine);
  const offer = await operator.next("command.ready");
  await operator.next("view.definition");
  const policy = JSON.parse(readFileSync(join(sample, "commands.json"), "utf8"));
  assert.deepEqual(offer.actions.sort(), policy.commands.map((c: { action: string }) => c.action).sort());
  viewer.send("command.request", { request_id: randomUUID(), action: "station01.clamp" });
  assert.equal((await viewer.next("command.result")).reason, "not_authorized");
  operator.send("command.request", { request_id: offer.request_id, action: "station01.clamp" });
  assert.equal((await operator.next("command.result")).reason, "not_permitted");
  await operator.next("command.ready");
  viewer.send("alarm.subscribe", { project_id: project });
  viewer.send("ping");
  await viewer.next("pong");

  const control = await connect(injectorPort, "admin");
  control.send("view.open", { project_id: "fixture", view_id: "set" });
  await control.next("view.definition");
  control.send("tag.subscribe", { paths: ["cell/Cell_faultCode"] });
  async function observed(code: number) {
    for (;;) {
      const tag = await control.next("tag.update");
      if (tag.quality === "good" && tag.value.value === code) return;
    }
  }
  await observed(0);
  const cases = [[101, "station01-jam"], [202, "station01-low-air"]] as const;
  for (const [code, alarm_id] of cases) {
    async function inject(value: number) {
      control.send("tag.write", { path: "cell/Cell_faultCode", value: { type: "int", value } });
      await observed(value);
    }
    phase = "activating " + alarm_id;
    await inject(code);
    const active = await viewer.next("alarm.event");
    assert.equal(active.alarm_id, alarm_id);
    assert.equal(active.quality, "good");
    assert.equal(active.state, "active");
    assert.equal(active.value.value, code);
    phase = "acknowledging " + alarm_id;
    viewer.send("alarm.ack", { alarm_id });
    assert.equal((await viewer.next("error")).code, "auth.forbidden");
    operator.send("alarm.ack", { alarm_id, note: "Loopback check" });
    const ack = await viewer.next("alarm.event");
    assert.equal(ack.alarm_id, alarm_id);
    assert.equal(ack.state, "acked");
    assert.equal(ack.who, "operator");
    phase = "clearing " + alarm_id;
    await inject(0);
    const clear = await viewer.next("alarm.event");
    assert.equal(clear.alarm_id, alarm_id);
    assert.equal(clear.state, "cleared");
    assert.equal(clear.quality, "good");
    assert.equal(clear.value.value, 0);
  }
  const db = new DatabaseSync(join(work, "openwebhmi-alarms.sqlite"), { readOnly: true });
  try {
    const rows = db.prepare("SELECT alarm_id, from_state, to_state, who, note FROM alarm_journal ORDER BY rowid").all();
    assert.deepEqual(rows.map(row => Object.values(row)), cases.flatMap(([, id]) => [
      [id, "clear", "active", null, null],
      [id, "active", "acked", "operator", "Loopback check"],
      [id, "acked", "cleared", null, null],
    ]));
  } finally { db.close(); }
  phase = "standalone station reports";
  const dist = join(work, "dist");
  mkdirSync(dist);
  writeFileSync(join(dist, "index.html"), "Station test");
  writeFileSync(join(dist, "station-gateway.txt"), "ws://127.0.0.1:" + stationPort);
  const archive = new DatabaseSync(join(work, "parts.sqlite"));
  archive.exec(`CREATE TABLE cycles(run, cycle, passed, failed, part, result, observed_utc);
     INSERT INTO cycles VALUES ('station-01',1,1,0,'AC-000001','Pass','2026-12-21T00:00:00Z')`);
  archive.close();
  const portWeb = await launch(work, "node", [
    resolve("apps/runtime-web/serveStation.ts"), "--dist", dist,
    "--db", join(work, "parts.sqlite"), "--journal", join(work, "openwebhmi-alarms.sqlite"),
  ], "Station listening");
  const origin = "http://127.0.0.1:" + portWeb;
  assert.equal(await (await fetch(origin + "/?project=cell1-station&view=machine")).text(), "Station test");
  assert.equal((await fetch(origin + "/parts.sqlite")).status, 404);
  function request(format: string, token: string, site = "same-origin") {
    return fetch(origin + "/station-production/" + format, {
      headers: { Authorization: "Bearer " + token, "Sec-Fetch-Site": site },
    });
  }
  assert.equal((await request("alarms", "bad")).status, 403);
  assert.equal((await request("alarms", viewer.token, "cross-site")).status, 403);
  const history = await request("alarms", viewer.token);
  assert.equal(history.status, 200);
  assert.equal(history.headers.get("cache-control"), "no-store");
  const { rows } = await history.json();
  assert.equal(rows.length, 6);
  assert.equal(rows[0].to_state, "cleared");
  assert.equal(rows[1].who, "operator");
  assert.equal(rows[1].note, "Loopback check");
  assert.equal((await (await request("json", operator.token)).json()).count, 1);
  for (const format of ["csv", "pdf"]) {
    const response = await request(format, viewer.token);
    assert.equal(response.status, 200);
    assert.ok((await response.text()).includes("AC-000001"));
  }
  console.log("PASS · Viewer/Operator permissions · jam and low air · six journal transitions · standalone reports");
}

try {
  await Promise.race([run(), once(AbortSignal.timeout(45000), "abort").then(() => {
    throw Error("Timeout during " + phase);
  })]);
} finally {
  for (const socket of sockets) socket.close();
  await Promise.all(children.map(async child => {
    if (child.pid && child.exitCode === null && child.signalCode === null) {
      const done = once(child, "exit");
      child.kill();
      await done;
    }
  }));
  rmSync(work, { recursive: true, force: true });
}
