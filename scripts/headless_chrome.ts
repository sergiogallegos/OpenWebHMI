import { strict as assert } from "node:assert";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";

const chrome = process.env.STATION_CHROME ?? (process.platform === "win32"
  ? join(process.env.ProgramFiles!, "Google/Chrome/Application/chrome.exe") : "google-chrome");

type BrowserChecks = (page: {
  call: <Result = void>(method: string, params?: object) => Promise<Result>;
  evaluate: <Value = void>(expression: string) => Promise<Value>;
  receive: <Result>(matches: (message: { id?: number; method?: string }) => boolean) => Promise<Result>;
  version: string;
}) => Promise<void>;

export async function withChrome(checks: BrowserChecks) {
  const profile = mkdtempSync(join(tmpdir(), "station-chrome-"));
  const child = spawn(chrome, [
    "--headless", "--disable-gpu", "--disable-background-networking", "--no-first-run",
    "--force-color-profile=srgb", "--remote-debugging-port=0", "--user-data-dir=" + profile,
    ...(process.env.STATION_SINGLE_PROCESS === "1" ? ["--single-process", "--in-process-gpu"] : []),
    "about:blank",
  ], { stdio: ["ignore", "ignore", "pipe"], windowsHide: true });
  const deadline = AbortSignal.timeout(90_000);
  deadline.addEventListener("abort", () => child.kill());
  const exited = once(child, "exit");
  let socket: WebSocket | undefined;
  try {
    const ready = new Promise<string>((resolve, reject) => {
      const lines = createInterface({ input: child.stderr });
      lines.on("line", line => {
        const port = line.match(/DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)/);
        if (port) resolve(port[1]);
      });
      lines.on("close", () => reject(new Error("Chrome exited before it was ready")));
    });
    const port = await Promise.race([ready, exited.then(() => { throw Error("Chrome exited"); })]);
    const endpoint = "http://127.0.0.1:" + port;
    const { Browser } = await (await fetch(endpoint + "/json/version")).json();
    const page = await (await fetch(endpoint + "/json/new?about:blank", { method: "PUT" })).json();
    socket = new WebSocket(page.webSocketDebuggerUrl);
    await once(socket, "open");
    const browser = socket;
    let sequence = 0;
    function receive<Result>(matches: (message: { id?: number; method?: string }) => boolean) {
      return new Promise<Result>((resolve, reject) => {
        const onClose = () => reject(new Error("Chrome disconnected"));
        const listener = (event: MessageEvent) => {
          const message = JSON.parse(event.data);
          if (!matches(message)) return;
          browser.removeEventListener("message", listener);
          browser.removeEventListener("close", onClose);
          if (message.error) reject(new Error(message.error.message));
          else resolve(message.result);
        };
        browser.addEventListener("message", listener);
        browser.addEventListener("close", onClose, { once: true });
      });
    }
    function call<Result = void>(method: string, params = {}) {
      const id = ++sequence;
      const reply = receive<Result>(message => message.id === id);
      browser.send(JSON.stringify({ id, method, params }));
      return reply;
    }
    async function evaluate<Value = void>(expression: string) {
      const result = await call<{
        result: { value: Value };
        exceptionDetails?: { exception?: { description: string } };
      }>("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
      assert(!result.exceptionDetails, result.exceptionDetails?.exception?.description ?? "Browser evaluation failed");
      return result.result.value;
    }
    await call("Page.enable");
    await checks({ call, evaluate, receive, version: Browser });
  } finally {
    socket?.close();
    child.kill();
    await exited;
    rmSync(profile, { recursive: true, force: true, maxRetries: 3 });
  }
}
