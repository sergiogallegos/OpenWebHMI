/** Temporary North Loop OPC UA simulation and Viewer session. Run from the checkout root. */
import assert from "node:assert/strict";
import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import { randomBytes, randomUUID } from "node:crypto";
import { once } from "node:events";
import {
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  writeFileSync,
  rmSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { parseArgs, stripVTControlCharacters } from "node:util";

const { values } = parseArgs({
  options: {
    check: { type: "boolean" },
    quality: { type: "boolean" },
    hardware: { type: "string" },
    isolated: { type: "boolean" },
    standalone: { type: "boolean" },
    "bin-dir": { type: "string" },
  },
});
if (
  (values.hardware !== undefined || values.isolated) &&
  (!values.hardware || !values.isolated || values.check || values.quality)
)
  throw Error(
    "Monitoring requires --hardware WORKSPACE and --isolated. --check and --quality are simulation only.",
  );
const projectId = "cooling-plant";
const binaries = values["bin-dir"]
  ? resolve(values["bin-dir"])
  : resolve(process.env.CARGO_TARGET_DIR ?? "target", "debug");
const runtime = resolve("apps/runtime-web");
const packaged = existsSync(join(import.meta.dirname, "project.toml"));
if (values.quality && (values.check || values.standalone || packaged))
  throw Error("--quality requires the source checkout and local simulator only.");
const source = packaged
  ? import.meta.dirname
  : resolve("examples/projects", projectId);
const work = mkdtempSync(join(tmpdir(), "openwebhmi-cooling-"));
const children: ChildProcess[] = [];
const sockets = new Set<WebSocket>();
const project = join(work, "projects", projectId);
const executable = (name: string) =>
  join(binaries, name + (process.platform === "win32" ? ".exe" : ""));
const input = (name: string) => readFileSync(join(source, name), "utf8");
const paths = [
  "supply",
  "returnTemp",
  "primaryIn",
  "primaryOut",
  "flow",
  "pressure",
  "level",
  "valve",
  "pumpA",
  "pumpB",
  "load",
  "power",
  "ambient",
].map((key) => "plant/" + key);

const stop = new AbortController();
let simulator: Awaited<ReturnType<typeof start>> | undefined;
for (const signal of ["SIGINT", "SIGTERM"])
  process.once(signal, () => stop.abort());

function start(
  file: string,
  args: string[],
  marker: string,
  cwd = work,
  env = {},
) {
  const child = spawn(file, args, {
    cwd,
    env: { ...process.env, RUST_LOG: "info", NO_COLOR: "1", ...env },
    stdio: ["ignore", "pipe", "inherit"],
    windowsHide: true,
  });
  children.push(child);
  let expectedExit = false;
  async function interrupt() {
    const exited = once(child, "exit");
    expectedExit = true;
    assert(child.kill());
    await exited;
  }
  return new Promise<{ address: string; line: string; interrupt(): Promise<void> }>((ready, reject) => {
    child.once("error", reject);
    child.once("exit", () => {
      reject(Error(file + " exited before readiness"));
      if (!expectedExit && !stop.signal.aborted)
        stop.abort(Error(file + " exited unexpectedly"));
    });
    createInterface({ input: child.stdout }).on("line", (raw) => {
      const line = stripVTControlCharacters(raw);
      const address = line.match(/127\.0\.0\.1:\d+/);
      if (line.includes(marker) && address)
        ready({ address: address[0], line, interrupt });
    });
  });
}

async function request(url: string, message: object) {
  const socket = new WebSocket(url);
  sockets.add(socket);
  await once(socket, "open");
  const reply = once(socket, "message");
  socket.send(JSON.stringify(message));
  const result = JSON.parse((await reply)[0].data);
  socket.close();
  if (result.kind === "error")
    throw Error("Gateway rejected request " + result.code);
  return result;
}

async function verifyStream(url: string) {
  const socket = new WebSocket(url);
  sockets.add(socket);
  await once(socket, "open");
  const latest = new Map<string, number>();
  let normal = false;
  let high = false;
  let activated = false;
  let cleared = false;
  await new Promise<void>((ready, reject) => {
    socket.onclose = () =>
      reject(Error("Gateway disconnected during verification"));
    socket.onmessage = ({ data }) => {
      try {
        const message = JSON.parse(data);
        if (message.kind === "error") throw Error(message.code);
        if (message.kind === "view.definition") {
          socket.send(
            JSON.stringify({ kind: "alarm.subscribe", project_id: projectId }),
          );
          socket.send(JSON.stringify({ kind: "tag.subscribe", paths }));
        }
        if (message.kind === "alarm.event") {
          assert.equal(message.alarm_id, "plant-supply-high");
          assert.equal(message.quality, "good");
          if (message.state === "active" && message.value.value > 22)
            activated = true;
          if (
            activated &&
            message.state === "cleared" &&
            message.value.value <= 22
          )
            cleared = true;
        }
        if (message.kind === "tag.update" && paths.includes(message.path)) {
          if (message.quality !== "good") latest.delete(message.path);
          else {
            assert.equal(message.value.type, "real");
            assert.ok(Number.isFinite(message.value.value));
            latest.set(message.path, message.value.value);
          }
        }
        if (latest.size !== paths.length) return;
        const supply = latest.get("plant/supply");
        if (values.check && !normal && supply === 18) {
          assert.ok((latest.get("plant/flow") ?? 0) > 0);
          assert.equal(latest.get("plant/pumpB"), 0);
          normal = true;
        }
        if (normal && supply === 24) high = true;
        if (
          !values.check ||
          (normal && high && activated && cleared && supply === 18)
        )
          ready();
      } catch (error) {
        reject(error);
      }
    };
    socket.send(
      JSON.stringify({
        kind: "view.open",
        project_id: projectId,
        view_id: "overview",
      }),
    );
  });
  socket.close();
  console.log("Viewer received 13 good OPC UA signals via the gateway.");
}

async function configuration() {
  if (values.hardware) {
    const text = execFileSync(
      process.platform === "win32" ? "python" : "python3",
      [
        "-X",
        "utf8",
        join(source, "prepare.py"),
        resolve(values.hardware),
        "--verify",
      ],
      { encoding: "utf8", windowsHide: true },
    );
    console.log(
      "Monitoring approved OPC UA endpoint from",
      resolve(values.hardware),
    );
    return text;
  }
  const template = input("project.toml");
  assert.deepEqual(template.match(/^endpoint = .*$/gm), [
    'endpoint = "opc.tcp://127.0.0.1:0/"',
  ]);
  assert.equal(template.match(/^\[\[drivers\]\]$/gm)?.length, 1);
  assert.deepEqual(
    Array.from(template.matchAll(/^path = "([^"]+)"$/gm), (match) => match[1]),
    paths,
  );
  const sim = await start(
    executable("sim-opcua"),
    ["--bind", "127.0.0.1:0", "--cooling"],
    "sim-opcua listening",
  );
  const namespace = sim.line.match(/namespace_index=(\d+)/)?.[1];
  simulator = sim;
  if (!namespace) throw Error("Missing OPC UA namespace");
  return template
    .replace("127.0.0.1:0", sim.address)
    .replaceAll("ns=2;", "ns=" + namespace + ";");
}

async function launch() {
  const overview = input("views/overview.json");
  assert.deepEqual(
    JSON.parse(overview).root.children.map(
      (child: { bindings: { source: { path: string } }[] }) =>
        child.bindings[0].source.path,
    ),
    paths,
  );
  mkdirSync(join(project, "views"), { recursive: true });
  mkdirSync(join(project, "alarms"));
  writeFileSync(join(project, "project.toml"), await configuration());
  writeFileSync(join(project, "views/overview.json"), overview);
  writeFileSync(
    join(project, "alarms/alarms.json"),
    input("alarms/alarms.json"),
  );
  const admin = randomUUID();
  const password = randomUUID();
  const gateway = await start(
    executable("openwebhmi-gateway"),
    [
      "--bind",
      "127.0.0.1:0",
      "--data-dir",
      ".",
      "--project",
      join(project, "project.toml"),
      "--admin-password",
      admin,
    ],
    "gateway listening",
    work,
    { OPENWEBHMI_JWT_SECRET: randomUUID(), OPENWEBHMI_AUDIT_HMAC_KEY: randomBytes(32).toString("hex") },
  );
  const url = "ws://" + gateway.address;
  async function login(username: string, password: string) {
    const reply = await request(url, {
      kind: "auth.login",
      username,
      password,
    });
    if (!reply.session_token) throw Error("Login failed");
    return url + "/?token=" + encodeURIComponent(reply.session_token);
  }
  const created = await request(await login("admin", admin), {
    kind: "user.upsert",
    username: "viewer",
    password,
    roles: ["Viewer"],
  });
  assert.equal(created.kind, "user.list");
  const viewer = await login("viewer", password);
  if (!values.quality) await verifyStream(viewer);
  if (values.check) {
    console.log(
      "PASS · North Loop supply 18 → 24 → 18 °C · gateway alarm activated and cleared",
    );
    return;
  }
  let page: string;
  if (values.standalone || packaged || values.quality) {
    const host = values.quality ? work : source;
    if (values.quality) {
      const build = join(runtime, "build", "cooling-connected");
      const assets = join(work, "runtime");
      mkdirSync(assets);
      copyFileSync(join(source, "serve.ts"), join(host, "serve.ts"));
      copyFileSync(join(build, "cooling.html"), join(assets, "index.html"));
      for (const folder of ["assets", "legal"])
        cpSync(join(build, folder), join(assets, folder), { recursive: true });
    }
    const web = await start(
      process.execPath,
      [
        join(host, "serve.ts"),
        "--port",
        new URL(url).port,
        ...(values.hardware ? [] : ["--simulation"]),
      ],
      "Cooling listening",
      host,
    );
    page = "http://" + web.address + "/";
  } else {
    const vite = await start(
      process.execPath,
      ["node_modules/vite/bin/vite.js", "--host", "127.0.0.1", "--port", "0"],
      "Local:",
      runtime,
      { VITE_GATEWAY_URL: url },
    );
    page =
      "http://" +
      vite.address +
      "/cooling.html?source=gateway" +
      (values.hardware ? "" : "&simulation=true");
  }
  if (!(await fetch(page)).ok) throw Error("Cooling dashboard unavailable");
  if (values.quality) {
    const sim = simulator;
    assert(sim);
    const { checkCoolingBrowser } = await import("./check_cooling_browser.ts");
    await checkCoolingBrowser({
      page, password, url: viewer, paths, historyPaths: ["plant/supply", "plant/pumpB"],
      signal: stop.signal,
      interrupt: sim.interrupt,
      async resume() {
        const restarted = await start(executable("sim-opcua"), ["--bind", sim.address, "--cooling"], "sim-opcua listening");
        assert.equal(restarted.address, sim.address);
        assert.equal(restarted.line.match(/namespace_index=(\d+)/)?.[1], sim.line.match(/namespace_index=(\d+)/)?.[1]);
      },
    });
    return;
  }
  const loginFile = join(work, "sign-in.txt");
  writeFileSync(loginFile, "viewer " + password, { mode: 0o600 });
  console.log(
    page +
      "\nOpen the private Viewer sign-in file: " +
      loginFile +
      "\nCtrl+C ends this session.",
  );
}

try {
  const stopped = once(stop.signal, "abort");
  const deadline = once(AbortSignal.timeout(120000), "abort").then(() => {
    throw Error(
      "Startup timed out. Check the local build, tag quality and alarm transitions.",
    );
  });
  await Promise.race([launch(), deadline, stopped]);
  if (!values.check && !values.quality && !stop.signal.aborted) await stopped;
  if (
    stop.signal.reason instanceof Error &&
    stop.signal.reason.name !== "AbortError"
  )
    throw stop.signal.reason;
} finally {
  stop.abort();
  for (const socket of sockets) socket.close();
  for (const child of children.reverse()) {
    if (!child.pid || child.exitCode !== null || child.signalCode !== null)
      continue;
    const exited = once(child, "exit");
    child.kill();
    await exited;
  }
  rmSync(work, { recursive: true, force: true });
}
