/** Compare an unpublished Designer draft with a separate operator browser on loopback. */
import { strict as assert } from "node:assert";
import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import { randomBytes, randomUUID } from "node:crypto";
import { once } from "node:events";
import {
  cpSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { withChrome } from "./headless_chrome.ts";

type Page = Parameters<Parameters<typeof withChrome>[0]>[0];
const root = join(import.meta.dirname, "..");
const work = mkdtempSync(join(tmpdir(), "owhmi-preview-"));
const children: ChildProcess[] = [];
const password = randomUUID();
const draft = join(work, "draft");
const reviewed = join(work, "reviewed");
const published = join(work, "projects/cell1-station");
const runtime = join(root, "apps/runtime-web/dist");
const binary = (name: string) =>
  join(
    root,
    "target/debug",
    name + (process.platform === "win32" ? ".exe" : ""),
  );

function generate(directory: string, label: string) {
  const spec = JSON.parse(
    readFileSync(join(root, "examples/authoring/assembly.json"), "utf8"),
  );
  spec.stations[0].label = label;
  writeFileSync(directory + ".json", JSON.stringify(spec));
  execFileSync(
    binary("owhmi"),
    ["project", "init", directory, "--spec", directory + ".json"],
    {
      cwd: work,
      windowsHide: true,
    },
  );
}

async function start(name: string, args: string[], marker: string) {
  const child = spawn(binary(name), args, {
    cwd: work,
    windowsHide: true,
    env: {
      ...process.env,
      RUST_LOG: "info",
      OPENWEBHMI_JWT_SECRET: randomUUID(),
      OPENWEBHMI_AUDIT_HMAC_KEY: name === "openwebhmi-gateway" ? randomBytes(32).toString("hex") : undefined,
    },
    stdio: ["ignore", "pipe", "pipe"],
  });
  children.push(child);
  child.stderr.resume();
  const logs = createInterface({ input: child.stdout });
  return new Promise<string>((resolve, reject) => {
    child.once("error", reject);
    child.once("exit", () => reject(Error(name + " stopped before startup")));
    logs.on("line", (line) => {
      if (name === "owhmi") {
        const result = JSON.parse(line);
        if (result.ok) resolve(result.url);
        else reject(Error("Could not start the CLI workspace"));
      } else {
        const address = line.match(/127\.0\.0\.1:\d+/);
        if (line.includes(marker) && address) resolve(address[0]);
      }
    });
  });
}

async function stop(child: ChildProcess) {
  if (child.exitCode !== null || child.signalCode !== null || !child.pid)
    return;
  const exited = once(child, "exit");
  child.kill();
  await exited;
}

async function navigate(page: Page, url: string) {
  const loaded = page.receive(
    (event) => event.method === "Page.loadEventFired",
  );
  await page.call("Page.navigate", { url });
  await loaded;
}

async function check(page: Page, expression: string, description: string) {
  await page.evaluate(`new Promise((resolve, reject) => {
    const check = () => {
      if (${expression}) { observer.disconnect(); resolve(true); }
    };
    const observer = new MutationObserver(check);
    observer.observe(document.body, {subtree:true, attributes:true, childList:true, characterData:true});
    AbortSignal.timeout(15000).onabort = () => reject(Error(${JSON.stringify(description)}));
    check();
  })`);
}

async function login(page: Page, gateway?: string) {
  const selector = gateway ? ".binding-login" : "form";
  await check(
    page,
    `document.querySelector("${selector}")`,
    "Login form unavailable",
  );
  await page.evaluate(`(() => {
    const form = document.querySelector("${selector}");
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    const values = ${JSON.stringify(gateway ? [gateway, "admin", password] : ["admin", password])};
    form.querySelectorAll("input").forEach((input, i) => {
      set.call(input, values[i]);
      input.dispatchEvent(new Event("input", {bubbles:true}));
    });
    form.requestSubmit();
  })()`);
}

const cycles =
  'document.querySelector(\'[aria-label="Completed cycles"]\')?.textContent === "1234"';
const live = "document.querySelector('.binding-status [data-state=\"live\"]')";
const row =
  '[...document.querySelectorAll(".binding-list tbody tr")].find(row => row.querySelector("code").textContent === "cell/cycles")';
const machine = 'document.querySelector(".machine-frame")?.textContent';
const click = (page: Page, label: string) =>
  page.evaluate(`
  [...document.querySelectorAll("button")].find(b => b.textContent.trim() === ${JSON.stringify(label)}).click()`);

async function compare(
  operator: Page,
  editor: Page,
  workspace: string,
  gateway: string,
) {
  await editor.call("Emulation.setDeviceMetricsOverride", {
    width: 1440,
    height: 1000,
    deviceScaleFactor: 1,
    mobile: false,
  });
  await navigate(editor, workspace);
  await check(
    editor,
    `${machine}?.includes("Original loading")`,
    "Draft not rendered",
  );
  await click(editor, "Inspect live bindings");
  await login(editor, gateway);
  const reading = `${live} && ${row}?.querySelector('[data-quality="good"]') && ${cycles}`;
  await check(editor, reading, "Missing live cycle count");
  assert(
    await editor.evaluate(`(() => {
    const sample = ${row};
    const start = document.querySelector('.machine-frame button[aria-label="Start"]');
    return start?.disabled && sample.cells[1].textContent === "cell" &&
      sample.cells[2].textContent === "1234" && Number.isFinite(Date.parse(sample.cells[5].textContent));
  })()`),
    "Missing provenance or command control not disabled",
  );
  await editor.evaluate(`${row}.scrollIntoView({block:"center"})`);
  const { data } = await editor.call<{ data: string }>(
    "Page.captureScreenshot",
    { format: "png" },
  );
  writeFileSync(
    join(root, "target/live-preview.png"),
    Buffer.from(data, "base64"),
  );
  await click(editor, "Production");
  await check(
    editor,
    `!${row} && document.querySelector('.binding-list')?.textContent.includes('cell/trend')`,
    "Binding list did not switch pages",
  );
  await click(editor, "Overview");
  await check(editor, reading, "No fresh sample after navigation");
  cpSync(reviewed, draft, { recursive: true });
  await click(editor, "Check now");
  await check(
    editor,
    `${machine}?.includes("Reviewed loading") && ${reading}`,
    "Draft refresh lost inspection",
  );
  assert(
    await operator.evaluate(
      `${machine}?.includes("Original loading") && !${machine}?.includes("Reviewed loading") && ${cycles}`,
    ),
  );
  await click(editor, "Disconnect");
  await check(
    editor,
    `!${live} && ${row}?.cells[2].textContent === "—" && !(${cycles})`,
    "Disconnected data remained visible",
  );
  await login(editor, gateway);
  await check(editor, reading, "Failed to reconnect read-only");
  await stop(children[1]);
  await check(
    editor,
    `document.querySelector('.binding-status [data-state="disconnected"]') && ${row}?.cells[2].textContent === "—" && !(${cycles})`,
    "Socket loss retained a stale live value",
  );
  console.log(
    editor.version,
    "passed page changes, draft isolation, reconnect and gateway loss",
  );
}

const files = new Map<string, { type: string; bytes: Buffer }>();
const http = createServer((request, response) => {
  const file = files.get(request.url?.split("?")[0] ?? "");
  if (!file) return response.writeHead(404).end();
  response.writeHead(200, { "Content-Type": file.type }).end(file.bytes);
});

try {
  generate(draft, "Original loading");
  generate(reviewed, "Reviewed loading");
  mkdirSync(published, { recursive: true });
  cpSync(join(draft, "views"), join(published, "views"), { recursive: true });
  const view = join(published, "views/machine.json");
  const original = readFileSync(view);
  writeFileSync(
    join(work, "Sim.toml"),
    `[[tag]]
name = "Cycles"
type = "DINT"
behavior = {kind = "static", value = 1234}
`,
  );
  const simulator = await start(
    "sim-rockwell",
    ["--bind", "127.0.0.1", "--port", "0", "--config", "Sim.toml"],
    "sim-rockwell listening",
  );
  const project = join(published, "project.toml");
  writeFileSync(
    project,
    `schema_version = 1
name = "cell1-station"
[[drivers]]
id = "cell"
type = "rockwell"
[drivers.config]
host = "${simulator}"
slot = 0
poll_rate_ms = 100
[[tags]]
path = "cell/cycles"
driver = "cell"
address = "Cycles"
`,
  );
  const gateway =
    "ws://" +
    (await start(
      "openwebhmi-gateway",
      [
        "--bind",
        "127.0.0.1:0",
        "--data-dir",
        join(work, "data"),
        "--project",
        project,
        "--admin-password",
        password,
      ],
      "gateway listening",
    ));
  const workspace = await start(
    "owhmi",
    [
      "project",
      "serve",
      draft,
      "--designer",
      join(root, "apps/designer/dist"),
      "--preview-gateway",
      gateway,
    ],
    "",
  );
  // Only the built Runtime assets are reachable. The project and credentials stay outside the web root.
  files.set("/", {
    type: "text/html; charset=utf-8",
    bytes: Buffer.from(
      readFileSync(join(runtime, "index.html"), "utf8").replace(
        "<head>",
        `<head><meta name="gateway" content="${gateway}">`,
      ),
    ),
  });
  for (const file of readdirSync(join(runtime, "assets"))) {
    if (/\.(js|css)$/.test(file))
      files.set("/assets/" + file, {
        type: file.endsWith(".css") ? "text/css" : "text/javascript",
        bytes: readFileSync(join(runtime, "assets", file)),
      });
  }
  http.listen(0, "127.0.0.1");
  await once(http, "listening");
  const address = http.address();
  assert(address && typeof address !== "string");
  await withChrome(async (operator) => {
    await navigate(
      operator,
      `http://127.0.0.1:${address.port}/?project=cell1-station&view=machine`,
    );
    await login(operator);
    await check(
      operator,
      `${machine}?.includes("Original loading") && ${cycles}`,
      "Operator view missing",
    );
    await withChrome((editor) => compare(operator, editor, workspace, gateway));
  });
  assert.deepEqual(readFileSync(view), original, "Operator source changed");
} finally {
  http.close();
  await Promise.all(children.map(stop));
  assert.equal(dirname(realpathSync(work)), realpathSync(tmpdir()));
  rmSync(work, { recursive: true, force: true, maxRetries: 3 });
}
