// Node 24+. Build openwebhmi-gateway and Designer first.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomBytes, randomUUID } from "node:crypto";
import { once } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createConnection, createServer, type Socket } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { withDesigner } from "./headless_designer.ts";

const work = mkdtempSync(join(tmpdir(), "screen-sessions-"));
const project = join(work, "projects", "demo");
const password = randomUUID();
const host = "127.0.0.1";
const title = "Title · home";
const label = "Label · home / root";
const stop: (() => Promise<void>)[] = [];

async function gateway() {
  const binary = resolve(
    process.env.CARGO_TARGET_DIR ?? "target",
    "debug",
    process.platform === "win32"
      ? "openwebhmi-gateway.exe"
      : "openwebhmi-gateway",
  );
  const child = spawn(
    binary,
    [
      "--bind",
      host + ":0",
      "--data-dir",
      ".",
      "--admin-password",
      password,
      "--project-store",
      join(work, "projects"),
    ],
    {
      cwd: work,
      windowsHide: true,
      env: {
        ...process.env,
        OPENWEBHMI_JWT_SECRET: randomUUID(),
        OPENWEBHMI_AUDIT_HMAC_KEY: randomBytes(32).toString("hex"),
        RUST_LOG: "info",
      },
      stdio: ["ignore", "pipe", "inherit"],
    },
  );
  const closed = new Promise<void>((resolve) =>
    child.once("close", () => resolve()),
  );
  stop.push(async () => {
    child.kill();
    await closed;
  });
  const lines = createInterface({ input: child.stdout });
  return new Promise<number>((resolve, reject) => {
    child.once("error", reject);
    child.once("exit", () => reject(Error("Gateway exited before readiness")));
    lines.on("line", (line) => {
      const match = line.match(/127\.0\.0\.1:(\d+)/);
      if (match && line.includes("gateway listening"))
        resolve(Number(match[1]));
    });
  });
}

// Interrupt one engineer's TCP connection without replacing the actual WebSocket protocol.
const sockets = new Set<Socket>();
let destination: number;
const relay = createServer((browser) => {
  const upstream = createConnection({ host, port: destination });
  sockets.add(browser);
  browser.on("close", () => {
    sockets.delete(browser);
    upstream.destroy();
  });
  upstream.on("close", () => browser.destroy());
  upstream.on("error", () => browser.destroy());
  browser.on("error", () => upstream.destroy());
  browser.pipe(upstream).pipe(browser);
});

type Page = Parameters<Parameters<typeof withDesigner>[0]>[0];
async function engineer(page: Page, port: number, username: string) {
  await page.evaluate(`
    window.button = name => Array.from(document.querySelectorAll('button')).find(element => element.textContent.trim() === name);
    window.field = name => document.querySelector('input[aria-label="' + name + '"]') ??
      (name === 'Password' ? document.querySelector('input[name=password]') : null);
    window.hasText = text => document.body.innerText.includes(text);
  `);
  const wait = (condition: string) =>
    page.evaluate(`new Promise((resolve, reject) => {
    const observer = new MutationObserver(check);
    observer.observe(document.body,{subtree:true,characterData:true,childList:true,attributes:true});
    AbortSignal.timeout(12000).onabort = () => {
      observer.disconnect();
      reject(Error('Waiting for ' + ${JSON.stringify(condition)} + ' in ' + document.body.innerText.slice(0,600)));
    };
    function check(){ if (${condition}) {observer.disconnect(); resolve(true);} }
    check();
  })`);
  const enabled = (name: string) =>
    `button(${JSON.stringify(name)})?.matches(':enabled')`;
  async function click(name: string) {
    await wait(enabled(name));
    await page.evaluate(`button(${JSON.stringify(name)}).click()`);
  }
  async function edit(name: string, value: string) {
    await page.evaluate(`(() => {
      const input = field(${JSON.stringify(name)});
      if(!input || input.readOnly || input.matches(':disabled')) throw Error('Field unavailable');
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,${JSON.stringify(value)});
      input.dispatchEvent(new Event('input',{bubbles:true}));
    })()`);
  }
  async function verify(expectedTitle: string, text: string) {
    assert.deepEqual(
      await page.evaluate(
        `[field('${title}')?.value,field('${label}')?.value]`,
      ),
      [expectedTitle, text],
    );
  }
  async function stage(generation: number) {
    await click("Stage draft");
    await wait(
      `hasText("Generation ${generation} · Draft pending") && hasText("Draft staged. Runtime unchanged.")`,
    );
  }
  async function review(text: string) {
    await click("Review latest");
    await wait(
      `hasText(${JSON.stringify(text)}) && ${enabled("Review latest")}`,
    );
  }
  await wait('!!field("Gateway URL")');
  await edit("Gateway URL", "ws://" + host + ":" + port);
  await edit("Project ID", "demo");
  await edit("Username", username);
  await edit("Password", password);
  await click("Connect");
  await click("Screen revisions");
  await review("Generation 0");
  await verify("Original", "Before");
  return { wait, click, edit, verify, stage, review };
}

async function run() {
  mkdirSync(join(project, "views"), { recursive: true });
  writeFileSync(
    join(project, "project.toml"),
    'schema_version = 1\nname = "Collaboration"\ndrivers = []\n',
  );
  writeFileSync(
    join(project, "views/home.json"),
    JSON.stringify({
      id: "home",
      title: "Original",
      schema_version: 1,
      root: {
        id: "root",
        kind: "Label",
        props: { text: "Before" },
        bindings: [],
        children: [],
      },
    }),
  );
  const originalPort = await gateway();
  destination = originalPort;
  relay.listen(0, host);
  await once(relay, "listening");
  const address = relay.address();
  assert(address && typeof address !== "string");
  const admin = new WebSocket("ws://" + host + ":" + destination);
  stop.push(async () => admin.close());
  await once(admin, "open");
  async function request(body: object, expected: string) {
    const reply = once(admin, "message", {
      signal: AbortSignal.timeout(12000),
    });
    admin.send(JSON.stringify(body));
    const message = JSON.parse((await reply)[0].data);
    assert.equal(message.kind, expected, message.code);
    return message;
  }
  assert(
    (
      await request(
        { kind: "auth.login", username: "admin", password },
        "auth.result",
      )
    ).session_token,
  );
  for (const username of ["first", "second"])
    await request(
      { kind: "user.upsert", username, roles: ["Designer"], password },
      "user.list",
    );

  await withDesigner(async (first) => {
    await withDesigner(async (second) => {
      const [a, b] = await Promise.all([
        engineer(first, destination, "first"),
        engineer(second, address.port, "second"),
      ]);
      await Promise.all([a.edit(title, "Pump"), b.edit(label, "Standby")]);
      await a.stage(1);
      await b.review("Incoming generation 1");
      assert.equal(await second.evaluate('!!button("Use local")'), false);
      await b.click("Apply reviewed edits");
      await b.verify("Pump", "Standby");
      await b.stage(2);
      await a.review("Generation 2");
      await a.verify("Pump", "Standby");

      await Promise.all([a.edit(label, "Running"), b.edit(label, "Stopped")]);
      await a.stage(3);
      await b.click("Stage draft");
      await b.wait(
        '/conflict/i.test(document.querySelector("[role=alert]")?.textContent)',
      );
      await b.review("Incoming generation 3");
      assert.deepEqual(
        await second.evaluate(
          `Array.from(document.querySelectorAll("tbody td"), cell => (cell.querySelector("div") ?? cell).textContent)`,
        ),
        ["Standby", "Stopped", "Running"],
      );
      await b.click("Use incoming");
      assert(
        await second.evaluate(
          'button("Use incoming").getAttribute("aria-pressed") === "true"',
        ),
      );
      await a.edit(label, "Starting");
      await a.stage(4);
      await b.review("Incoming generation 4");
      assert(
        await second.evaluate(
          'button("Apply reviewed edits").matches(":disabled")',
        ),
      );
      await b.click("Use local");
      await b.click("Apply reviewed edits");
      await b.verify("Pump", "Stopped");
      await b.stage(5);
      await a.review("Generation 5");
      await a.verify("Pump", "Stopped");
      const { state } = await request(
        {
          kind: "project.revision",
          request_id: "check",
          project_id: "demo",
          action: "review",
          version: 0,
          generation: 0,
          views: null,
        },
        "project.revision_result",
      );
      assert.deepEqual(
        [
          state.generation,
          state.draft[0].title,
          state.draft[0].root.props.text,
        ],
        [5, "Pump", "Stopped"],
      );
      const { view } = await request(
        { kind: "view.open", project_id: "demo", view_id: "home" },
        "view.definition",
      );
      assert.deepEqual(
        [view.title, view.root.props.text],
        ["Original", "Before"],
      );

      await b.edit(title, "Retained");
      for (const rotate of [false, true]) {
        if (rotate) destination = await gateway();
        assert(sockets.size);
        for (const browser of sockets) browser.destroy();
        if (rotate) {
          await b.wait('button("Sign in again")?.matches(":enabled")');
          assert.equal(await second.evaluate('!!field("Title · home")'), false);
          await b.edit("Password", password);
          await b.click("Sign in again");
        }
        await b.wait(
          'hasText("Review latest before changing revisions.") && button("Review latest")?.matches(":enabled")',
        );
        await b.verify("Retained", "Stopped");
        assert(
          await second.evaluate('button("Stage draft").matches(":disabled")'),
        );
        await b.review("No newer draft. Local edits preserved.");
      }
      await b.stage(6);

      // The same username and password must not transfer edits to a different user ID.
      await b.edit(title, "Private");
      const { users } = await request({ kind: "user.list" }, "user.list");
      const previous = users.find(
        (user: { username: string }) => user.username === "second",
      );
      assert(previous?.id);
      await request({ kind: "user.delete", user_id: previous.id }, "user.list");
      const replacement = await request(
        {
          kind: "user.upsert",
          username: "second",
          roles: ["Designer"],
          password,
        },
        "user.list",
      );
      assert(
        replacement.users.some(
          (user: { username: string; id: string }) =>
            user.username === "second" && user.id !== previous.id,
        ),
      );
      destination = originalPort;
      for (const browser of sockets) browser.destroy();
      await b.wait('button("Sign in again")?.matches(":enabled")');
      await b.edit("Password", password);
      await b.click("Sign in again");
      await b.wait(
        'document.querySelector("[role=alert]")?.textContent.includes("original account")',
      );
      assert.equal(
        await second.evaluate(
          '!!field("Title · home") || !!button("Stage draft") || hasText("Private")',
        ),
        false,
      );
      console.log(
        JSON.stringify({
          ok: true,
          chrome: first.version,
          designers: 2,
          generation: 6,
          runtime: "Original",
          reconnected: true,
          reauthenticated: true,
          replacementRejected: true,
        }),
      );
    }, address.port);
  }, destination);
}

try {
  await run();
} finally {
  relay.close();
  for (const browser of sockets) browser.destroy();
  for (const close of stop.reverse()) await close();
  rmSync(work, { recursive: true, force: true });
}
