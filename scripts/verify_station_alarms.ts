// Node 24+. Build sim-rockwell and openwebhmi-gateway first.
// --browser adds Runtime alarm checks. --commands runs the Runtime arbitration test.
// Both gateways use ephemeral loopback ports and disposable databases.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import { createServer } from "node:http";
import { withChrome } from "./headless_chrome.ts";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { DatabaseSync } from "node:sqlite";
import { loopbackFixture } from "./loopback_fixture.ts";

const work = mkdtempSync(join(tmpdir(), "station-alarms-"));
const binaries = resolve(process.env.CARGO_TARGET_DIR ?? "target", "debug");
const children: ReturnType<typeof spawn>[] = [];
const sockets: WebSocket[] = [];
const project = "cell1-station";
const source = resolve("examples/projects", project);
const password = randomUUID();
let phase = "starting";
const commandCheck = process.argv.includes("--commands");
const browserCheck = commandCheck || process.argv.includes("--browser");
const deadline = AbortSignal.timeout(browserCheck ? 120_000 : 45_000);
const stationFixture = loopbackFixture(work, deadline);
const gateways = new Set<() => Promise<void>>();
type Page = Parameters<Parameters<typeof withChrome>[0]>[0];

// Only the built Runtime entrypoint and its versioned assets are served.
async function withRuntime(
  port: string, token: string, role: "Viewer" | "Operator",
  view: string, checks: (page: Page) => Promise<void>, username = role.toLowerCase(),
) {
  const root = resolve("apps/runtime-web/dist");
  const html = readFileSync(join(root, "index.html"), "utf8")
    .replace("<head>", `<head><meta name="gateway" content="ws://127.0.0.1:${port}">`);
  const assets = new Map([...html.matchAll(/"(\/assets\/[\w.-]+\.(js|css))"/g)]
    .map(([, path, type]) => [path, { type, body: readFileSync(join(root, path)) }] as const));
  const server = createServer((request, response) => {
    const path = request.url?.split("?")[0] ?? "";
    const asset = assets.get(path);
    if (asset) response.writeHead(200, { "Content-Type": asset.type === "js" ? "text/javascript" : "text/css" }).end(asset.body);
    else if (path === "/") response.writeHead(200, { "Content-Type": "text/html; charset=utf-8" }).end(html);
    else response.writeHead(404).end();
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  try {
    const address = server.address();
    assert.ok(address && typeof address !== "string");
    const origin = "http://127.0.0.1:" + address.port;
    phase = role + " Runtime replay";
    await withChrome(async (page) => {
      const { call, receive } = page;
      const identity = JSON.stringify({ name: username, roles: [role] });
      await call("Page.addScriptToEvaluateOnNewDocument", { source: `
        if (location.origin === ${JSON.stringify(origin)}) {
          localStorage.setItem("openwebhmi.sessionToken", ${JSON.stringify(token)});
          localStorage.setItem("openwebhmi.identity", ${JSON.stringify(identity)});
        }` });
      const loaded = receive(message => message.method === "Page.loadEventFired");
      await call("Page.navigate", { url: origin + "/?project=" + project + "&view=" + view });
      await loaded;
      await checks(page);
    });
  } finally {
    server.close();
    server.closeAllConnections();
  }
}

async function expectTrips(page: Page, expected: Record<string, string>) {
  // A disconnected display can also be empty. Require the live empty-state message.
  await waitForDisplay(page, `(() => {
    const expected = ${JSON.stringify(expected)};
    const rows = [...document.querySelectorAll("[data-occurrence-id]")];
    if (rows.length !== Object.keys(expected).length) return false;
    if (!rows.length) return text.includes("No matching alarms.");
    return Object.entries(expected).every(([id, state]) =>
      rows.some(row => row.dataset.occurrenceId === id &&
        row.querySelectorAll('[role="cell"]')[3]?.textContent === state));
  })()`);
}

async function withDisplays(
  port: string, viewer: string, operator: string,
  exercise: (screens: Page[]) => Promise<void>,
) {
  if (!browserCheck) return exercise([]);
  await withRuntime(port, viewer, "Viewer", "trips", async viewerPage => {
    await withRuntime(port, operator, "Operator", "trips", async operatorPage => {
      await exercise([viewerPage, operatorPage]);
      console.log("PASS ·", viewerPage.version, "paused Viewer and live Operator agree through both clears");
    });
  });
}

async function gateway(fixture: typeof stationFixture, args: string[]) {
  const launched = await fixture.start("openwebhmi-gateway", args);
  gateways.add(launched.stop);
  return { ...launched, port: String(launched.port) };
}

async function launch(cwd: string, name: "node" | "sim-rockwell", args: string[], marker: string) {
  const binary = name === "node" ? process.execPath : join(binaries, name + (process.platform === "win32" ? ".exe" : ""));
  const child = spawn(binary, args, {
    cwd,
    windowsHide: true,
    env: {
      SystemRoot: process.env.SystemRoot, PATH: process.env.PATH,
      TEMP: work, TMP: work, NO_COLOR: "1", RUST_LOG: "info",
    },
    stdio: ["ignore", "pipe", "inherit"],
  });
  children.push(child);
  const lines = createInterface({ input: child.stdout });
  const port = await new Promise<string>((resolve, reject) => {
    child.once("error", reject);
    child.once("exit", () => reject(Error(name + " exited before readiness")));
    lines.on("line", line => {
      const match = line.match(/127\.0\.0\.1:(\d+)/);
      if (match && line.includes(marker)) resolve(match[1]);
    });
  });
  return { port, child };
}

async function stop(child: ReturnType<typeof spawn>) {
  if (child.pid && child.exitCode === null && child.signalCode === null) {
    const done = once(child, "exit");
    child.kill();
    await done;
  }
}

async function connect(port: string, username: string, credential: string = password) {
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
  async function next(kind: string | string[]) {
    if (!messages.length && socket.readyState === WebSocket.OPEN)
      await new Promise<void>(resolve => { wake = resolve; });
    const event = messages.shift();
    assert.ok(event, "gateway closed");
    const message = JSON.parse(event.data);
    const expected = Array.isArray(kind) ? kind : [kind];
    assert.ok(expected.includes(message.kind), `${phase}: expected ${expected}, got ${message.code ?? message.kind}`);
    return message;
  }
  send("auth.login", { username, password: credential });
  const result = await next("auth.result");
  assert.ok(result.session_token);
  return { send, next, token: result.session_token };
}

async function waitForDisplay(page: Page, condition: string) {
  return page.evaluate<string>(`new Promise(resolve => {
    const observer = new MutationObserver(check);
    function check() {
      const text = document.body.innerText;
      if (!(${condition})) return;
      observer.disconnect();
      resolve(text);
    }
    observer.observe(document.body, {childList:true,subtree:true,characterData:true,attributes:true});
    check();
  })`);
}

async function review(page: Page, value: number) {
  await waitForDisplay(page, 'text.includes("Actual 10 rpm") && document.querySelector("input[type=number]:enabled")');
  await page.evaluate(`(() => {
    const input = document.querySelector('input[type=number]');
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, '${value}');
    input.dispatchEvent(new Event("input", { bubbles: true }));
  })()`);
  await page.evaluate(`[...document.querySelectorAll("button")].find(button => button.innerText === "Review Speed").click()`);
  await waitForDisplay(page, `text.includes("Confirm ${value} rpm")`);
}

async function runCommands() {
  const signals = [
    ["allowed", "BOOL", "true"], ["remote", "BOOL", "true"],
    ["request", "REAL", "0.0"], ["actual", "REAL", "21.0"],
  ];
  const config = join(work, "Sim.toml");
  writeFileSync(config, signals.map(([name, type, value]) =>
    `[[tag]]\nname="${name}"\ntype="${type}"\nbehavior={kind="latch",value=${value}}\n`).join(""));
  const simulation = await launch(work, "sim-rockwell", [
    "--bind", "127.0.0.1", "--port", "0", "--config", config,
  ], "sim-rockwell listening");
  const root = join(work, "projects", project);
  mkdirSync(join(root, "views"), { recursive: true });
  const projectFile = join(root, "project.toml");
  writeFileSync(projectFile, `schema_version=1
name="Simulated setpoint"
[[drivers]]
id="cell"
type="rockwell"
[drivers.config]
host="127.0.0.1:${simulation.port}"
slot=0
poll_rate_ms=100
` + signals.map(([name]) =>
    `[[tags]]\npath="cell/${name}"\ndriver="cell"\naddress="${name}"\n`).join(""));
  const action = "machine.speed";
  writeFileSync(join(root, "views/speed.json"), JSON.stringify({
    id: "speed", title: "Speed", schema_version: 1,
    root: { id: "speed", kind: "MachineCommand", props: { action, label: "Speed" },
      bindings: [
        { prop: "permitted", source: { kind: "tag", path: "cell/allowed" } },
        { prop: "actual", source: { kind: "tag", path: "cell/actual" } },
      ], children: [] },
  }));
  const policy = join(work, "policy.json");
  writeFileSync(policy, JSON.stringify({ project, commands: [{
    action, view: "speed", roles: ["Operator"], request: "cell/request", remote_mode: "cell/remote",
    feedback: "cell/actual", permissive: "cell/allowed", timeout_ms: 1500,
    setpoint: { unit: "rpm", min: 0, max: 50, scale: 2, offset: 1 },
  }] }));
  const { port, password: bootstrap } = await gateway(stationFixture, [
    "--project", projectFile, "--machine-commands", policy,
  ]);
  const admin = await connect(port, "admin", bootstrap);
  async function login(username: string, role: string) {
    admin.send("user.upsert", { username, roles: [role], password });
    await admin.next("user.list");
    return (await connect(port, username)).token;
  }
  const viewer = await login("viewer", "Viewer");
  const first = await login("operator", "Operator");
  const second = await login("peer", "Operator");
  await withRuntime(port, viewer, "Viewer", "speed", async observer => {
    await waitForDisplay(observer, 'text.includes("Actual 21 raw")');
    assert.equal(await observer.evaluate('document.querySelector("input[type=number]") === null'), true);
    await withRuntime(port, first, "Operator", "speed", async left => {
      await review(left, 15);
      await withRuntime(port, second, "Operator", "speed", async right => {
        await review(right, 19);
        phase = "concurrent setpoint confirmation";
        const confirm = (page: Page) => page.evaluate(
          '[...document.querySelectorAll("button")].find(button => button.innerText.startsWith("Confirm ")).click()');
        await Promise.all([confirm(left), confirm(right)]);
        const results = await Promise.all([left, right].map(page =>
          waitForDisplay(page, 'text.includes("Request rejected") || (text.includes("Request accepted") && text.includes("Accepted "))')));
        assert.equal(results.filter(text => text.includes("Request accepted")).length, 1);
        assert.equal(results.filter(text => text.includes("Request rejected")).length, 1);
        for (const [index, text] of results.entries()) {
          assert.ok(text.includes("Actual 10 rpm"));
          assert.ok(text.includes("Requested " + [15, 19][index] + " rpm"));
        }
        const observed = await waitForDisplay(observer, 'text.includes("Observed ") && text.includes("Actual 21 raw")');
        const audit = new DatabaseSync(join(work, "data", "openwebhmi-audit.sqlite"), { readOnly: true });
        try {
          const records = audit.prepare("SELECT user, payload FROM audit_log WHERE kind='MachineCommand' ORDER BY id")
            .all().map(row => ({ user: row.user, ...JSON.parse(String(row.payload)) }));
          assert.equal(records.length, 6);
          for (const [index, actor] of ["operator", "peer"].entries()) {
            const rows = records.filter(row => row.user === actor);
            assert.deepEqual(rows.map(row => row.stage), ["request", "authorization", "result"]);
            const decision = rows[2].decision;
            assert.ok(rows.every(row => row.request_id === decision.request_id && row.action === action));
            assert.ok(results[index].includes(decision.request_id));
            assert.ok(results[index].includes("Request " + decision.outcome));
            assert.equal(decision.requested, [15, 19][index]);
            assert.equal(decision.accepted, decision.outcome === "accepted" ? decision.requested : undefined);
          }
          assert.ok(records.some(row => row.decision && observed.includes(row.request_id)));
        } finally { audit.close(); }
        console.log("PASS ·", observer.version, "two confirmed setpoints · one accepted · independent actual · Viewer read-only");
      }, "peer");
    });
  });
}

async function run() {
  const { port } = await launch(work, "sim-rockwell", [
    "--bind", "127.0.0.1", "--port", "0", "--config", join(source, "Sim.toml"),
  ], "sim-rockwell listening");
  const endpoint = "127.0.0.1:" + port;
  const sample = join(work, "projects", project);
  mkdirSync(sample, { recursive: true });
  for (const path of ["views", "commands.json", "alarms"])
    cpSync(join(source, path), join(sample, path), { recursive: true });
  const definitions = JSON.parse(readFileSync(join(sample, "alarms/alarms.json"), "utf8"));
  if (browserCheck) writeFileSync(join(sample, "views/trips.json"), JSON.stringify({
    id: "trips", title: "Trips", schema_version: 1,
    root: { id: "trips", kind: "AlarmTable", props: { maxEvents: 1 }, bindings: [], children: [] },
  }));
  const cases = [[101, "station01-jam"], [202, "station01-low-air"]] as const;
  for (const [code, id] of cases) {
    const alarm = definitions.find((entry: { id: string }) => entry.id === id);
    assert.ok(alarm?.enabled && alarm.require_ack && alarm.condition.value.value === code);
  }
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
  const station = () => gateway(stationFixture, [
    "--backup-bind", "127.0.0.1:0", "--project", join(sample, "project.toml"),
    "--machine-commands", join(sample, "commands.json"),
  ]);
  const initial = await station();
  const injection = await gateway(loopbackFixture(injector, deadline), [
    "--project", join(folder, "project.toml"),
  ]);

  phase = "login and authorization";
  const admin = await connect(initial.port, "admin", initial.password);
  for (const [username, role] of [["viewer", "Viewer"], ["operator", "Operator"], ["peer", "Operator"]]) {
    admin.send("user.upsert", { username, roles: [role], password });
    await admin.next("user.list");
  }
  let viewer = await connect(initial.port, "viewer");
  let operator = await connect(initial.port, "operator");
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

  const control = await connect(injection.port, "admin", injection.password);
  control.send("view.open", { project_id: "fixture", view_id: "set" });
  await control.next("view.definition");
  const input = "cell/Cell_faultCode";
  const feedback = "cell/faultCode";
  let stationSignal = admin;
  control.send("tag.subscribe", { paths: [input] });
  stationSignal.send("tag.subscribe", { paths: [feedback] });
  async function observed(client: typeof control, path: string, code: number) {
    const step = phase;
    const waiting = step + " waiting for " + path + " = " + code;
    phase = waiting;
    for (;;) {
      const tag = await client.next("tag.update");
      assert.equal(tag.path, path);
      phase = waiting + ", last sample " + tag.quality + " " + tag.value?.value;
      if (tag.quality === "good" && tag.value.value === code) break;
    }
    phase = step;
  }
  await observed(control, input, 0);
  await observed(stationSignal, feedback, 0);
  async function inject(value: number) {
    // Drain queued snapshots before each asynchronous write, including repeated zeros.
    for (const client of [control, stationSignal]) {
      client.send("ping");
      while ((await client.next(["pong", "tag.update"])).kind !== "pong") continue;
    }
    control.send("tag.write", { path: input, value: { type: "int", value } });
    await observed(control, input, value);
    await observed(stationSignal, feedback, value);
  }

  function checkTrip(event: Awaited<ReturnType<typeof viewer.next>>, alarmId: string, code: number) {
    assert.equal(event.alarm_id, alarmId);
    assert.equal(event.state, "active");
    assert.equal(event.quality, "good");
    assert.equal(event.value.value, code);
    assert.equal(typeof event.occurrence_id, "string");
    assert.ok(event.occurrence_id.length);
    assert.ok(Number.isSafeInteger(event.activated_at_ms));
    assert.equal(event.cleared_at_ms ?? null, null);
    assert.equal(event.acknowledged_at_ms ?? null, null);
  }

  phase = "jam returns to normal without acknowledgment";
  const [jamCode, jam] = cases[0];
  await inject(jamCode);
  const first = await viewer.next("alarm.event");
  checkTrip(first, jam, jamCode);
  await inject(0);
  const pending = await viewer.next("alarm.event");
  assert.equal(pending.occurrence_id, first.occurrence_id);
  assert.equal(pending.activated_at_ms, first.activated_at_ms);
  assert.equal(pending.state, "active");
  assert.equal(pending.value.value, 0);
  assert.equal(pending.quality, "good");
  assert.ok(Number.isSafeInteger(pending.cleared_at_ms));
  assert.equal(pending.acknowledged_at_ms ?? null, null);

  phase = "jam recurrence before restart";
  await inject(jamCode);
  const recurrence = await viewer.next("alarm.event");
  checkTrip(recurrence, jam, jamCode);
  assert.notEqual(recurrence.occurrence_id, pending.occurrence_id);
  // Leave the simulator and injector running with the jam still present.
  phase = "recovering both jam occurrences after station restart";
  await initial.stop();
  gateways.delete(initial.stop);
  const { port: stationPort, backupPort, password: newPassword } = await station();
  assert(!newPassword && backupPort, "Expected the existing user database and a backup listener");
  viewer = await connect(stationPort, "viewer");
  const observer = await connect(stationPort, "viewer");
  operator = await connect(stationPort, "operator");
  const peer = await connect(stationPort, "peer");
  stationSignal = await connect(stationPort, "viewer");
  stationSignal.send("tag.subscribe", { paths: [feedback] });
  await observed(stationSignal, feedback, jamCode);

  async function replay(client: typeof viewer) {
    client.send("alarm.subscribe", { project_id: project });
    const remaining = new Set([pending.occurrence_id, recurrence.occurrence_id]);
    while (remaining.size) {
      const event = await client.next("alarm.event");
      assert.equal(event.alarm_id, jam);
      assert.ok(remaining.has(event.occurrence_id));
      if (event.occurrence_id === pending.occurrence_id) {
        assert.equal(event.state, "active");
        assert.equal(event.quality, "good");
        assert.equal(event.value.value, 0);
        assert.equal(event.activated_at_ms, pending.activated_at_ms);
        assert.equal(event.cleared_at_ms, pending.cleared_at_ms);
        assert.equal(event.acknowledged_at_ms ?? null, null);
      } else {
        assert.equal(event.activated_at_ms, recurrence.activated_at_ms);
        if (event.quality === "stale") continue;
        checkTrip(event, jam, jamCode);
      }
      remaining.delete(event.occurrence_id);
    }
  }
  await Promise.all([replay(viewer), replay(observer)]);

  async function agreedEvent() {
    const [left, right] = await Promise.all([viewer.next("alarm.event"), observer.next("alarm.event")]);
    assert.deepEqual(left, right);
    return left;
  }
  const old = { alarm_id: jam, occurrence_id: pending.occurrence_id };
  phase = "denying viewer and definition-only acknowledgment";
  viewer.send("alarm.ack", old);
  assert.equal((await viewer.next("error")).code, "auth.forbidden");
  operator.send("alarm.ack", { alarm_id: jam });
  assert.equal((await operator.next("error")).code, "alarm.occurrence_required");

  async function race() {
    phase = "two operators racing the older occurrence";
    // Operators do not subscribe. Their ordered pongs delimit the individual
    // request outcomes independently of the two observers' broadcasts.
    const contenders = [{ client: operator, name: "operator" }, { client: peer, name: "peer" }];
    for (const { client, name } of contenders)
      client.send("alarm.ack", { ...old, note: "Race " + name });
    const results = await Promise.all(contenders.map(async ({ client }) => {
      client.send("ping");
      const response = await client.next(["error", "pong"]);
      if (response.kind === "pong") return "accepted";
      assert.equal(response.code, "alarm.stale");
      await client.next("pong");
      return "stale";
    }));
    const winner = contenders[results.indexOf("accepted")]?.name;
    assert.ok(winner);
    assert.equal(results.filter(result => result === "stale").length, 1);
    const terminal = await agreedEvent();
    assert.equal(terminal.occurrence_id, pending.occurrence_id);
    assert.equal(terminal.state, "cleared");
    assert.equal(terminal.who, winner);
    assert.equal(terminal.note, "Race " + winner);
    assert.equal(terminal.activated_at_ms, pending.activated_at_ms);
    assert.equal(terminal.cleared_at_ms, pending.cleared_at_ms);
    assert.ok(Number.isSafeInteger(terminal.acknowledged_at_ms));
    assert.equal(terminal.value.value, 0);
    return terminal;
  }
  const transitions: (string | null)[][] = [];
  const closed: Awaited<ReturnType<typeof race>>[] = [];
  await withDisplays(stationPort, viewer.token, operator.token, async screens => {
    const displays = (expected: Record<string, string>) =>
      Promise.all(screens.map(page => expectTrips(page, expected)));
    const previous = pending.occurrence_id;
    const current = recurrence.occurrence_id;
    await displays({ [previous]: "Normal · needs ack", [current]: "active" });
    const [viewerPage, operatorPage] = screens;
    for (const page of screens) {
      await page.evaluate(`[...document.querySelectorAll("[data-occurrence-id]")]
        .find(row => row.dataset.occurrenceId === ${JSON.stringify(previous)}).click()`);
      await waitForDisplay(page, `document.querySelector('[aria-label="Ack note"]')`);
      assert.equal(await page.evaluate(`document.querySelector('[aria-label="Ack note"]').disabled`), page === viewerPage);
    }

    await viewerPage?.call("Page.setWebLifecycleState", { state: "frozen" });
    try {
      const terminal = await race();
      closed.push(terminal);
      transitions.push(
        [jam, first.occurrence_id, "clear", "active", null, null],
        [jam, current, "clear", "active", null, null],
        [jam, previous, "active", "cleared", terminal.who, "Race " + terminal.who],
      );
      phase = "live Operator receives the race result";
      if (operatorPage) await expectTrips(operatorPage, { [current]: "active" });
    } finally {
      await viewerPage?.call("Page.setWebLifecycleState", { state: "active" });
    }
    phase = "Viewer catches up after acknowledgment";
    await displays({ [current]: "active" });
    for (const [code, alarm_id] of cases) {
      phase = "acknowledging independent occurrence " + alarm_id;
      if (code !== jamCode) await inject(code);
      const active = code === jamCode ? recurrence : await agreedEvent();
      checkTrip(active, alarm_id, code);
      const { occurrence_id } = active;
      if (code !== jamCode) transitions.push([alarm_id, occurrence_id, "clear", "active", null, null]);
      await displays({ [occurrence_id]: "active" });
      operator.send("alarm.ack", { alarm_id, occurrence_id, note: "Loopback check" });
      const ack = await agreedEvent();
      assert.equal(ack.alarm_id, alarm_id);
      assert.equal(ack.occurrence_id, occurrence_id);
      assert.equal(ack.state, "acked");
      assert.equal(ack.who, "operator");
      assert.equal(ack.activated_at_ms, active.activated_at_ms);
      assert.ok(Number.isSafeInteger(ack.acknowledged_at_ms));
      assert.equal(ack.cleared_at_ms ?? null, null);
      await displays({ [occurrence_id]: "acked" });
      phase = "clearing " + alarm_id;
      await inject(0);
      const clear = await agreedEvent();
      assert.equal(clear.alarm_id, alarm_id);
      assert.equal(clear.occurrence_id, occurrence_id);
      assert.equal(clear.state, "cleared");
      assert.equal(clear.quality, "good");
      assert.equal(clear.value.value, 0);
      assert.equal(clear.acknowledged_at_ms, ack.acknowledged_at_ms);
      assert.ok(Number.isSafeInteger(clear.cleared_at_ms));
      await displays({});
      closed.push(clear);
      transitions.push(
        [alarm_id, occurrence_id, "active", "acked", "operator", "Loopback check"],
        [alarm_id, occurrence_id, "acked", "cleared", null, null],
      );
    }
  });

  phase = "checking persisted occurrences and transitions";
  function verifyJournal(directory: string) {
    const db = new DatabaseSync(join(directory, "data", "openwebhmi-alarms.sqlite"), { readOnly: true });
    try {
      const rows = db.prepare("SELECT alarm_id, occurrence_id, from_state, to_state, who, note, ts_ms FROM alarm_journal ORDER BY rowid").all();
      assert.deepEqual(rows.map(({ ts_ms, ...transition }) => Object.values(transition)), transitions);
      const occurrences = db.prepare("SELECT occurrence_id, terminal, event FROM alarm_occurrences WHERE project_id = ? ORDER BY occurrence_id").all(project);
      assert.equal(occurrences.length, 3);
      for (const event of closed) {
        const saved = occurrences.find(row => row.occurrence_id === event.occurrence_id);
        assert.equal(saved?.terminal, 1);
        const record = JSON.parse(String(saved.event));
        assert.equal(record.activated_at_ms, event.activated_at_ms);
        assert.equal(record.cleared_at_ms, event.cleared_at_ms);
        assert.equal(record.acknowledged_at_ms, event.acknowledged_at_ms);
      }
      return { rows, occurrences };
    } finally { db.close(); }
  }
  const original = verifyJournal(work);

  phase = "exporting station alarm history";
  assert(backupPort);
  const exporter = await connect(stationPort, "admin", initial.password);
  const requestId = randomUUID();
  exporter.send("project.export", {
    request_id: requestId, project_id: project, include_historian: false, include_alarm_journal: true,
  });
  const ready = await exporter.next("project.export_ready");
  assert.equal(ready.request_id, requestId);
  assert(ready.download_url.startsWith(`/api/projects/${project}/backup/`));
  const download = await fetch(`http://127.0.0.1:${backupPort}${ready.download_url}`, { redirect: "error", signal: deadline });
  assert.equal(download.status, 200);
  const backup = await download.arrayBuffer();
  assert.equal(backup.byteLength, ready.size_bytes);

  // A fresh, empty project prevents live station activity from supplying missing history.
  phase = "restoring station alarm history";
  const destination = join(work, "restore");
  const root = join(destination, "projects", project);
  mkdirSync(root, { recursive: true });
  const file = join(root, "project.toml");
  writeFileSync(file, 'schema_version = 1\nname = "Restore check"\n');
  const target = await loopbackFixture(destination, deadline).start("openwebhmi-gateway", [
    "--project", file, "--backup-bind", "127.0.0.1:0",
  ]);
  try {
    assert(target.backupPort);
    const restorer = await connect(String(target.port), "admin", target.password);
    const response = await fetch(`http://127.0.0.1:${target.backupPort}/api/projects/${project}/restore?mode=replace`, {
      method: "POST", body: backup, redirect: "error", signal: deadline,
      headers: { Authorization: "Bearer " + restorer.token },
    });
    assert.equal(response.status, 200);
    assert.equal((await response.json()).ok, true);
  } finally {
    await target.stop();
  }
  assert.deepEqual(verifyJournal(destination), original);
  console.log("PASS · restored all transitions and occurrence records in a separate gateway");

  phase = "standalone station reports";
  const dist = join(work, "dist");
  mkdirSync(dist);
  writeFileSync(join(dist, "index.html"), "Station test");
  writeFileSync(join(dist, "station-gateway.txt"), "ws://127.0.0.1:" + stationPort);
  const archive = new DatabaseSync(join(work, "parts.sqlite"));
  archive.exec(`CREATE TABLE cycles(run, cycle, passed, failed, part, result, observed_utc);
     INSERT INTO cycles VALUES ('station-01',1,1,0,'AC-000001','Pass','2026-12-21T00:00:00Z')`);
  archive.close();
  const { port: portWeb } = await launch(work, "node", [
    resolve("apps/runtime-web/serveStation.ts"), "--dist", dist,
    "--db", join(work, "parts.sqlite"), "--journal", join(work, "data", "openwebhmi-alarms.sqlite"),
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
  assert.equal(rows.length, 8);
  assert.equal(rows[0].to_state, "cleared");
  assert.equal(rows[1].who, "operator");
  assert.equal(rows[1].note, "Loopback check");
  assert.equal((await (await request("json", operator.token)).json()).count, 1);
  for (const format of ["csv", "pdf"]) {
    const response = await request(format, viewer.token);
    assert.equal(response.status, 200);
    assert.ok((await response.text()).includes("AC-000001"));
  }
  console.log("PASS · station restart · two observers · operator race · viewer and legacy denial · eight journal transitions · standalone reports");
}

try {
  await Promise.race([commandCheck ? runCommands() : run(), once(deadline, "abort").then(() => {
    throw Error("Timeout during " + phase);
  })]);
} finally {
  for (const socket of sockets) socket.close();
  await Promise.all([...gateways].map(stopGateway => stopGateway()));
  await Promise.all(children.map(stop));
  rmSync(work, { recursive: true, force: true });
}
