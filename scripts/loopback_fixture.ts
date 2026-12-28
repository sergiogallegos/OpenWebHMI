/** Isolated simulator and gateway processes with stable test-only credentials across restarts. */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { on, once } from "node:events";
import { isAbsolute, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { stripVTControlCharacters } from "node:util";

export function loopbackFixture(work: string, signal: AbortSignal) {
  assert(isAbsolute(work));
  const environment = {
    SystemRoot: process.env.SystemRoot, PATH: process.env.PATH,
    TEMP: work, TMP: work, NO_COLOR: "1", RUST_LOG: "info",
  };
  const credentials = {
    OPENWEBHMI_JWT_SECRET: randomBytes(32).toString("hex"),
    OPENWEBHMI_AUDIT_HMAC_KEY: randomBytes(32).toString("hex"),
  };

  async function start(name: "sim-modbus" | "openwebhmi-gateway", args: string[] = []) {
    assert(!args.some(value => /^--(?:bind|data-dir|(?:audit|auth|alarm|history)-db)(?:=|$)/.test(value)));
    const backup = args.includes("--backup-bind");
    if (backup) assert.equal(args[args.indexOf("--backup-bind") + 1], "127.0.0.1:0");
    const storage = name === "sim-modbus" ? [] : ["--data-dir", join(work, "data")];
    const marker = name === "sim-modbus" ? "sim-modbus listening" : "gateway listening";
    const binary = resolve(process.env.CARGO_TARGET_DIR ?? "target", "debug",
      name + (process.platform === "win32" ? ".exe" : ""));
    const child = spawn(binary, ["--bind", "127.0.0.1:0", ...storage, ...args], {
      cwd: work, windowsHide: true, signal,
      env: name === "sim-modbus" ? environment : { ...environment, ...credentials },
      stdio: ["ignore", "pipe", "pipe"],
    });
    child.stderr.resume();
    const exited = new Promise<void>(done => child.once("close", () => done()));
    const stop = async (how: NodeJS.Signals = "SIGTERM") => { child.kill(how); await exited; };
    let password = "";
    let backupPort: number | undefined;
    try {
      const port = await new Promise<number>((ready, reject) => {
        let listener: number | undefined;
        child.on("error", reject);
        child.once("exit", () => reject(Error(name + " exited before readiness")));
        createInterface({ input: child.stdout }).on("line", raw => {
          const line = stripVTControlCharacters(raw);
          if (line.includes("generated first-run admin password"))
            password = line.match(/password=(\S+)/)?.[1] ?? "";
          const match = line.match(/127\.0\.0\.1:(\d+)/);
          if (line.includes(marker) && match) listener = Number(match[1]);
          if (backup && line.includes("backup HTTP side-channel listening") && match)
            backupPort = Number(match[1]);
          if (listener && (!backup || backupPort)) ready(listener);
        });
      });
      return { port, backupPort, password, stop };
    } catch (error) {
      await stop();
      throw error;
    }
  }

  async function reader(url: string, username: string, password: string) {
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
    send({ kind: "auth.login", username, password });
    assert((await next()).session_token, "Login failed");
    return { send, next, close: () => socket.close() };
  }

  return { start, reader };
}
