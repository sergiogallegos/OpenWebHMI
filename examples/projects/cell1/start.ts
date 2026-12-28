/** Run from the matching checkout or extracted kit root with Node 24. */
import { spawn, type ChildProcess } from "node:child_process";
import { randomBytes, randomUUID } from "node:crypto";
import { once } from "node:events";
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  writeFileSync,
  rmSync,
} from "node:fs";
import { isIPv4 } from "node:net";
import { homedir, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { parseArgs, stripVTControlCharacters } from "node:util";

const { values } = parseArgs({
  options: {
    station: { type: "boolean" },
    standalone: { type: "boolean" },
    "bin-dir": { type: "string" },
    controller: { type: "string" },
    isolated: { type: "boolean" },
    operator: { type: "boolean" },
    check: { type: "boolean" },
  },
});
const target = values.controller;
if (values.standalone && (!values.station || !values["bin-dir"]?.trim()))
  throw Error("Standalone mode requires --station --standalone --bin-dir <folder>");
const projectId = values.station ? "cell1-station" : "cell1";
const signalCount = values.station ? 67 : 59;
const source = values.station
  ? join(import.meta.dirname, "..", projectId)
  : import.meta.dirname;
if (target !== undefined) {
  if (
    !values.isolated ||
    !isIPv4(target) ||
    !/^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)/.test(target) ||
    values.check
  )
    throw Error(
      "Use --controller with a private IPv4 address and --isolated only for an approved bench. --check is loopback only.",
    );
} else if (values.isolated || values.operator) {
  throw Error("Bench options require an explicit --controller address");
}

const binaries = values["bin-dir"]
  ? resolve(values["bin-dir"])
  : resolve(process.env.CARGO_TARGET_DIR ?? "target", "debug");
const runtime = resolve("apps/runtime-web");
const work = mkdtempSync(join(tmpdir(), "openwebhmi-bench-"));
const children: ChildProcess[] = [];
const sockets = new Set<WebSocket>();
const users: Record<string, string> = { viewer: randomUUID() };
if (values.operator) users.operator = randomUUID();
const project = join(work, "projects", projectId);
const executable = (name: string) =>
  join(binaries, name + (process.platform === "win32" ? ".exe" : ""));
const input = (name: string) =>
  readFileSync(join(source, name), "utf8");

const stop = new AbortController();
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
  return new Promise<string>((ready, reject) => {
    child.once("error", reject);
    child.once("exit", () => {
      reject(Error(file + " exited before readiness"));
      if (!stop.signal.aborted)
        stop.abort(Error(file + " exited unexpectedly"));
    });
    createInterface({ input: child.stdout }).on("line", (raw) => {
      const line = stripVTControlCharacters(raw);
      const address = line.match(/127\.0\.0\.1:\d+/);
      if (line.includes(marker) && address) ready(address[0]);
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

async function launch() {
  mkdirSync(join(project, "views"), { recursive: true });
  if (values.station) {
    mkdirSync(join(project, "alarms"), { recursive: true });
    writeFileSync(join(project, "alarms/alarms.json"), input("alarms/alarms.json"));
  }
  const template = input("project.toml");
  if (template.match(/^host\s*=.*$/gm)?.join() !== 'host = "127.0.0.1"')
    throw Error("Expected the unmodified loopback project");
  const host =
    target ??
    (await start(
      executable("sim-rockwell"),
      [
        "--bind",
        "127.0.0.1",
        "--port",
        "0",
        "--config",
        join(source, "Sim.toml"),
      ],
      "sim-rockwell listening",
    ));
  writeFileSync(
    join(project, "project.toml"),
    template.replace('host = "127.0.0.1"', 'host = "' + host + '"'),
  );
  writeFileSync(
    join(project, "views/machine.json"),
    input("views/machine.json"),
  );
  writeFileSync(join(work, "commands.json"), input("commands.json"));
  const password = randomUUID();
  const url =
    "ws://" +
    (await start(
      executable("openwebhmi-gateway"),
      [
        "--bind",
        "127.0.0.1:0",
        "--data-dir",
        ".",
        "--project",
        join(project, "project.toml"),
        "--machine-commands",
        "commands.json",
        "--admin-password",
        password,
      ],
      "gateway listening",
      work,
      { OPENWEBHMI_JWT_SECRET: randomUUID(), OPENWEBHMI_AUDIT_HMAC_KEY: randomBytes(32).toString("hex") },
    ));
  async function login(username: string, password: string) {
    const auth = await request(url, { kind: "auth.login", username, password });
    if (!auth.session_token) throw Error("Login failed");
    return url + "/?token=" + encodeURIComponent(auth.session_token);
  }
  const admin = await login("admin", password);
  for (const [username, secret] of Object.entries(users)) {
    const reply = await request(admin, {
      kind: "user.upsert",
      username,
      password: secret,
      roles: [username === "viewer" ? "Viewer" : "Operator"],
    });
    if (reply.kind !== "user.list")
      throw Error("Could not create demo account");
  }
  const socket = new WebSocket(await login("viewer", users.viewer));
  sockets.add(socket);
  await once(socket, "open");
  const paths = Array.from(
    template.matchAll(/^path = "(cell\/\w+)"$/gm),
    (match) => match[1],
  );
  const pending = new Set(paths);
  if (pending.size !== signalCount) throw Error("Unexpected station tag count");
  await new Promise<void>((ready, reject) => {
    socket.onmessage = ({ data }) => {
      const message = JSON.parse(data);
      if (message.kind === "error") reject(Error(message.code));
      if (message.kind === "view.definition")
        socket.send(JSON.stringify({ kind: "tag.subscribe", paths }));
      if (message.kind === "tag.update") {
        if (message.quality === "good") pending.delete(message.path);
        else if (paths.includes(message.path)) pending.add(message.path);
        if (!pending.size) ready();
      }
    };
    socket.send(
      JSON.stringify({
        kind: "view.open",
        project_id: projectId,
        view_id: "machine",
      }),
    );
  });
  socket.close();
  console.log(
    `Viewer verified ${signalCount} good signals from ` +
      (target ?? "static loopback") +
      ". No commands sent.",
  );
  const port = new URL(url).port;
  const directory = values.check ? work : join(homedir(), ".openwebhmi", "production");
  const journal = join(work, "openwebhmi-alarms.sqlite");
  const database = (pid: number) => join(directory, pid + "-" + port + ".sqlite");
  const address = await start(
    process.execPath,
    values.standalone
      ? ["serveStation.ts", "--gateway", url, "--db", database(process.pid), "--journal", journal]
      : ["node_modules/vite/bin/vite.js", "--host", "127.0.0.1", "--port", "0"],
    values.standalone ? "Station listening" : "Local:",
    runtime,
    { VITE_GATEWAY_URL: url,
      ...(values.station ? { OPENWEBHMI_STATION_JOURNAL: journal } : {}),
      ...(values.station && values.check ? { OPENWEBHMI_STATION_TEST_DIR: work } : {}) },
  );
  if (values.station) {
    const runtimePid = values.standalone ? process.pid : children.at(-1)?.pid;
    if (!runtimePid) throw Error("Runtime process unavailable");
    mkdirSync(directory, { recursive: true, mode: 0o700 });
    const db = database(runtimePid);
    writeFileSync(db, "", { flag: "wx", mode: 0o600 });
    const recorder = spawn(process.platform === "win32" ? "python" : "python3",
      ["-u", resolve("scripts/station_production.py"), "collect", "--port", port,
       "--user", "viewer", "--db", db, "--run", "station-01"],
      { windowsHide: true, stdio: ["ignore", "pipe", "inherit"],
        env: { ...process.env, OPENWEBHMI_STATION_PASSWORD: users.viewer } });
    children.push(recorder);
    recorder.on("error", () => console.error("Recorder unavailable. Check Python and websocket-client."));
    recorder.on("exit", () => { if (!stop.signal.aborted) console.error("Production recorder stopped."); });
    if (values.check) {
      await Promise.race([
        once(recorder.stdout, "data"),
        once(recorder, "exit").then(() => { throw Error("Recorder exited before saving"); }),
      ]);
      const session = new URL(await login("viewer", users.viewer)).searchParams.get("token");
      for (const format of ["json", "csv", "pdf", "alarms"]) {
        const result = await fetch("http://" + address + "/station-production/" + format, {
          headers: { Authorization: "Bearer " + session, "Sec-Fetch-Site": "same-origin" },
        });
        if (!result.ok) throw Error("Report request failed: " + result.status);
        const body = await result.text();
        if (format === "alarms") {
          if (!Array.isArray(JSON.parse(body).rows)) throw Error("Invalid alarm history");
          continue;
        }
        if (format === "json" ? JSON.parse(body).rows[0]?.part !== "AC-000010"
            : !body.includes("AC-000010") || (format === "pdf" && !body.startsWith("%PDF")))
          throw Error("Invalid " + format + " report");
      }
      console.log("Verified saved part AC-000010 and both exports");
    } else {
      recorder.stdout.resume();
      console.log("Production SQLite:", db);
    }
  }
  const page = "http://" + address + `/?project=${projectId}&view=machine`;
  const response = await fetch(page);
  if (!response.ok) throw Error("Runtime failed to load");
  if (values.standalone && values.check) {
    const html = await response.text();
    if (!html.includes('<meta name="gateway" content="' + url + '">'))
      throw Error("Runtime missing the session gateway");
    const assets = Array.from(html.matchAll(/(?:src|href)="(\/assets\/[\w.-]+\.(?:js|css))"/g), match => match[1]);
    if (!assets.some(path => path.endsWith(".js")) || !assets.some(path => path.endsWith(".css")))
      throw Error("Expected built runtime scripts and styles");
    for (const asset of assets) {
      const result = await fetch(new URL(asset, page));
      if (!result.ok) throw Error("Missing runtime asset " + asset);
      await result.body?.cancel();
    }
    console.log("Verified standalone runtime, session gateway and assets");
  }
  if (values.check) return;
  const loginFile = join(work, "sign-in.txt");
  writeFileSync(
    loginFile,
    Object.entries(users)
      .map(([name, key]) => name + " " + key)
      .join("\n"),
    { mode: 0o600 },
  );
  console.log(
    page +
      "\nOpen this private file locally for sign-in: " +
      loginFile +
      "\nCtrl+C ends this temporary session.",
  );
}

try {
  const stopped = once(stop.signal, "abort");
  const deadline = once(AbortSignal.timeout(60000), "abort").then(() => {
    throw Error("Startup timed out. Check the build, target and tag quality.");
  });
  await Promise.race([launch(), deadline, stopped]);
  if (!values.check && !stop.signal.aborted) await stopped;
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
