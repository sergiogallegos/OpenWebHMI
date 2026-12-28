/** Read-only PackML carton cell Viewer. Activating a TwinCAT project is a separate engineering step. */
import assert from "node:assert/strict";
import { spawn, type ChildProcess } from "node:child_process";
import { randomBytes, randomUUID } from "node:crypto";
import { once } from "node:events";
import {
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
    isolated: { type: "boolean" },
    verify: { type: "boolean" },
    "ams-net-id": { type: "string" },
    "bin-dir": { type: "string" },
  },
});
const source = import.meta.dirname;
const projectId = "packml-ads";
const netId = values["ams-net-id"];
const keys = [
  "signature",
  "state",
  "mode",
  "station",
  "phase",
  "accepted",
  "airFault",
  "lowStock",
  "lastRequest",
  "heartbeat",
  "requestAccepted",
  "feed",
  "track",
  "sortX",
  "sortY",
  "inspection",
  "rejected",
  "missingSeal",
  "indexing",
  "bright",
  "continuous",
];
const paths = keys.map((key) => "cell/" + key);
const input = (file: string) => readFileSync(join(source, file), "utf8");
const template = input("project.toml").replaceAll("\r\n", "\n");
const overview = input("views/overview.json");
const alarms = input("alarms/alarms.json");
assert.deepEqual(
  Array.from(template.matchAll(/^path = "([^"]+)"$/gm), (match) => match[1]),
  paths,
);
assert.deepEqual(
  Array.from(template.matchAll(/^address = "([^"]+)"$/gm), (match) => match[1]),
  keys.map((_, index) => "851:GVL_HMI.Status[" + index + "]"),
);
assert.equal(template.match(/^\[\[drivers\]\]$/gm)?.length, 1);
assert.ok(template.includes('backend = "twincat_router"'));
assert.deepEqual(
  JSON.parse(overview).root.children.map(
    (child: { bindings: { source: { path: string } }[] }) =>
      child.bindings[0].source.path,
  ),
  paths,
);
assert.deepEqual(
  JSON.parse(alarms).map((alarm: { tag_path: string }) => alarm.tag_path),
  ["cell/airFault", "cell/lowStock"],
);
if (values.check) {
  if (values.isolated || netId !== undefined || values.verify)
    throw Error("--check is offline only");
  const plc = "TwinCAT/CartonPLC/";
  const listing = input(plc + "CartonPLC.plcproj");
  for (const match of listing.matchAll(/<Compile Include="([\w.]+)"/g))
    assert.ok(input(plc + match[1]).length);
  assert.ok(
    input(plc + "GVL_HMI.TcGVL").includes("Status : ARRAY[0..105] OF DINT"),
  );
  assert.ok(
    input(plc + "FB_CartonCell.TcPOU").includes("StatusBuffer[0] := 51003;"),
  );
  assert.ok(
    input(plc + "FB_ContinuousLine.TcPOU").includes(
      "Words[20] := BOOL_TO_DINT(Enabled)",
    ),
  );
  const sequence = input(plc + "MAIN.TcPOU");
  assert.ok(sequence.includes("Cell.RunScan()"));
  assert.match(sequence, /DemoSequence = 0[\s\S]*GVL_HMI\.Status\[6\] = 0[\s\S]*DemoCommand := E_ConsoleCommand\.Clear;/);
  console.log(
    "PASS · 21 read-only status mappings and matching TwinCAT sources · no connection made",
  );
  process.exit(0);
}
if (
  !values.isolated ||
  !netId ||
  !/^(?:\d{1,3}\.){5}\d{1,3}$/.test(netId) ||
  netId.split(".").some((byte) => Number(byte) > 255)
)
  throw Error(
    "Specify --isolated and --ams-net-id with six octets for the verified simulation runtime.",
  );
if (process.platform !== "win32")
  throw Error("The TwinCAT router backend requires Windows.");
const binary = join(
  resolve(
    values["bin-dir"] ??
      join(process.env.CARGO_TARGET_DIR ?? "target", "debug"),
  ),
  "openwebhmi-gateway.exe",
);
const work = mkdtempSync(join(tmpdir(), "openwebhmi-carton-"));
const project = join(work, "projects", projectId);
const children: ChildProcess[] = [];
const sockets = new Set<WebSocket>();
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
  return new Promise<{ address: string; line: string }>((ready, reject) => {
    child.once("error", reject);
    child.once("exit", () => {
      reject(Error(file + " exited before readiness"));
      if (!stop.signal.aborted)
        stop.abort(Error(file + " exited unexpectedly"));
    });
    createInterface({ input: child.stdout }).on("line", (raw) => {
      const line = stripVTControlCharacters(raw);
      const address = line.match(/127\.0\.0\.1:\d+/);
      if (line.includes(marker) && address)
        ready({ address: address[0], line });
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
  const tags = new Map<string, number>();
  let heartbeat: number | undefined;
  let advancing = false;
  const live = await new Promise<number>((ready, reject) => {
    socket.onclose = () =>
      reject(Error("Gateway disconnected during verification"));
    socket.onmessage = ({ data }) => {
      try {
        const message = JSON.parse(data);
        if (message.kind === "error") throw Error(message.code);
        if (message.kind === "view.definition")
          socket.send(JSON.stringify({ kind: "tag.subscribe", paths }));
        if (message.kind !== "tag.update" || !paths.includes(message.path))
          return;
        if (message.quality !== "good") {
          tags.delete(message.path);
          return;
        }
        assert.equal(message.value.type, "int");
        const value = message.value.value;
        tags.set(message.path, value);
        if (message.path === "cell/heartbeat") {
          if (heartbeat !== undefined && value !== heartbeat) advancing = true;
          heartbeat = value;
        }
        const signature = tags.get("cell/signature");
        if (!signature) return;
        if (signature !== 51002 && signature !== 51003)
          throw Error("Unexpected Carton Cell protocol.");
        if (signature === 51003) {
          if (!tags.has("cell/continuous")) return;
          if (tags.get("cell/continuous") !== 0)
            throw Error(
              "The Viewer requires the five-station bench profile. Continuous-line mode is unsupported.",
            );
        }
        if (advancing && paths.slice(0, 20).every((key) => tags.has(key)))
          ready(signature);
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
  console.log(
    "Viewer verified protocol",
    live,
    "with",
    live === 51003 ? 21 : 20,
    "good signals and an advancing heartbeat.",
  );
}
async function launch() {
  mkdirSync(join(project, "views"), { recursive: true });
  mkdirSync(join(project, "alarms"));
  writeFileSync(
    join(project, "project.toml"),
    template.replace(
      'ams_net_id = "127.0.0.1.1.1"',
      'ams_net_id = "' + netId + '"',
    ),
  );
  writeFileSync(join(project, "views/overview.json"), overview);
  writeFileSync(join(project, "alarms/alarms.json"), alarms);
  const admin = randomUUID();
  const password = randomUUID();
  const gateway = await start(
    binary,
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
  await verifyStream(await login("viewer", password));

  if (values.verify) return;
  let page: string;
  if (existsSync(join(source, "runtime/index.html"))) {
    const server = await start(
      process.execPath,
      [join(source, "serve.ts"), "--port", new URL(url).port, "--simulation"],
      "PackML listening",
      source,
    );
    page = "http://" + server.address + "/";
  } else {
    const vite = await start(
      process.execPath,
      ["node_modules/vite/bin/vite.js", "--host", "127.0.0.1", "--port", "0"],
      "Local:",
      resolve("apps/runtime-web"),
      { VITE_GATEWAY_URL: url },
    );
    page = "http://" + vite.address + "/packml.html?source=gateway";
  }
  if (!(await fetch(page)).ok) throw Error("Carton cell unavailable");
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
      "Startup timed out. Check the TwinCAT router, selected AMS Net ID, port 851, status mapping and PLC heartbeat.",
    );
  });
  await Promise.race([launch(), deadline, stopped]);
  if (!values.verify && !stop.signal.aborted) await stopped;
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
