import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { copyFile, mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import test from "node:test";

test("Viewer bridge reads only bounded, same-origin synthetic records and fails closed", async () => {
  const workspace = await mkdtemp(join(tmpdir(), "luma-bridge-"));
  const requests: string[] = [];
  const fixture = { training: true, events: [] };
  let reply: unknown = fixture;
  const server = createServer((request, response) => {
    requests.push(request.method + " " + request.url);
    if (reply === null) {
      response.writeHead(503).end();
      return;
    }
    const body = JSON.stringify(reply);
    response
      .writeHead(200, {
        "Content-Type": "application/json",
        "Content-Length": Buffer.byteLength(body),
      })
      .end(body);
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const address = server.address();
  assert.ok(address && typeof address !== "string");
  const port = String(address.port);
  await mkdir(join(workspace, "runtime"));
  await writeFile(join(workspace, "runtime/index.html"), "<head></head>");
  await copyFile(
    join(import.meta.dirname, "serve.ts"),
    join(workspace, "serve.ts"),
  );
  const run = crypto.randomUUID();
  const child = spawn(
    process.execPath,
    [
      "serve.ts",
      "--port",
      port,
      "--mes",
      port,
      "--namespace",
      "9",
      "--run",
      run,
    ],
    { cwd: workspace, windowsHide: true, stdio: ["ignore", "pipe", "inherit"] },
  );
  try {
    const lines = createInterface({ input: child.stdout });
    const [line] = await Promise.race([
      once(lines, "line"),
      once(child, "exit"),
    ]);
    const base = String(line).match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
    assert.ok(base);
    const html = await (await fetch(base)).text();
    assert.match(html, /name="namespace" content="9"/);
    const headers = { "Sec-Fetch-Site": "same-origin" };
    const record = () => fetch(base + "/mes/record", { headers });
    assert.equal((await fetch(base + "/mes/record")).status, 403);
    assert.equal(
      (await fetch(base + "/mes/record", { headers, method: "POST" })).status,
      403,
    );
    assert.equal((await fetch(base + "/v1/dispatch", { headers })).status, 404);
    assert.equal(
      (await fetch(base + "/project.toml", { headers })).status,
      404,
    );
    assert.deepEqual(requests, []);
    assert.deepEqual(await (await record()).json(), { run, record: fixture });
    assert.deepEqual(requests, ["GET /v1/ebr"]);
    for (const invalid of [
      null,
      { training: false, events: [] },
      { training: true, events: "a".repeat(500001) },
    ]) {
      reply = invalid;
      assert.equal((await record()).status, 502);
    }
    reply = fixture;
    assert.deepEqual(await (await record()).json(), { run, record: fixture });
  } finally {
    if (child.exitCode === null) {
      const exit = once(child, "exit");
      child.kill();
      await exit;
    }
    server.close();
    await rm(workspace, { recursive: true, force: true });
  }
});
