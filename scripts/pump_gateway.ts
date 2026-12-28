// Exercise the selected simulation in a disposable store. Never attach to a running gateway.
import { strict as assert } from "node:assert";
import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import { randomBytes, randomUUID } from "node:crypto";
import { on, once } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { stripVTControlCharacters } from "node:util";
import {
  command,
  flow,
  initial,
  pressure,
  type State,
} from "../apps/runtime-web/src/pump/model.ts";
import { withChrome } from "./headless_chrome.ts";

const [target, flag, revision, ...extra] = process.argv.slice(2);
assert(
  target && flag === "--revision" && revision && !extra.length,
  "Usage: node scripts/pump_gateway.ts TARGET --revision EXPECTED",
);
const binary = (name: string) => resolve("target/debug", name);
function selection(action: string, ...args: string[]) {
  return JSON.parse(
    execFileSync(binary("owhmi"), ["target", action, target, ...args], {
      encoding: "utf8",
    }),
  );
}
const snapshot = selection("preview");
assert(
  snapshot.ok && snapshot.simulation && snapshot.pump,
  "Expected a pump simulation",
);
assert.equal(snapshot.revision, revision, "Unexpected selected revision");
function verifySelection() {
  const verified = selection("verify", "--revision", revision);
  assert(verified.verified);
  assert.equal(verified.target_id, snapshot.target.target_id);
  assert.equal(verified.generation, snapshot.target.generation);
  return verified;
}
verifySelection();
const project_id = "clearwater";
const paths = [
  "tank/0/level",
  "tank/1/level",
  "header/pressure",
  "header/flow",
  ...[0, 1, 2].flatMap((index) => [
    `pump/${index}/running`,
    `pump/${index}/fault`,
  ]),
];
assert.deepEqual(snapshot.view.root.props.tagPaths, paths);
assert.equal(snapshot.view.root.kind, "IoMonitor");
const tags = paths.map((path) => "transfer/" + path);
const work = mkdtempSync(join(tmpdir(), "pump-gateway-"));
const children: ChildProcess[] = [];
const stop = new AbortController();
const { signal } = stop;
const deadline = AbortSignal.timeout(90_000);
deadline.onabort = () => stop.abort(Error("Pump gateway check timed out"));
signal.addEventListener("abort", () =>
  children.forEach((child) => child.kill()),
);

function readings(state: State) {
  return [
    (1000 - state.service) / 10,
    state.service / 10,
    pressure(state),
    flow(state),
    ...state.faults.flatMap((fault, index) => [state.active === index, fault]),
  ];
}

async function start(
  name: string,
  args: string[],
  marker: string,
  first?: State,
) {
  signal.throwIfAborted();
  const child = spawn(binary(name), ["--bind", "127.0.0.1:0", ...args], {
    cwd: work,
    env: {
      ...process.env,
      NO_COLOR: "1",
      RUST_LOG: "info",
      OPENWEBHMI_JWT_SECRET: randomUUID(),
      OPENWEBHMI_AUDIT_HMAC_KEY: name === "openwebhmi-gateway" ? randomBytes(32).toString("hex") : undefined,
    },
  });
  children.push(child);
  child.stderr.resume();
  child.on("error", (error) => stop.abort(error));
  child.stdin.on("error", (error) => stop.abort(error));
  child.once("exit", () => stop.abort(Error(name + " exited unexpectedly")));
  const send = (state: State) =>
    child.stdin.write(readings(state).join(" ") + "\n");
  if (first) send(first);
  let password = "";
  const lines = createInterface({ input: child.stdout });
  const address = await new Promise<string>((ready, reject) => {
    signal.addEventListener("abort", () => reject(signal.reason), {
      once: true,
    });
    lines.on("line", (raw) => {
      const line = stripVTControlCharacters(raw);
      if (line.includes("generated first-run admin password"))
        password = line.match(/password=(\S+)/)?.[1] ?? "";
      const match = line.match(/127\.0\.0\.1:(\d+)/);
      if (line.includes(marker) && match && Number(match[1]) > 0)
        ready(match[0]);
    });
  });
  return { address, send, password };
}

function configure(address: string) {
  const project = join(work, "projects", project_id);
  mkdirSync(join(project, "views"), { recursive: true });
  mkdirSync(join(project, "alarms"));
  const view = structuredClone(snapshot.view);
  view.root.props.tagPaths = tags;
  writeFileSync(join(project, "views/diagnostics.json"), JSON.stringify(view));
  writeFileSync(
    join(project, "alarms/alarms.json"),
    JSON.stringify([
      {
        id: "pressure-high",
        label: "High pressure",
        priority: 2,
        tag_path: tags[2],
        condition: {
          kind: "high_limit",
          threshold: snapshot.pump.pressure_limit_kpa,
        },
        message: "Header pressure high",
        enabled: true,
        require_ack: false,
      },
    ]),
  );
  const config = join(project, "project.toml");
  writeFileSync(
    config,
    `schema_version = 1
name = "clearwater"
[[drivers]]
id = "transfer"
type = "modbus"
[drivers.config]
transport = "tcp"
monitor_only = true
host = "127.0.0.1"
port = ${address.split(":")[1]}
poll_rate_ms = 100
connection_timeout_ms = 2000
request_timeout_ms = 1000
` +
      tags
        .map(
          (path, index) => `
[[tags]]
path = "${path}"
driver = "transfer"
address = "1/${index < 4 ? "input/" + index * 2 + ":2:f32" : "discrete/" + (index - 4)}"
${index === 2 ? "[tags.history]\nrate_ms = 1\ndeadband = 0.1" : ""}
`,
        )
        .join(""),
  );
  return config;
}

async function request(url: string, message: object) {
  const socket = new WebSocket(url);
  try {
    await once(socket, "open", { signal });
    const reply = once(socket, "message", { signal });
    socket.send(JSON.stringify(message));
    const result = JSON.parse((await reply)[0].data);
    if (result.kind === "error")
      throw Error("Gateway rejected request " + result.code);
    return result;
  } finally {
    socket.close();
  }
}

async function login(url: string, username: string, password: string) {
  const result = await request(url, { kind: "auth.login", username, password });
  assert(result.session_token, "Login failed");
  return url + "/?token=" + encodeURIComponent(result.session_token);
}

async function exercise(
  viewer: string,
  send: (state: State) => void,
  show: (state: State) => Promise<void>,
) {
  const socket = new WebSocket(viewer);
  try {
    await once(socket, "open", { signal });
    const messages = on(socket, "message", { signal, close: ["close"] });
    socket.send(JSON.stringify({ kind: "alarm.subscribe", project_id }));
    socket.send(JSON.stringify({ kind: "tag.subscribe", paths: tags }));
    const latest = new Map<string, number | boolean>();
    const alarms: string[] = [];
    let state = initial(snapshot.pump);
    for (const transition of ["normal", "fault", "active", "cleared"]) {
      if (transition === "fault")
        state = command(state, { type: "fault", index: 0 });
      if (transition === "active" || transition === "cleared")
        state = command(state, { type: "pressure" });
      assert.equal(state.active, transition === "normal" ? 0 : 1);
      const expected = readings(state);
      send(state);
      while (
        !tags.every((tag, index) => latest.get(tag) === expected[index]) ||
        (["active", "cleared"].includes(transition) &&
          alarms.at(-1) !== transition)
      ) {
        const event = await messages.next();
        assert(!event.done, "Viewer disconnected");
        const message = JSON.parse(event.value[0].data);
        if (message.kind === "error") throw Error(message.code);
        if (message.kind === "alarm.event") {
          assert.equal(message.alarm_id, "pressure-high");
          assert.equal(message.tag_path, tags[2]);
          assert.equal(message.quality, "good");
          assert.equal(message.value.value, expected[2]);
          alarms.push(message.state);
        }
        if (message.kind === "tag.update") {
          assert.equal(message.quality, "good");
          const index = tags.indexOf(message.path);
          assert(index >= 0);
          assert.equal(message.value.type, index < 4 ? "real" : "bool");
          latest.set(message.path, message.value.value);
        }
      }
      await show(state);
    }
    assert.deepEqual(alarms, ["active", "cleared"]);
    return alarms;
  } finally {
    socket.close();
  }
}

type Counters = { version: number; generation: number };
async function screens(
  admin: string,
  viewer: string,
  show: (title: string) => Promise<void>,
) {
  const load = async () => {
    const result = await request(admin, { kind: "project.load", project_id });
    assert.equal(result.kind, "project.snapshot");
    return result.project.views;
  };
  async function revise(
    url: string,
    action: string,
    { version, generation }: Counters,
    views: unknown = null,
    rejection?: RegExp,
  ) {
    const request_id = randomUUID();
    const reply = await request(url, {
      kind: "project.revision",
      project_id,
      request_id,
      action,
      version,
      generation,
      views,
    });
    assert.equal(reply.kind, "project.revision_result");
    assert.equal(reply.request_id, request_id);
    assert.equal(reply.project_id, project_id);
    if (rejection) {
      assert.match(reply.error, rejection);
      assert.equal(reply.state, null);
    } else assert(reply.state, reply.error);
    return reply.state;
  }
  const original = await load();
  assert.equal(original.length, 1);
  const reviewed = await revise(admin, "review", { version: 0, generation: 0 });
  assert.equal(reviewed.draft, null);
  const title = "Transfer station diagnostics";
  const proposed = [{ ...original[0], title }];
  const staged = await revise(admin, "stage", reviewed, proposed);
  assert.deepEqual(staged.draft, proposed);
  assert.deepEqual(await load(), original);
  await revise(viewer, "publish", staged, null, /permission denied/);
  await revise(admin, "publish", reviewed, null, /Revision conflict/);
  await show(original[0].title);
  const confirmed = await revise(admin, "review", staged);
  assert.deepEqual(confirmed, staged);
  const published = await revise(admin, "publish", confirmed);
  assert.deepEqual(published.previous, original);
  assert.deepEqual(await load(), proposed);
  await show(title);
  const restored = await revise(admin, "rollback", published);
  assert.deepEqual(await load(), original);
  await show(original[0].title);
  assert.equal(published.version, reviewed.version + 1);
  assert.equal(restored.version, reviewed.version + 2);
  assert.equal(restored.generation, reviewed.generation + 3);
  return {
    published: published.version,
    restored: restored.version,
    viewerDenied: true,
    staleDenied: true,
  };
}

// Only the fresh, disposable gateway created by this test receives automatic approval.
async function applicationCheck(
  url: string,
  password: string,
  viewer: string,
  send: (state: State) => void,
  show: (title: string, levels: number[]) => Promise<void>,
) {
  function cli(...args: string[]) {
    return JSON.parse(
      execFileSync(
        process.execPath,
        ["scripts/deploy.ts", project_id, ...args],
        {
          env: {
            ...process.env,
            OWHMI_GATEWAY: url,
            OWHMI_USER: "admin",
            OWHMI_PASSWORD: password,
            NODE_NO_WARNINGS: "1",
          },
          encoding: "utf8",
          stdio: ["ignore", "pipe", "pipe"],
        },
      ),
    );
  }
  const original = cli("review");
  const file = join(work, "application.json");
  const candidate = structuredClone(original.active);
  assert.equal(candidate.modbus_poll_ms, 100);
  candidate.modbus_poll_ms = 200;
  [candidate.tags[0].address, candidate.tags[1].address] = [
    candidate.tags[1].address,
    candidate.tags[0].address,
  ];
  candidate.views[0].title = "Pressure inspection";
  candidate.tags[3].history = { rate_ms: 1, deadband: 0.1 };
  candidate.alarms[0].condition.threshold = 310;
  const invalid = structuredClone(candidate);
  invalid.tags[3].address = "1/holding/6:2:f32";
  writeFileSync(file, JSON.stringify(invalid));
  assert.throws(() => cli("stage", file), /Modbus input/);
  writeFileSync(file, JSON.stringify(candidate));
  const plan = cli("stage", file);
  assert.deepEqual(plan.active, original.active);
  assert.deepEqual(plan.candidate, candidate);
  assert.throws(
    () => cli("stage", file, "--reviewed", "wrong"),
    /Plan changed/,
  );
  cli("stage", file, "--reviewed", plan.review_id);
  assert.throws(
    () => cli("stage", file, "--reviewed", plan.review_id),
    /Plan changed/,
  );
  const staged = cli("publish");
  assert.deepEqual(staged.active, original.active);
  assert.deepEqual(staged.state.draft, candidate);
  await show(original.active.views[0].title, [70, 30]);
  const denied = await request(viewer, {
    kind: "project.deploy",
    action: "publish",
    request_id: randomUUID(),
    project_id,
    version: staged.state.version,
    generation: staged.state.generation,
    application: null,
  });
  assert.match(denied.error, /permission denied/);
  const published = cli("publish", "--reviewed", staged.review_id);
  await show(candidate.views[0].title, [30, 70]);
  const rollback = cli("rollback");
  assert.deepEqual(rollback.active, candidate);
  assert.deepEqual(rollback.state.previous, original.active);
  const socket = new WebSocket(viewer);
  const normal = initial(snapshot.pump);
  try {
    await once(socket, "open", { signal });
    const events = on(socket, "message", { signal, close: ["close"] });
    socket.send(JSON.stringify({ kind: "alarm.subscribe", project_id }));
    socket.send(JSON.stringify({ kind: "tag.subscribe", paths: [tags[2]] }));
    let step = 0;
    for await (const [event] of events) {
      const message = JSON.parse(event.data);
      if (message.kind === "error") throw Error(message.code);
      if (step === 0 && message.kind === "tag.update") {
        // 340 kPa crosses only the deployed limit, never the original 350–500 kPa limit.
        send({
          ...normal,
          surge: true,
          spec: { ...normal.spec, pressure_limit_kpa: 300 },
        });
        step = 1;
      }
      if (message.kind !== "alarm.event") continue;
      assert.equal(message.alarm_id, "pressure-high");
      assert.equal(message.quality, "good");
      if (step === 1) {
        assert.equal(message.state, "active");
        assert.equal(message.value.value, 340);
        send(normal);
        step = 2;
      } else {
        assert.equal(step, 2);
        assert.equal(message.state, "cleared");
        step = 3;
        break;
      }
    }
    assert.equal(step, 3);
  } finally {
    socket.close();
  }
  const history = await request(viewer, {
    kind: "history.read",
    request_id: randomUUID(),
    tag_path: tags[3],
    t_start_ms: 0,
    t_end_ms: Date.now(),
    aggregation: "raw",
    max_points: 100,
  });
  assert.equal(history.points.at(-1)?.value.value, flow(normal));
  assert.equal(history.points.at(-1)?.quality, "good");
  const restored = cli("rollback", "--reviewed", rollback.review_id);
  await show(original.active.views[0].title, [70, 30]);
  const recovered = cli("review").active;
  assert.deepEqual(recovered, original.active);
  return {
    published: published.version,
    restored: restored.version,
    pollMs: [
      original.active.modbus_poll_ms,
      rollback.active.modbus_poll_ms,
      recovered.modbus_poll_ms,
    ],
    alarmKpa: 340,
    flowHistory: true,
  };
}

async function run() {
  const state = initial(snapshot.pump);
  const simulator = await start(
    "sim-modbus",
    ["--pump"],
    "sim-modbus listening",
    state,
  );
  const gateway = await start(
    "openwebhmi-gateway",
    ["--data-dir", ".", "--project", configure(simulator.address)],
    "gateway listening",
  );
  assert(gateway.password, "Missing first-run login");
  const url = "ws://" + gateway.address;
  const admin = await login(url, "admin", gateway.password);
  const password = randomUUID();
  const created = await request(admin, {
    kind: "user.upsert",
    username: "viewer",
    password,
    roles: ["Viewer"],
  });
  assert.equal(created.kind, "user.list");
  const viewer = await login(url, "viewer", password);
  const root = resolve("apps/runtime-web");
  const vite = createRequire(join(root, "package.json"))("vite");
  const config = {
    root,
    logLevel: "error",
    build: { outDir: join(work, "web") },
    define: { "import.meta.env.VITE_GATEWAY_URL": JSON.stringify(url) },
  };
  await vite.build(config);
  const server = await vite.preview({
    ...config,
    preview: { host: "127.0.0.1", port: 0, strictPort: true, open: false },
  });
  try {
    const page =
      "http://127.0.0.1:" +
      server.httpServer.address().port +
      "/?project=clearwater&view=diagnostics";
    await withChrome(async ({ call, receive, evaluate, version }) => {
      const loaded = receive(
        (message) => message.method === "Page.loadEventFired",
      );
      await call("Page.navigate", { url: page });
      await loaded;
      const until = (condition: string) =>
        evaluate(`new Promise(resolve=>{
        const check=()=>{if(${condition}){observer.disconnect(); resolve(true)}};
        const observer=new MutationObserver(check);
        observer.observe(document.body,{subtree:true,childList:true,characterData:true,attributes:true});
        check();
      })`);
      await until("document.querySelector('form button:not(:disabled)')");
      await evaluate(`(()=>{
        const inputs=document.querySelectorAll("form input");
        ["viewer",${JSON.stringify(password)}].forEach((value,index)=>{
          Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(inputs[index],value);
          inputs[index].dispatchEvent(new Event("input",{bubbles:true}));
        });
        document.querySelector("form button").click();
      })()`);
      const alarms = await exercise(viewer, simulator.send, async (current) => {
        const rows = readings(current).map((value, index) => [
          tags[index],
          snapshot.view.root.props.labels[index],
          String(value),
          "good",
        ]);
        await until(
          `JSON.stringify([...document.querySelectorAll(".ow-monitor tbody tr")].map(row=>[row.cells[0].title,row.cells[0].textContent,row.cells[1].textContent,row.cells[2].textContent]))===${JSON.stringify(JSON.stringify(rows))}`,
        );
      });
      const revisions = await screens(admin, viewer, async (title) => {
        await until(
          `document.querySelector("h1")?.textContent===${JSON.stringify(title)}`,
        );
      });
      const request_id = randomUUID();
      const history = await request(viewer, {
        kind: "history.read",
        request_id,
        tag_path: tags[2],
        t_start_ms: 0,
        t_end_ms: Date.now(),
        aggregation: "raw",
        max_points: 100,
      });
      assert.equal(history.kind, "history.result");
      assert.equal(history.request_id, request_id);
      assert.equal(history.tag_path, tags[2]);
      const pressureKpa = history.points.map(
        (point: { quality: string; value: { value: number } }) => {
          assert.equal(point.quality, "good");
          return point.value.value;
        },
      );
      assert.deepEqual(pressureKpa, [
        pressure(state),
        snapshot.pump.pressure_limit_kpa + 40,
        pressure(state),
      ]);
      const deployment = await applicationCheck(
        url,
        gateway.password,
        viewer,
        simulator.send,
        async (title, levels) => {
          await until(
            `document.querySelectorAll('.ow-monitor td[data-quality="good"]').length === 10 && [...document.querySelectorAll(".ow-monitor tbody tr")].slice(0,2).map(row=>row.cells[1].textContent).join(",")==="${levels.join(",")}"`,
          );
          await until(
            `document.querySelector("h1")?.textContent===${JSON.stringify(title)}`,
          );
        },
      );
      signal.throwIfAborted();
      console.log(
        JSON.stringify({
          ok: true,
          simulation: true,
          target: verifySelection(),
          browser: version,
          goodTags: tags.length,
          dutyAfterFault: snapshot.pump.pumps[1],
          speedPercent: state.speed,
          flowLitresPerMinute: flow(state),
          alarms,
          pressureKpa,
          revisions,
          deployment,
        }),
      );
    });
  } finally {
    await server.close();
  }
}

try {
  await run();
} finally {
  stop.abort();
  await Promise.all(
    children
      .filter(
        (child) =>
          child.exitCode === null && child.signalCode === null && child.pid,
      )
      .map((child) => once(child, "exit")),
  );
  rmSync(work, { recursive: true, force: true });
}
