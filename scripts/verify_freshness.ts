// Node 24+. Build openwebhmi-gateway and sim-modbus before running this script.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { on, once } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createConnection, createServer, type Socket } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { stripVTControlCharacters } from "node:util";

const browser = process.argv[2] === "--browser";
assert.equal(process.argv.length, browser ? 3 : 2, "Usage: node scripts/verify_freshness.ts [--browser]");
const work = mkdtempSync(join(tmpdir(), "openwebhmi-freshness-"));
const project = join(work, "projects", "freshness");
const data = join(work, "data");
const host = "127.0.0.1";
const path = "cell/ready";
const reference = "reference/ready";
const zero = { type: "int", value: 0 };
const signal = AbortSignal.timeout(180_000);
const environment = {
  SystemRoot: process.env.SystemRoot, PATH: process.env.PATH,
  TEMP: work, TMP: work, NO_COLOR: "1", RUST_LOG: "info",
};
const credentials = {
  OPENWEBHMI_JWT_SECRET: randomBytes(32).toString("hex"),
  OPENWEBHMI_AUDIT_HMAC_KEY: randomBytes(32).toString("hex"),
};

function configure(port: number) {
  mkdirSync(join(project, "views"), { recursive: true });
  mkdirSync(data);
  const component = (id: string, kind: string, props: object, tag = path) => ({
    id, kind, props, children: [],
    bindings: [{ prop: kind === "Indicator" ? "state" : "value", source: { kind: "tag", path: tag } }],
  });
  const number = { format: "number", decimals: 0 };
  const children = [
    component("periodic", "ValueDisplay", number),
    component("reference", "ValueDisplay", number, reference),
    component("gauge", "Gauge", { min: 0, max: 100, units: "" }),
    component("progress", "ProgressBar", { min: 0, max: 100, orientation: "horizontal", showLabel: true, fillColor: "#1f4e79" }),
    component("indicator", "Indicator", { mapping: {}, onColor: "#16a34a", offColor: "#9aa5b1" }),
  ];
  writeFileSync(join(project, "views/home.json"), JSON.stringify({
    id: "home", title: "Freshness", schema_version: 1,
    root: { id: "root", kind: "Container", props: { direction: "column", gap: 8 }, bindings: [], children },
  }));
  writeFileSync(join(project, "project.toml"), `schema_version = 1
name = "Freshness"
` + ["cell", "reference"].map(id => `
[[drivers]]
id = "${id}"
type = "modbus"
[drivers.config]
transport = "tcp"
host = "${host}"
port = ${port}
poll_rate_ms = 100
request_timeout_ms = 90000
${id === "cell" ? "freshness_timeout_ms = 1200" : ""}
[[tags]]
path = "${id}/ready"
driver = "${id}"
address = "1/holding/0:1:u16"
${id === "cell" ? "[tags.history]\nrate_ms = 1\ndeadband = 1.0" : ""}
`).join(""));
}

async function start(name: string, marker: string, args: string[] = []) {
  const binary = resolve(process.env.CARGO_TARGET_DIR ?? "target", "debug",
    name + (process.platform === "win32" ? ".exe" : ""));
  const child = spawn(binary, ["--bind", host + ":0", ...args], {
    cwd: work, windowsHide: true, signal,
    env: name === "sim-modbus" ? environment : { ...environment, ...credentials },
    stdio: ["ignore", "pipe", "pipe"],
  });
  child.stderr.resume();
  const exited = new Promise<void>(done => child.once("close", () => done()));
  const stop = async () => { child.kill(); await exited; };
  let password = "";
  try {
    const port = await new Promise<number>((ready, reject) => {
      child.on("error", reject);
      child.once("exit", () => reject(Error(name + " exited before readiness")));
      createInterface({ input: child.stdout }).on("line", raw => {
        const line = stripVTControlCharacters(raw);
        if (line.includes("generated first-run admin password"))
          password = line.match(/password=(\S+)/)?.[1] ?? "";
        const match = line.match(/127\.0\.0\.1:(\d+)/);
        if (line.includes(marker) && match) ready(Number(match[1]));
      });
    });
    return { port, password, stop };
  } catch (error) {
    await stop();
    throw error;
  }
}

// Withhold real simulator replies on both TCP connections. Neither endpoint is disconnected.
const peers = new Set<Socket>();
let blocked: ReturnType<typeof Promise.withResolvers<void>> | undefined;
const pending = new Map<Socket, () => void>();
signal.addEventListener("abort", () => blocked?.reject(signal.reason), { once: true });
let accepted = 0;
let simulator: Awaited<ReturnType<typeof start>> | undefined;
let gateway: Awaited<ReturnType<typeof start>> | undefined;
const relay = createServer(client => {
  if (!simulator) return client.destroy();
  accepted++;
  peers.add(client);
  const source = createConnection({ host, port: simulator.port });
  client.on("error", () => source.destroy());
  source.on("error", () => client.destroy());
  client.on("close", () => { peers.delete(client); source.destroy(); });
  source.on("close", () => client.destroy());
  client.pipe(source);
  source.on("data", bytes => {
    if (!blocked) return client.write(bytes);
    source.pause();
    pending.set(client, () => { client.write(bytes); source.resume(); });
    if (pending.size === 2) blocked.resolve();
  });
});

function freeze() {
  assert(!blocked);
  blocked = Promise.withResolvers<void>();
  return blocked.promise;
}

async function release() {
  assert(blocked && pending.size === 2 && peers.size === 2);
  blocked = undefined;
  for (const [client, forward] of pending) {
    assert(peers.has(client) && !client.destroyed, "Modbus connection lost during silence");
    forward();
  }
  pending.clear();
}

async function loseSource() {
  if (relay.listening) relay.close();
  for (const socket of peers) socket.destroy();
  await simulator?.stop();
  simulator = undefined;
}

let password = "";
async function restartFrozen() {
  if (gateway) {
    const closed = [...peers].map(socket => new Promise<void>(done => socket.once("close", () => done())));
    await gateway.stop();
    await Promise.all(closed);
  }
  accepted = 0;
  const held = freeze();
  gateway = await start("openwebhmi-gateway", "gateway listening", [
    "--data-dir", data, "--project", join(project, "project.toml"),
  ]);
  if (password) assert(!gateway.password, "Restart unexpectedly initialized new users");
  else password = gateway.password;
  assert(password, "Missing bootstrap credential");
  await held;
  assert.equal(accepted, 2);
  return "ws://" + host + ":" + gateway.port;
}

async function reader(url: string) {
  const socket = new WebSocket(url);
  await once(socket, "open", { signal });
  const messages = on(socket, "message", { signal, close: ["close"] });
  const send = (message: object) => socket.send(JSON.stringify(message));
  async function next() {
    const event = await messages.next();
    assert(!event.done, "Reader disconnected");
    const message = JSON.parse(event.value[0].data);
    if (message.kind === "error") throw Error("Gateway error " + message.code);
    return message;
  }
  send({ kind: "auth.login", username: "admin", password });
  assert((await next()).session_token, "Login failed");
  return { send, next, close: () => socket.close() };
}

type Reader = Awaited<ReturnType<typeof reader>>;
async function sample(reader: Reader, expectedPath = path) {
  const message = await reader.next();
  assert.equal(message.kind, "tag.update");
  assert.equal(message.path, expectedPath);
  assert.deepEqual(message.value, zero);
  assert(Number.isSafeInteger(message.driver_ts_ms) && message.driver_ts_ms > 0);
  return message;
}

const expectedHistory: { quality: string; ts_ms: number; value: typeof zero }[] = [];

async function exercise(boot: number) {
  const url = await restartFrozen();
  const active = await reader(url);
  let late: Reader | undefined;
  try {
    active.send({ kind: "tag.subscribe", paths: [path] });
    active.send({ kind: "ping" });
    assert.equal((await active.next()).kind, "pong", "Cold cache published before first reply");
    await release();
    const first = await sample(active);
    let good = first;
    assert.equal(good.quality, "good");
    await freeze();
    let stale = await sample(active);
    while (stale.quality === "good") {
      good = stale;
      stale = await sample(active);
    }
    assert.equal(stale.quality, "stale");
    assert.equal(stale.driver_ts_ms, good.driver_ts_ms);
    assert(stale.ts > good.ts);
    late = await reader(url);
    late.send({ kind: "tag.subscribe", paths: [path, reference] });
    assert.deepEqual(await sample(late), stale);
    assert.equal((await sample(late, reference)).quality, "good");
    late.send({ kind: "tag.unsubscribe", paths: [reference] });
    late.send({ kind: "ping" });
    assert.equal((await late.next()).kind, "pong");
    await release();
    const recovered = await sample(active);
    assert.equal(recovered.quality, "good");
    // A catch-up poll can start in the same millisecond as the previous scan.
    assert(recovered.driver_ts_ms >= stale.driver_ts_ms);
    assert(recovered.ts > stale.ts);
    assert.deepEqual(await sample(late), recovered);
    assert.equal(accepted, 2, "A driver reconnected during the open-socket test");
    late.send({ kind: "tag.unsubscribe", paths: [path] });
    late.send({ kind: "ping" });
    while ((await late.next()).kind !== "pong") { /* drain updates queued before unsubscribe */ }
    // History commits independently of WebSocket delivery. Check on each fresh scan.
    for (const { quality, ts } of [first, stale, recovered]) {
      expectedHistory.push({ quality, ts_ms: ts, value: zero });
    }
    for (;;) {
      const scan = await sample(active);
      assert.equal(scan.quality, "good");
      if (scan.driver_ts_ms === recovered.driver_ts_ms) continue;
      assert(scan.driver_ts_ms > recovered.driver_ts_ms);
      late.send({ kind: "history.read", request_id: "check", tag_path: path,
        t_start_ms: 0, t_end_ms: Date.now(), aggregation: "raw", max_points: 100 });
      const history = await late.next();
      assert.equal(history.kind, "history.result");
      assert.deepEqual(history.points, expectedHistory.slice(0, history.points.length));
      if (history.points.length === expectedHistory.length) break;
    }
    console.log("PASS · boot", boot, "· cold cache, typed zero, stale, late reader, unchanged recovery, raw history");
  } finally {
    active.close();
    late?.close();
  }
}

try {
  simulator = await start("sim-modbus", "sim-modbus listening");
  relay.listen(0, host);
  await once(relay, "listening", { signal });
  const address = relay.address();
  assert(address && typeof address === "object");
  configure(address.port);
  for (const boot of [1, 2]) await exercise(boot);
  if (browser) {
    const { runBrowser } = await import("./check_freshness.ts");
    await runBrowser({ work, username: "admin", password, restartFrozen, freeze, release, loseSource });
  }
} finally {
  await gateway?.stop();
  if (simulator) await loseSource();
  rmSync(work, { recursive: true, force: true });
}
