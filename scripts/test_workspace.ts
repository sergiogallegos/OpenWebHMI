/** Exercise a disposable CLI workspace and the built Designer over loopback. */
import { strict as assert } from "node:assert";
import { spawn, spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { once } from "node:events";
import {
  cpSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  symlinkSync,
  unlinkSync,
  writeFileSync,
} from "node:fs";
import { request } from "node:http";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { withChrome } from "./headless_chrome.ts";

const root = join(import.meta.dirname, "..");
const cli = join(
  root,
  "target/debug",
  process.platform === "win32" ? "owhmi.exe" : "owhmi",
);
const work = mkdtempSync(join(root, "target/workspace-"));
const project = join(work, "project");
const candidate = join(work, "candidate");
const designer = join(root, "apps/designer/dist");
const spec = JSON.parse(
  readFileSync(join(root, "examples/authoring/assembly.json"), "utf8"),
);

function generate(directory: string, label: string) {
  spec.stations[0].label = label;
  const input = directory + ".json";
  writeFileSync(input, JSON.stringify(spec));
  const result = spawnSync(
    cli,
    ["project", "init", directory, "--spec", input],
    {
      encoding: "utf8",
      windowsHide: true,
    },
  );
  assert.equal(result.status, 0, "CLI fixture generation failed");
  const { revision } = JSON.parse(result.stdout);
  assert.equal(typeof revision, "string");
  return revision as string;
}
const before = generate(project, "Original loading");
const after = generate(candidate, "Reviewed loading");
assert.notEqual(before, after);

const protocol = "owhmi.preview.v1";

async function checkBoundaries(url: URL) {
  // Pass the raw request target so dot segments aren't normalized away by URL.
  function status(path: string, headers: Record<string, string> = {}) {
    return new Promise<number>((resolve, reject) => {
      const probe = request({
        hostname: url.hostname,
        port: url.port,
        path,
        headers,
        agent: false,
        signal: AbortSignal.timeout(10_000),
      });
      probe.on("response", (reply) => {
        reply.resume();
        resolve(reply.statusCode ?? 0);
      });
      probe.on("upgrade", (_reply, socket) => {
        socket.destroy();
        resolve(101);
      });
      probe.on("error", () => reject(Error("Local workspace request failed")));
      probe.end();
    });
  }
  assert.equal(await status("/?preview&workspace"), 200);
  for (const path of [
    "/project.toml",
    "/machine.spec.json",
    "/views/machine.json",
    "/scripts/summary.py",
    "/assets/../index.html",
    "/assets/%2e%2e/project.toml",
    "/workspace",
  ]) {
    const code = await status(path);
    assert(code >= 400 && code < 500, "Unexpected static access to " + path);
  }
  const secret = url.hash.slice(1);
  const wrong = (secret[0] === "0" ? "1" : "0") + secret.slice(1);
  for (const invalid of [
    { Host: "localhost:" + url.port },
    { Origin: "http://localhost:" + url.port },
    { "Sec-WebSocket-Protocol": protocol + ", session." + wrong },
  ]) {
    const code = await status("/workspace", {
      Host: url.host,
      Origin: url.origin,
      Connection: "Upgrade",
      Upgrade: "websocket",
      "Sec-WebSocket-Version": "13",
      "Sec-WebSocket-Key": randomBytes(16).toString("base64"),
      "Sec-WebSocket-Protocol": protocol + ", session." + secret,
      ...invalid,
    });
    assert.equal(
      code,
      403,
      "Unexpected response to invalid " + Object.keys(invalid)[0],
    );
  }
}

async function checkDesigner(url: URL) {
  await withChrome(async ({ call, evaluate, receive, version }) => {
    const loaded = receive((event) => event.method === "Page.loadEventFired");
    await call("Page.navigate", { url: url.href });
    await loaded;

    async function screen(revision: string, invalid: boolean, action?: string) {
      await evaluate(`new Promise((resolve,reject)=>{
        const expected=${JSON.stringify(revision)};
        const label=${JSON.stringify(revision === before ? "Original loading" : "Reviewed loading")};
        const action=${JSON.stringify(action)};
        const invalid=${invalid};
        const button=name=>[...document.querySelectorAll(".agent-preview button")].find(item=>item.textContent.trim()===name);
        const observer=new MutationObserver(check);
        function check(){
          const alert=document.querySelector(".agent-preview [role=alert]");
          const rendered=document.querySelector(".agent-preview code[title]")?.title;
          if(alert && !rendered) return reject(Error("Designer failed to load a workspace"));
          if(Boolean(alert)!==invalid || rendered!==expected) return;
          if(action==="Pause updates" && !button("Resume updates")) return;
          if(!document.querySelector(".machine-frame")?.textContent.includes(label)) return;
          observer.disconnect();
          resolve(true);
        }
        observer.observe(document.body,{subtree:true,childList:true,attributes:true,characterData:true});
        if(action){
          const control=button(action);
          if(!control) return reject(Error("Missing workspace control "+action));
          control.click();
        }
        check();
      })`);
    }

    await screen(before, false);
    assert(
      await evaluate<boolean>("location.hash === ''"),
      "Designer retained a session fragment",
    );
    // Check the protocol independently of the renderer and return no credentials or source.
    async function exchange(base: string | null, malformed = false) {
      const result = await evaluate<{
        accepted: boolean;
        frames: number;
        revision?: string;
        ok?: boolean;
      }>(`new Promise((resolve,reject)=>{
        const base=${JSON.stringify(base)};
        const ws=new WebSocket("ws://"+location.host+"/workspace",["${protocol}","session.${url.hash.slice(1)}"]);
        const result={accepted:false,frames:0};
        ws.onopen=()=>{
          result.accepted=ws.protocol==="${protocol}";
          const request={kind:"workspace.preview",base_revision:base};
          if(${malformed}) request.project="other";
          ws.send(JSON.stringify(request));
        };
        ws.onmessage=message=>{
          result.frames++;
          const data=JSON.parse(message.data);
          if(data.kind!=="workspace.snapshot" || data.base_revision!==base)
            return reject(Error("Unexpected preview response"));
          result.revision=data.preview.revision;
          result.ok=data.preview.ok;
        };
        ws.onclose=()=>resolve(result);
      })`);
      assert(result.accepted, "Workspace subprotocol negotiation failed");
      assert.equal(result.frames, malformed ? 0 : 1);
      return result;
    }
    const original = await exchange(null);
    assert(
      original.ok && original.revision === before,
      "Unexpected initial snapshot",
    );
    await exchange(before, true);
    await screen(before, false, "Start");
    await screen(before, false, "Advance one cycle");
    const cycles = () =>
      evaluate<string>(
        `document.querySelector('[aria-label="Completed cycles"]').textContent`,
      );
    assert.equal(await cycles(), "1");
    const input = join(project, "machine.spec.json");
    const prior = readFileSync(input);
    writeFileSync(input, "<<<<<<< HEAD");
    await screen(before, true, "Check now");
    assert.equal((await exchange(before)).ok, false);
    writeFileSync(input, prior);
    await screen(before, false, "Check now");
    assert.equal(
      await cycles(),
      "1",
      "Duplicate snapshot reset the simulation",
    );
    cpSync(join(candidate, "machine.spec.json"), input);
    assert.equal(
      (await exchange(before)).ok,
      false,
      "Incomplete multi-file save was accepted",
    );
    await screen(before, true, "Check now");
    await screen(before, true, "Pause updates");
    cpSync(candidate, project, { recursive: true });
    const updated = await exchange(before);
    assert(
      updated.ok && updated.revision === after,
      "Corrected source failed validation",
    );
    assert(
      await evaluate<boolean>(
        `document.querySelector(".agent-preview code[title]")?.title===${JSON.stringify(before)}`,
      ),
      "Preview changed while paused",
    );
    await screen(after, false, "Resume updates");
    assert.equal(
      await cycles(),
      "0",
      "New revision retained stale simulation values",
    );
    await screen(after, false, "Pause updates");
    // Identical content through a junction must still fail root confinement.
    const views = join(project, "views");
    const moved = join(work, "relocated-views");
    renameSync(views, moved);
    try {
      symlinkSync(
        moved,
        views,
        process.platform === "win32" ? "junction" : "dir",
      );
      try {
        assert.equal(
          (await exchange(after)).ok,
          false,
          "Linked views directory was accepted",
        );
      } finally {
        unlinkSync(views);
      }
    } finally {
      renameSync(moved, views);
    }
    // Include the CDP call, browser connection, source validation, response and close.
    const samples: number[] = [];
    for (let index = 0; index < 7; index++) {
      const start = performance.now();
      const reply = await exchange(after);
      samples.push(performance.now() - start);
      assert(
        reply.ok && reply.revision === after,
        "Source did not recover after restoring views",
      );
    }
    samples.sort((left, right) => left - right);
    const reloaded = receive((event) => event.method === "Page.loadEventFired");
    await call("Page.reload");
    await reloaded;
    assert(
      await evaluate<boolean>(`new Promise(resolve=>{
      const observer=new MutationObserver(check);
      function check(){
        const alert=document.querySelector(".agent-preview [role=alert]");
        if(!alert && !document.querySelector(".machine-frame")) return;
        observer.disconnect();
        resolve(!location.hash && Boolean(alert) && !document.querySelector(".machine-frame"));
      }
      observer.observe(document.body,{subtree:true,childList:true});
      check();
    })`),
      "Reloading the scrubbed URL reopened a workspace",
    );
    console.log(
      JSON.stringify({
        ok: true,
        browser: version,
        before,
        after,
        linkedViewsRejected: true,
        samples: samples.length,
        medianRoundTripMs: Number(
          samples[Math.floor(samples.length / 2)].toFixed(2),
        ),
      }),
    );
  });
}

const child = spawn(
  cli,
  ["project", "serve", project, "--designer", designer],
  {
    stdio: ["ignore", "pipe", "ignore"],
    windowsHide: true,
  },
);
const exited = once(child, "exit");
const lines = createInterface({ input: child.stdout });
try {
  const { value } = await lines[Symbol.asyncIterator]().next();
  assert(value, "Service stopped before startup");
  const ready = JSON.parse(value);
  assert(
    ready.ok === true && ready.schema_version === 1,
    "CLI workspace service did not start",
  );
  assert(URL.canParse(ready.url), "Invalid workspace URL");
  const url = new URL(ready.url);
  assert(url.protocol === "http:" && url.hostname === "127.0.0.1" && url.port);
  assert(
    url.pathname === "/" &&
      url.search === "?preview&workspace" &&
      /^#[a-f0-9]{64}$/.test(url.hash),
  );
  await checkBoundaries(url);
  await checkDesigner(url);
} finally {
  lines.close();
  child.kill();
  await exited;
}
