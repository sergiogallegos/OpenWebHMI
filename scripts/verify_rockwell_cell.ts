/**
 * Run with Node 24+ after building sim-rockwell and openwebhmi-gateway.
 * Use --assembly for the 59-tag kit or --station for the 67-tag manual tools kit.
 * Only generated loopback inputs are accepted. No machine commands are issued.
 */
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { randomBytes, randomUUID } from "node:crypto";
import { once } from "node:events";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";

const work = mkdtempSync(join(tmpdir(), "openwebhmi-cell-"));
const children: ReturnType<typeof spawn>[] = [];
const sockets: WebSocket[] = [];
const script = resolve("scripts/rockwell_cell.py");
const binaries = resolve(process.env.CARGO_TARGET_DIR ?? "target", "debug");
const assembly = process.argv[2] === "--station"
  ? { id: "cell1-station", count: 67 }
  : process.argv[2] === "--assembly" ? { id: "cell1", count: 59 } : undefined;
const stationSignals = new Map([
  ["cell/clampClosed", true],
  ["cell/servoIndexed", true],
  ["cell/robotAtPick", false],
  ["cell/visionPassed", false],
  ["cell/clampRequest", false],
  ["cell/servoRequest", false],
  ["cell/robotRequest", false],
  ["cell/visionRequest", false],
]);
const expected = new Map<string, string | number | boolean>([
  ["infeed", true],
  ["vision", true],
  ["outfeedClear", true],
  ["running", true],
  ["auto", true],
  ["fault", false],
  ["startAllowed", false],
  ["state", "Running"],
  ["message", "Inspection in progress"],
  ["faultMessage", ""],
  ["alarms", 0],
  ["clock", "09:25:36"],
  ["total", 1284],
  ["passed", 1260],
  ["failed", 24],
  ["yield", 98.13],
  ["part", "AC-1284"],
  ["result", "Pass"],
]);

function generate(...args: string[]) {
  execFileSync(process.env.OPENWEBHMI_PYTHON ?? "python3", [script, ...args], {
    cwd: work,
    stdio: "inherit",
  });
}

async function start(name: string, args: string[], marker: string) {
  const child = spawn(
    join(binaries, name + (process.platform === "win32" ? ".exe" : "")),
    args,
    {
      cwd: work,
      env: {
        ...process.env,
        RUST_LOG: "info",
        OPENWEBHMI_JWT_SECRET: randomUUID(),
        OPENWEBHMI_AUDIT_HMAC_KEY: name === "openwebhmi-gateway" ? randomBytes(32).toString("hex") : undefined,
      },
      stdio: ["ignore", "pipe", "inherit"],
    },
  );
  children.push(child);
  const lines = createInterface({ input: child.stdout });
  return new Promise<string>((resolve, reject) => {
    child.once("error", reject);
    child.once("exit", () =>
      reject(new Error(name + " exited before readiness")),
    );
    lines.on("line", (line) => {
      const address = line.match(/127\.0\.0\.1:(\d+)/);
      if (line.includes(marker) && address) resolve(address[1]);
    });
  });
}

async function connect(url: string) {
  const socket = new WebSocket(url);
  sockets.push(socket);
  await once(socket, "open");
  return socket;
}

function startSimulator(port: string) {
  return start(
    "sim-rockwell",
    ["--bind", "127.0.0.1", "--port", port, "--config", "release/Sim.toml"],
    "sim-rockwell listening",
  );
}

async function verifyAssembly(socket: WebSocket, project: string, simulatorPort: string) {
  const paths = Array.from(project.matchAll(/^path = "(cell\/\w+)"$/gm), (match) => match[1]);
  assert.ok(assembly);
  assert.equal(paths.length, assembly.count);
  assert.equal(new Set(paths).size, assembly.count);
  if (assembly.id === "cell1-station")
    for (const path of stationSignals.keys()) assert.ok(paths.includes(path), path);
  const pending = new Set(paths);
  const simulator = children[0];
  let phase: "initial" | "lost" | "restored" = "initial";
  await new Promise<void>((resolve, reject) => {
    socket.onclose = () => reject(Error("Gateway connection lost"));
    socket.onmessage = ({ data }) => {
      try {
        const message = JSON.parse(data);
        if (message.kind === "error") throw Error(message.code);
        if (message.kind === "view.definition") {
          socket.send(JSON.stringify({ kind: "tag.subscribe", paths }));
        }
        if (message.kind !== "tag.update" || !pending.has(message.path)) return;
        if (message.quality !== (phase === "lost" ? "bad" : "good")) return;
        if (phase !== "lost" && message.path === "cell/part")
          assert.equal(message.value.value, "AC-000010");
        if (phase !== "lost" && stationSignals.has(message.path))
          assert.equal(message.value.value, stationSignals.get(message.path), message.path);
        pending.delete(message.path);
        if (pending.size) return;
        if (phase === "restored") return resolve();
        for (const path of paths) pending.add(path);
        if (phase === "initial") {
          phase = "lost";
          assert.ok(simulator.kill());
        } else {
          phase = "restored";
          const stopped = simulator.exitCode === null && simulator.signalCode === null
            ? once(simulator, "exit") : Promise.resolve();
          stopped.then(() => startSimulator(simulatorPort)).catch(reject);
        }
      } catch (error) {
        reject(error);
      }
    };
    socket.send(JSON.stringify({ kind: "view.open", project_id: assembly.id, view_id: "machine" }));
  });
  console.log(`PASS · Cell 1 · ${assembly.count} good → bad → good · loopback restart · no writes`);
}

async function verify() {
  const profile = "profile.json";
  if (process.argv.length > 3)
    throw Error("Expected at most one private mapping profile");
  if (assembly) {
    const folder = join(work, "release", "projects", assembly.id);
    mkdirSync(join(folder, "views"), { recursive: true });
    const sample = resolve("examples/projects", assembly.id);
    for (const file of ["project.toml", "commands.json", "views/machine.json"])
      copyFileSync(join(sample, file), join(folder, file));
    if (assembly.id === "cell1-station") {
      mkdirSync(join(folder, "alarms"));
      copyFileSync(join(sample, "alarms/alarms.json"), join(folder, "alarms/alarms.json"));
    }
    copyFileSync(join(sample, "Sim.toml"), join(work, "release", "Sim.toml"));
  } else if (process.argv[2]) {
    const config = JSON.parse(readFileSync(process.argv[2], "utf8"));
    // Exercise private tag names against the loopback simulator without contacting that controller.
    config.host = "127.0.0.1";
    config.slot = 0;
    writeFileSync(join(work, profile), JSON.stringify(config));
  } else generate("init", profile);
  if (!assembly) generate("stage", profile, "--out", "release");
  const id = assembly?.id ?? JSON.parse(readFileSync(join(work, profile), "utf8")).id;
  const project = join(work, "release", "projects", id, "project.toml");
  const source = readFileSync(project, "utf8");
  assert.deepEqual(source.match(/^host = .*$/gm), ['host = "127.0.0.1"']);
  const simulator = await startSimulator("0");
  writeFileSync(
    project,
    source.replace(
      'host = "127.0.0.1"',
      'host = "127.0.0.1:' + simulator + '"',
    ),
  );
  const password = randomUUID();
  const port = await start(
    "openwebhmi-gateway",
    [
      "--bind",
      "127.0.0.1:0",
      "--data-dir",
      ".",
      "--admin-password",
      password,
      "--project",
      project,
      ...(assembly ? ["--machine-commands", `release/projects/${assembly.id}/commands.json`] : []),
    ],
    "gateway listening",
  );
  const url = "ws://127.0.0.1:" + port;
  const auth = await connect(url);
  const login = once(auth, "message");
  auth.send(
    JSON.stringify({ kind: "auth.login", username: "admin", password }),
  );
  const result = JSON.parse((await login)[0].data);
  assert.ok(result.session_token, "Local authentication failed");
  auth.close();
  const socket = await connect(
    url + "/?token=" + encodeURIComponent(result.session_token),
  );
  if (assembly) return verifyAssembly(socket, source, simulator);
  const paths = Array.from(expected.keys(), (key) => id + "/" + key);
  await new Promise<void>((resolve, reject) => {
    socket.onclose = () =>
      reject(new Error("Gateway disconnected before all readings arrived"));
    socket.onmessage = ({ data }) => {
      try {
        const message = JSON.parse(data);
        if (message.kind === "error") throw Error(message.code);
        if (message.kind === "view.definition") {
          socket.send(JSON.stringify({ kind: "tag.subscribe", paths }));
        }
        if (
          message.kind !== "tag.update" ||
          message.quality !== "good" ||
          !paths.includes(message.path)
        )
          return;
        const key = message.path.slice(id.length + 1);
        if (!expected.has(key)) return;
        const target = expected.get(key);
        assert.equal(
          message.value.type,
          key === "yield"
            ? "real"
            : typeof target === "number"
              ? "int"
              : typeof target === "boolean"
                ? "bool"
                : "string",
        );
        if (key === "yield")
          assert.ok(Math.abs(message.value.value - 98.13) < 0.001);
        else assert.equal(message.value.value, target, key);
        expected.delete(key);
        if (!expected.size) resolve();
      } catch (error) {
        reject(error);
      }
    };
    socket.send(
      JSON.stringify({ kind: "view.open", project_id: id, view_id: "machine" }),
    );
  });
  console.log(
    "PASS · authenticated machine view · 18 good signals · loopback only · no writes",
  );
}

try {
  const timeout = AbortSignal.timeout(30000);
  await Promise.race([
    verify(),
    once(timeout, "abort").then(() => {
      if (assembly)
        throw Error(`Timed out waiting for all ${assembly.count} station tags to recover after simulator restart`);
      throw Error("Timed out waiting for " + [...expected.keys()].join(", "));
    }),
  ]);
} finally {
  for (const socket of sockets) socket.close();
  await Promise.all(
    children.reverse().map(async (child) => {
      if (child.pid && child.exitCode === null && child.signalCode === null) {
        const exited = once(child, "exit");
        child.kill();
        await exited;
      }
    }),
  );
  rmSync(work, { recursive: true, force: true });
}
