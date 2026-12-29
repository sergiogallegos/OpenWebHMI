import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomBytes, randomUUID } from "node:crypto";
import { once } from "node:events";
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";

export async function runKit(
  root: string,
  projectId: "mesa-compute" | "arroyo-link" | "rio-claro" | "luma-batch",
) {
  const batch = projectId === "luma-batch";
  let namespace = "",
    mesPort = "",
    runId = "";
  const water = projectId === "rio-claro";
  const pipeline = projectId === "arroyo-link";
  const work = mkdtempSync(join(tmpdir(), projectId + "-"));
  const children: ReturnType<typeof spawn>[] = [];
  const sockets: WebSocket[] = [];
  const binaries = resolve(process.env.CARGO_TARGET_DIR ?? "target", "debug");
  async function start(name: string, args: string[], marker: string) {
    stop.signal.throwIfAborted();
    const child = spawn(
      name === "python"
        ? (process.env.OPENWEBHMI_PYTHON ??
            (process.platform === "win32" ? "python" : "python3"))
        : name === "web"
          ? process.execPath
          : join(binaries, name + (process.platform === "win32" ? ".exe" : "")),
      args,
      {
        cwd: work,
        windowsHide: true,
        env: {
          ...process.env,
          RUST_LOG: "info",
          OPENWEBHMI_JWT_SECRET: randomUUID(),
          OPENWEBHMI_AUDIT_HMAC_KEY:
            name === "openwebhmi-gateway"
              ? randomBytes(32).toString("hex")
              : undefined,
        },
        stdio: ["ignore", "pipe", "inherit"],
      },
    );
    children.push(child);
    const lines = createInterface({ input: child.stdout });
    const interrupted = Promise.withResolvers<never>();
    const abort = () =>
      interrupted.reject(Error(name + " startup interrupted"));
    stop.signal.addEventListener("abort", abort, { once: true });
    const ready = new Promise<string>((resolve, reject) => {
      child.once("error", reject);
      child.once("exit", () =>
        reject(new Error(name + " exited before readiness")),
      );
      lines.on("line", (line) => {
        if (batch) {
          const session = line.match(/^MES session ([0-9a-f-]+) port (\d+)$/);
          if (session) {
            runId = session[1];
            mesPort = session[2];
          }
          const match = line.match(/namespace index (\d+)/);
          if (match) namespace = match[1];
        }
        if (line.startsWith("Observed FC")) console.log(line);
        const address = line.match(/127\.0\.0\.1:(\d+)/);
        if (line.includes(marker) && address) resolve(address[1]);
      });
    });
    return Promise.race([ready, interrupted.promise]).finally(() =>
      stop.signal.removeEventListener("abort", abort),
    );
  }

  async function connect(url: string) {
    const socket = new WebSocket(url);
    sockets.push(socket);
    await once(socket, "open");
    return socket;
  }

  const read = (path: string) => readFileSync(join(root, path), "utf8");
  const stop = new AbortController();
  process.once("SIGINT", () => stop.abort());
  process.once("SIGTERM", () => stop.abort());

  async function request(url: string, message: object) {
    const socket = await connect(url);
    const reply = once(socket, "message");
    socket.send(JSON.stringify(message));
    const result = JSON.parse((await reply)[0].data);
    socket.close();
    if (result.kind === "error") throw Error(result.code);
    return result;
  }

  async function launch() {
    const source = read("project.toml");
    if (batch)
      assert.deepEqual(source.match(/^endpoint = .*$/gm), [
        'endpoint = "opc.tcp://127.0.0.1:0/luma/"',
      ]);
    else
      assert.deepEqual(source.match(/^host = .*$/gm), ['host = "127.0.0.1"']);
    assert.equal(source.match(/^\[\[drivers\]\]/gm)?.length, 1);
    if (water)
      assert.deepEqual(source.match(/^port = .*$/gm), ["port = 15027"]);
    if (batch) {
      assert.equal(source.match(/^address = "ns=0;i=\d+"$/gm)?.length, 64);
      assert.deepEqual(source.match(/^type = .*$/gm), ['type = "opcua"']);
    }
    const project = join(work, "projects", projectId);
    for (const file of ["views/overview.json", "alarms/alarms.json"]) {
      mkdirSync(join(project, file.split("/")[0]), { recursive: true });
      writeFileSync(join(project, file), read(file));
    }
    function simulate(port: string) {
      if (batch)
        return start(
          "python",
          [
            join(root, "loopback.py"),
            process.argv.includes("--check") ||
            process.argv.includes("--test-session")
              ? "5"
              : "1",
          ],
          "namespace index",
        );
      if (water)
        return start(
          "python",
          [join(root, "loopback.py"), port],
          "Rio listening",
        );
      return start(
        "sim-rockwell",
        [
          "--bind",
          "127.0.0.1",
          "--port",
          port,
          "--config",
          join(root, "Sim.toml"),
        ],
        "sim-rockwell listening",
      );
    }
    const simulator = await simulate("0");
    if (batch) assert.ok(Number(namespace) > 0 && mesPort && runId);
    const config = join(project, "project.toml");
    writeFileSync(
      config,
      batch
        ? source
            .replace("127.0.0.1:0/luma/", "127.0.0.1:" + simulator + "/luma/")
            .replaceAll("ns=0;i=", "ns=" + namespace + ";i=")
        : water
          ? source.replace("port = 15027", "port = " + simulator)
          : source.replace(
              'host = "127.0.0.1"',
              'host = "127.0.0.1:' + simulator + '"',
            ),
    );
    const admin = randomUUID(),
      password = randomUUID();
    const port = await start(
      "openwebhmi-gateway",
      [
        "--bind",
        "127.0.0.1:0",
        "--data-dir",
        ".",
        "--admin-password",
        admin,
        "--project",
        config,
      ],
      "gateway listening",
    );
    const url = "ws://127.0.0.1:" + port;
    async function login(username: string, password: string) {
      const response = await request(url, {
        kind: "auth.login",
        username,
        password,
      });
      assert.ok(response.session_token);
      return url + "/?token=" + encodeURIComponent(response.session_token);
    }
    await request(await login("admin", admin), {
      kind: "user.upsert",
      username: "viewer",
      password,
      roles: ["Viewer"],
    });
    const viewer = await login("viewer", password);
    if (!process.argv.includes("--check")) {
      const web = await start(
        "web",
        [
          join(root, "serve.ts"),
          "--port",
          port,
          ...(batch
            ? ["--mes", mesPort, "--run", runId, "--namespace", namespace]
            : []),
        ],
        "listening",
      );
      console.log(
        (batch
          ? "TRAINING • SYNTHETIC RECORD • NO PRODUCT RELEASE"
          : pipeline || water
            ? "TRAINING • SYNTHETIC DATA"
            : "SIMULATION • MC01") +
          "    http://127.0.0.1:" +
          web +
          "/?project=" +
          projectId +
          "&view=overview",
      );
      console.log("viewer  " + password + "    Ctrl+C to close");
      if (process.argv.includes("--test-session")) {
        process.stdin.resume();
        process.stdin.once("end", () => stop.abort());
      }
      await once(stop.signal, "abort");
      return;
    }
    const socket = await connect(viewer);
    const paths = Array.from(
      source.matchAll(/^path = "([^"]+)"/gm),
      (match) => match[1],
    );
    if (batch) {
      assert.equal(new Set(paths).size, 64);
      const pending = new Set(paths);
      let backlog = false,
        complete = false;
      await new Promise<void>((done, reject) => {
        stop.signal.addEventListener("abort", () =>
          reject(
            Error(JSON.stringify({ pending: [...pending], backlog, complete })),
          ),
        );
        socket.onclose = () => reject(Error("Gateway disconnected"));
        socket.onmessage = ({ data }) => {
          const message = JSON.parse(data);
          if (message.kind === "error") reject(Error(message.code));
          if (message.kind === "view.definition")
            socket.send(JSON.stringify({ kind: "tag.subscribe", paths }));
          if (message.kind !== "tag.update" || message.quality !== "good")
            return;
          pending.delete(message.path);
          if (
            message.path.endsWith("MES_QueueDepth") &&
            message.value.value === 94
          )
            backlog = true;
          if (
            message.path.endsWith("Batch_Done") &&
            message.value.value === true
          )
            complete = true;
          if (
            !pending.size &&
            complete &&
            backlog &&
            message.path.endsWith("Sim_Tick") &&
            message.value.value >= 190
          )
            done();
        };
        socket.send(
          JSON.stringify({
            kind: "view.open",
            project_id: projectId,
            view_id: "overview",
          }),
        );
      });
      async function readFixture(path: "ebr" | "state") {
        const response = await fetch(
          "http://127.0.0.1:" + mesPort + "/v1/" + path,
          { redirect: "error", signal: AbortSignal.timeout(3000) },
        );
        assert.ok(response.ok);
        return response.json();
      }
      const doc = await readFixture("ebr");
      assert.deepEqual(doc, JSON.parse(read("Luma_Example_EBR.json")));
      const state = await readFixture("state");
      assert.equal(state["MES.QueueDepth"], 0);
      assert.equal(state["MES.DuplicateReceipts"], 1);
      assert.equal(state["Quality.Status"], "AWAITING_REVIEW");
      console.log(
        "PASS · OPC UA 64 Good · backlog 94 · REST 118 events, 96 accepted, 4 rejected",
      );
      return;
    }
    assert.equal(new Set(paths).size, water ? 139 : pipeline ? 153 : 353);
    if (pipeline || water) {
      let downstream = 0,
        discharge = 0;
      const second = await connect(viewer);
      const clients = [socket, second];
      const pending = clients.map(() => new Set(paths));
      let origin = -1,
        receipt = -1,
        phase = "online";
      await new Promise<void>((done, reject) => {
        stop.signal.addEventListener("abort", () =>
          reject(
            Error(
              JSON.stringify({
                phase,
                origin,
                receipt,
                missing: pending.map((set) => set.size),
              }),
            ),
          ),
        );
        clients.forEach((client, index) => {
          client.onclose = () => reject(Error("Viewer disconnected"));
          client.onmessage = ({ data }) => {
            const message = JSON.parse(data);
            if (message.kind === "error") reject(Error(message.code));
            if (message.kind === "view.definition")
              client.send(JSON.stringify({ kind: "tag.subscribe", paths }));
            if (message.kind !== "tag.update") return;
            if (message.quality === (phase === "lost" ? "bad" : "good"))
              pending[index].delete(message.path);
            if (index === 0 && message.quality === "good") {
              if (message.path.endsWith("Headworks_Inflow"))
                downstream = message.value.value;
              if (message.path.endsWith("WetWell_Discharge"))
                discharge = message.value.value;
              if (
                message.path.endsWith(water ? "WWTP_Sequence" : "ORG_Sequence")
              )
                origin = message.value.value;
              if (
                message.path.endsWith(water ? "LIFT_Sequence" : "RCV_Sequence")
              )
                receipt = message.value.value;
            }
            if (pending.some((set) => set.size)) return;
            if (phase === "restored") {
              done();
              return;
            }
            if (
              phase === "online" &&
              !(water
                ? origin >= 50 &&
                  receipt === 29 &&
                  downstream === 770 &&
                  discharge === 450
                : origin >= 29 && receipt === 19)
            )
              return;
            for (const set of pending) for (const tag of paths) set.add(tag);
            if (phase === "online") {
              phase = "lost";
              children[0].kill();
            } else {
              phase = "restored";
              simulate(simulator).catch(reject);
            }
          };
          client.send(
            JSON.stringify({
              kind: "view.open",
              project_id: projectId,
              view_id: "overview",
            }),
          );
        });
      });
      console.log(
        water
          ? "PASS · 2 Viewers · 139 good, bad and restored · W11 45 vs 77 L/s"
          : "PASS · 2 Viewers · 153 good, bad and restored · RCV frozen while ORG advanced",
      );
      return;
    }
    const pending = new Set(paths);
    let trip = false,
      returned = false,
      proof = false;
    await new Promise<void>((done, reject) => {
      socket.onclose = () => reject(Error("Viewer disconnected"));
      socket.onmessage = ({ data }) => {
        const message = JSON.parse(data);
        if (message.kind === "error") reject(Error(message.code));
        if (message.kind === "view.definition") {
          socket.send(JSON.stringify({ kind: "tag.subscribe", paths }));
          socket.send(
            JSON.stringify({
              kind: "alarm.subscribe",
              project_id: projectId,
            }),
          );
        }
        if (message.quality !== "good") return;
        if (message.kind === "tag.update") {
          pending.delete(message.path);
          if (
            message.path.endsWith("P03_RunProof") &&
            message.value.value === true
          )
            proof = true;
        }
        if (message.kind === "alarm.event" && message.alarm_id === "trip-P01") {
          if (message.state === "active") trip = true;
          if (trip && message.state === "cleared") returned = true;
        }
        if (!pending.size && returned && proof) done();
      };
      socket.send(
        JSON.stringify({
          kind: "view.open",
          project_id: projectId,
          view_id: "overview",
        }),
      );
      stop.signal.addEventListener("abort", () =>
        reject(
          Error(
            JSON.stringify({ missing: pending.size, trip, proof, returned }),
          ),
        ),
      );
    });
    console.log(
      "PASS · 353 good Viewer points · P03 proof · P01 alarm active and cleared",
    );
  }

  if (process.argv.includes("--check"))
    AbortSignal.timeout(95000).addEventListener("abort", () => stop.abort());
  try {
    await launch();
  } finally {
    for (const socket of sockets) socket.close();
    await Promise.all(
      children.map(async (child) => {
        if (child.exitCode !== null || child.signalCode !== null) return;
        const exit = once(child, "exit");
        if (child.kill()) await exit;
      }),
    );
    rmSync(work, { recursive: true, force: true, maxRetries: 3 });
  }
}
