/** Exercise the connected PackML Viewer against a disposable ADS/TCP peer. */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import { copyFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { initial, step, tags, type Action, type Frame } from "../apps/runtime-web/src/packml/model.ts";
import { packmlRecovery } from "./check_packml_recovery.ts";
import { withChrome } from "./headless_chrome.ts";
import { loopbackFixture } from "./loopback_fixture.ts";
import { packmlFixture } from "./packml_ads_fixture.ts";
import { runtimeLogin } from "./runtime_browser.ts";

assert.equal(process.argv.length, 2, "This check accepts no external target");
const source = resolve("examples/projects/packml-ads");
const build = resolve("apps/runtime-web/build/packml-connected");
const work = mkdtempSync(join(tmpdir(), "packml-recovery-"));
const signal = AbortSignal.timeout(120_000);
const { start, reader } = loopbackFixture(work, signal);

function project(port: number) {
  const root = join(work, "projects", "packml-ads");
  const template = readFileSync(join(source, "project.toml"), "utf8").replaceAll("\r\n", "\n");
  const tags = template.slice(template.indexOf("[[tags]]"));
  assert.equal(tags.match(/^\[\[tags\]\]$/gm)?.length, 21);
  assert.equal(tags.match(/^\[/gm)?.length, 21);
  mkdirSync(root, { recursive: true });
  for (const name of ["views", "alarms"])
    cpSync(join(source, name), join(root, name), { recursive: true });
  const path = join(root, "project.toml");
  // The shipped kit uses the TwinCAT router. Only copy its status mappings.
  writeFileSync(path, `schema_version = 1
name = "packml-ads"
[[drivers]]
id = "cell"
type = "ads"
[drivers.config]
backend = "ads_rs_tcp"
host = "127.0.0.1"
tcp_port = ${port}
ams_net_id = "127.0.0.1.1.1"
ports = [851]
poll_rate_ms = 100
timeout_ms = 2000
${tags}`);
  return path;
}

async function viewer(port: number, check: (page: string) => Promise<void>) {
  const runtime = join(work, "runtime");
  mkdirSync(runtime);
  copyFileSync(join(build, "packml.html"), join(runtime, "index.html"));
  for (const folder of ["assets", "legal"])
    cpSync(join(build, folder), join(runtime, folder), { recursive: true });
  copyFileSync(join(source, "serve.ts"), join(work, "serve.ts"));
  const host = spawn(process.execPath, ["serve.ts", "--port", String(port), "--simulation"], {
    cwd: work, windowsHide: true, stdio: ["ignore", "pipe", "inherit"],
  });
  const exited = once(host, "exit");
  try {
    const lines = createInterface({ input: host.stdout });
    const [line] = await Promise.race([
      once(lines, "line", { signal }),
      exited.then(() => assert.fail("PackML static host exited before readiness")),
    ]);
    const match = /^PackML listening (http:\/\/127\.0\.0\.1:\d+\/)$/.exec(line);
    assert(match);
    await check(match[1]);
  } finally {
    host.kill();
    await exited;
  }
}

const stopped = { ...initial, state: 2, station: 0, accepted: 0, rejected: 0 };

function status(frame: Frame) {
  // Protocol 51003 adds the single-carton mode word at index 20.
  return [...tags.map(tag => frame[tag]), 0];
}

function advance(frame: Frame, target: number, ...actions: Action[]) {
  for (const action of actions) frame = step(frame, action);
  for (let scan = 0; frame.state !== target && scan < 180; scan++)
    frame = step(frame, "tick");
  assert.equal(frame.state, target);
  return frame;
}

function begin(frame: Frame, seal: "Missing seal" | "Restore seal") {
  return advance(advance(frame, 4, "Reset"), 6, seal, "Start");
}

async function run() {
  let words = status(stopped);
  let heartbeat = 0;
  let frozen = false;
  const peer = await packmlFixture(words);
  function publish(next: number[]) {
    words = next;
    words[9] = ++heartbeat;
    peer.publish(words);
  }
  const clock = setInterval(() => {
    if (!frozen) publish(words);
  }, 250);
  let gateway: Awaited<ReturnType<typeof start>> | undefined;
  try {
    gateway = await start("openwebhmi-gateway", ["--project", project(peer.port)]);
    const url = "ws://127.0.0.1:" + gateway.port;
    const password = randomUUID();
    const admin = await reader(url, "admin", gateway.password);
    try {
      admin.send({ kind: "user.upsert", username: "viewer", password, roles: ["Viewer"] });
      assert.equal((await admin.next()).kind, "user.list");
    } finally {
      admin.close();
    }
    await viewer(gateway.port, async page => withChrome(async browser => {
      const { call, receive, evaluate } = browser;
      const loaded = receive(event => event.method === "Page.loadEventFired");
      await call("Page.navigate", { url: page });
      await loaded;
      const { until } = await runtimeLogin(browser, { username: "viewer", password });
      const probe = await packmlRecovery({ url, password, signal });
      const pill = 'document.querySelector(".packml-cell .pill[data-state]")';
      async function observe(label: string, expected: string, next: number[] | null) {
        const total = next ? next[5] + next[16] : 0;
        const counts = next ? [String(total), String(next[5]), String(next[16]),
          total ? (100 * next[5] / total).toFixed(1) + "%" : "—"] : [];
        const metrics = ["Cartons sorted", "Accepted", "Rejected", "First pass yield"];
        const matches = counts.map((value, index) =>
          `document.querySelector('[data-metric="${metrics[index]}"] strong')?.textContent === "${value}"`);
        await until([`${pill}?.textContent === "${expected}"`, ...matches].join(" && "), label);
        assert.equal(await evaluate('document.querySelectorAll(".ow-command-label").length'), 0);
        assert(await evaluate<boolean>('document.body.innerText.includes("ADS · Simulator")'));
        if (!next) {
          assert.equal(await evaluate(`${pill}.dataset.state`), "Unavailable");
          assert.equal(await evaluate('document.querySelectorAll(".pc-metrics").length'), 0);
        }
        if (expected === "Stopped")
          assert.equal(await evaluate(`${pill}.dataset.state`), "Stopped");
        console.log(JSON.stringify({ label, state: expected, counts }));
      }
      async function verify(label: string, expected: string, frame: Frame) {
        publish(status(frame));
        await probe.good([...words]);
        await observe(label, expected, words);
      }
      try {
        await verify("baseline", "Stopped", stopped);
        let frame = stopped;
        for (let carton = 1; carton <= 3; carton++) {
          frame = advance(begin(frame, "Restore seal"), 17);
          assert.deepEqual([frame.accepted, frame.rejected], [carton, 0]);
          await verify("carton " + carton, "Complete", frame);
        }
        frame = begin(frame, "Restore seal");
        await verify("running", "Execute", frame);
        frame = advance(frame, 11, "Hold");
        await verify("hold", "Held", frame);
        frame = advance(frame, 6, "Unhold");
        await verify("unhold", "Execute", frame);
        frozen = true;
        await observe("heartbeat stalled", "Unavailable", null);
        frozen = false;
        await verify("heartbeat restored", "Execute", frame);
        peer.interrupt();
        await probe.bad();
        await observe("ADS interrupted", "Unavailable", null);
        // The source completes two cartons while the Viewer has no connection.
        frame = advance(begin(advance(frame, 17), "Missing seal"), 17);
        assert.deepEqual([frame.accepted, frame.rejected, frame.inspection], [4, 1, 2]);
        publish(status(frame));
        peer.resume();
        await probe.good([...words]);
        await observe("ADS recovered", "Complete", words);
        frame = advance(begin(frame, "Restore seal"), 17);
        assert.deepEqual([frame.accepted, frame.rejected], [5, 1]);
        await verify("seal restored", "Complete", frame);
        peer.interrupt();
        await probe.bad();
        await observe("source restart", "Unavailable", null);
        heartbeat = 0;
        publish(status(stopped));
        peer.resume();
        await probe.good([...words]);
        await observe("counter reset", "Stopped", words);
        const evidence = peer.snapshot();
        assert.equal(evidence.writes, 0);
        assert.deepEqual(evidence.errors, []);
        assert(evidence.connections >= 3 && evidence.registrations >= 63);
        assert.equal(evidence.active, 21);
        console.log(JSON.stringify(evidence));
      } finally {
        probe.close();
      }
    }));
  } finally {
    clearInterval(clock);
    await gateway?.stop();
    peer.close();
  }
}

try {
  await run();
} finally {
  rmSync(work, { recursive: true, force: true });
}
