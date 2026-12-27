// Driven by test_python_env.py against its temporary simulator and release.
import { strict as assert } from "node:assert";
import { execFileSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdirSync, readFileSync } from "node:fs";
import { watch } from "node:fs/promises";
import { createInterface } from "node:readline";
import { createRequire } from "node:module";
import { join, resolve, relative } from "node:path";
import { gatewaySession } from "./gateway_session.ts";
import { withChrome } from "./headless_chrome.ts";

const work = process.argv[2];
const database = process.argv[3] === "--database";
assert(
  work &&
    readFileSync(join(work, "station/project.toml"), "utf8").includes(
      database ? "[database]" : "[report]",
    ),
);
assert.match(process.env.OWHMI_GATEWAY ?? "", /^ws:\/\/127\.0\.0\.1:\d+$/);
// Keep login cost outside the worker measurements. Each command still uses
// the same authenticated WebSocket request path as the CLI.
if (process.argv[3] === "--capacity") {
  const { request } = await gatewaySession();
  for await (const line of createInterface({ input: process.stdin })) {
    const { job_id, command } = JSON.parse(line);
    const reply = await request({
      kind: "report.request",
      request_id: randomUUID(),
      project_id: "station",
      job_id: job_id ?? undefined,
      command,
    });
    console.log(JSON.stringify(reply));
  }
  process.exit(0);
}
const reviewed = process.argv[3];
if (!database) assert.match(reviewed, /^[a-f0-9]{64}$/);
const base = join(work, "store", "station");
function live(...args: string[]) {
  return JSON.parse(
    execFileSync(
      process.env.OPENWEBHMI_PYTHON ?? "python3",
      ["-I", "scripts/python_env.py", "live", base, ...args],
      { encoding: "utf8", timeout: 55000 },
    ),
  );
}
const { gateway, username, request } = await gatewaySession();
const password = process.env.OWHMI_PASSWORD;
const report = {
  kind: "report.request",
  request_id: randomUUID(),
  project_id: "station",
  command: { action: "list" },
};
if (!database) {
  const id = (await request(report)).report.jobs[0].id;
  const listing = { ...report, command: { action: "job_list" } };
  const jobs = (await request(listing)).report;
  assert.deepEqual(
    jobs.catalog.map((item: { id: string }) => item.id),
    ["default", "batch", "quality"],
  );
  const valid = {
    minutes: 2.5,
    batch_id: "A1",
    unit: "L",
    include_quality: false,
  };
  for (const parameters of [
    undefined,
    {},
    { ...valid, extra: true },
    { ...valid, minutes: true },
    { ...valid, minutes: 61 },
    { ...valid, unit: "kg" },
    { ...valid, batch_id: " " },
    { ...valid, include_quality: 1 },
  ]) {
    const invalid = await request({
      ...report,
      job_id: "batch",
      command: { action: "job_start", revision: jobs.revision, parameters },
    });
    assert.equal(invalid.error, "Invalid job parameters");
  }
  assert.equal(
    (await request({ ...listing, job_id: "batch" })).report.jobs.length,
    1,
  );
  const jobId = jobs.jobs[0].id;
  assert.equal(jobs.jobs[0].result, "Hourly equivalent 74040 L/h");
  const stale = await request({
    ...report,
    command: { action: "job_start", revision: "stale" },
  });
  assert.match(stale.error, /Release changed/);
  for (const role of ["Viewer", "Operator"]) {
    const account = role.toLowerCase() + randomUUID().slice(0, 8);
    const secret = randomUUID();
    assert.equal(
      (
        await request({
          kind: "user.upsert",
          username: account,
          password: secret,
          roles: [role],
        })
      ).kind,
      "user.list",
    );
    process.env.OWHMI_USER = account;
    process.env.OWHMI_PASSWORD = secret;
    const user = await gatewaySession();
    const result = await user.request(report);
    const history = await user.request({
      ...report,
      command: { action: "job_history", query: jobId },
    });
    if (role === "Viewer") assert.equal(history.error, "Job access denied");
    else assert.deepEqual(history.report.jobs, []);
    const privateRuns = await user.request(listing);
    for (const command of [
      { action: "job_list" },
      { action: "job_history", query: "" },
      { action: "job_start", revision: jobs.revision },
      { action: "job_cancel", id: jobId },
    ]) {
      const denied = await user.request({
        ...report,
        job_id: "quality",
        command,
      });
      assert.equal(denied.error, "Job access denied");
      assert.equal(denied.report, null);
    }
    const attempt = await user.request({
      ...report,
      command: { action: "job_start", revision: jobs.revision },
    });
    if (role === "Viewer") {
      assert.equal(privateRuns.error, "Job access denied");
      assert.equal(attempt.error, "Job access denied");
    } else {
      assert.deepEqual(privateRuns.report.catalog, [
        { id: "default", name: "Check flow" },
      ]);
      assert.equal(privateRuns.report.resources, undefined);
      assert.deepEqual(privateRuns.report.jobs, []);
      assert.equal(attempt.report.jobs.length, 1);
      assert.notEqual(attempt.report.jobs[0].id, jobId);
    }
    assert.equal(
      (
        await user.request({
          ...report,
          command: { action: "job_cancel", id: jobId },
        })
      ).report,
      null,
    );
    if (role === "Viewer") {
      assert.equal(result.error, "Report access denied");
      assert.equal(
        (await user.request({ ...report, command: { action: "start" } })).error,
        "Report access denied",
      );
    } else assert.deepEqual(result.report.jobs, []);
    for (const command of [
      { action: "download", id, format: "pdf" },
      { action: "cancel", id },
    ]) {
      assert.equal((await user.request({ ...report, command })).report, null);
    }
  }
}
for (const app of database ? ["designer"] : ["runtime-web", "designer"]) {
  const root = resolve("apps", app);
  const vite = createRequire(join(root, "package.json"))("vite");
  const config = {
    root,
    logLevel: "error",
    build: { outDir: relative(root, join(work, app)) },
    define: { "import.meta.env.VITE_GATEWAY_URL": JSON.stringify(gateway) },
  };
  const previousDirectory = process.cwd();
  process.chdir(root);
  try {
    await vite.build(config);
  } finally {
    process.chdir(previousDirectory);
  }
  const server = await vite.preview({
    ...config,
    preview: { host: "127.0.0.1", port: 0, strictPort: true, open: false },
  });
  try {
    await withChrome(async ({ call, receive, evaluate }) => {
      const downloadPath = join(work, app + "-downloads");
      mkdirSync(downloadPath);
      await call("Browser.setDownloadBehavior", {
        behavior: "allow",
        downloadPath,
      });
      const loaded = receive(
        (message) => message.method === "Page.loadEventFired",
      );
      await call("Page.navigate", {
        url:
          "http://127.0.0.1:" +
          server.httpServer.address().port +
          "/?project=station&view=home",
      });
      await loaded;
      console.log(app, "loaded");
      const until = (condition: string) =>
        evaluate(`new Promise(resolve=>{
 const check=()=>{if(${condition}){observer.disconnect();resolve(true)}};
 const observer=new MutationObserver(check);
 observer.observe(document.body,{subtree:true,childList:true,attributes:true,characterData:true});check()})`);
      await until("document.querySelector('form input')");
      const fields =
        app === "designer"
          ? [gateway, "station", username, password]
          : [username, password];
      await evaluate(`(()=>{
 window.button=label=>[...document.querySelectorAll('button')].find(button=>button.textContent===label&&!button.disabled);
 const inputs=document.querySelectorAll('form input');
 ${JSON.stringify(fields)}.forEach((value,index)=>{
 Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(inputs[index],value);
 inputs[index].dispatchEvent(new Event('input',{bubbles:true}));
 });
 document.querySelector("form button").click();
 })()`);
      await until("button('Reports')");
      console.log(app, "logged in");
      if (database) {
        await evaluate("button('Scripts').click()");
        await until(
          "document.querySelector('[aria-label=\"Database grants\"]')",
        );
        assert.equal(
          await evaluate(
            "document.querySelector('details[aria-label=\"Database grants\"] div').textContent",
          ),
          "production · read + insert · batches (batch_id, flow_lpm, sample_ms)",
        );
        console.log("Verified Designer grants from managed project.toml");
        return;
      }
      await evaluate("button('Jobs').click()");
      await until("button('Run job')");
      assert.match(
        await evaluate<string>(
          "document.querySelector('dialog[open] section[aria-label]')?.textContent",
        ),
        /0\/4 workers busy · 0 queued · 0 rejected/,
      );
      const selectJob = async (id: string) => {
        await evaluate(`(()=>{
          const select = document.querySelector('select[aria-label="Application job"]');
          select.value=${JSON.stringify(id)};
          select.dispatchEvent(new Event("change",{bubbles:true}));
        })()`);
        await until(
          `button('Run job') && document.querySelector('select[aria-label="Application job"]')?.value===${JSON.stringify(id)}`,
        );
      };
      await selectJob("quality");
      const runs = "document.querySelectorAll('dialog[open] code').length";
      const qualityCount = await evaluate<number>(runs);
      await evaluate("button('Run job').click()");
      await until(runs + " > " + qualityCount);
      await until(
        "document.querySelector('dialog[open] strong')?.textContent==='complete'",
      );
      assert.equal(
        await evaluate(
          "document.querySelector('dialog[open] output')?.textContent",
        ),
        "Flow quality good",
      );
      await selectJob("batch");
      const batchCount = await evaluate<number>(runs);
      assert.equal(
        await evaluate("button('Run job').form.checkValidity()"),
        false,
      );
      await evaluate(
        "(()=>{const form=button('Run job').form;form.elements.input_minutes.value='2.5';form.elements.input_batch_id.value='UI';form.elements.input_unit.value='m3';form.elements.input_include_quality.checked=true;button('Run job').click()})()",
      );
      await until(runs + " > " + batchCount);
      await until(
        "document.querySelector('dialog[open] strong')?.textContent==='complete'",
      );
      assert.equal(
        await evaluate(
          "document.querySelector('dialog[open] output')?.textContent",
        ),
        "UI: 3.085 m3 (good)",
      );
      console.log(app, "typed batch form verified");
      await selectJob("default");
      console.log(app, "named job selection and results verified");
      const before = await evaluate<number>(runs);
      await evaluate("button('Run job').click()");
      await until(runs + " > " + before);
      await until(
        "document.querySelector('dialog[open] strong')?.textContent==='complete'",
      );
      assert.equal(
        await evaluate(
          "document.querySelector('dialog[open] output')?.textContent",
        ),
        "Hourly equivalent 74040 L/h",
      );
      assert.equal(
        await evaluate(
          "document.querySelector('dialog[open] progress')?.value",
        ),
        100,
      );
      await evaluate("button('History').click()");
      await until(
        "document.querySelector('dialog[open] input[type=search]') && button('Search')",
      );
      await until(
        "document.querySelector('dialog[open] output')?.textContent==='Hourly equivalent 74040 L/h'",
      );
      await evaluate(`(()=>{
        const search = document.querySelector('dialog[open] input[type=search]');
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(search, "missing diagnostic");
        search.dispatchEvent(new Event("input", {bubbles:true}));
      })()`);
      await evaluate("button('Search').click()");
      await until(
        "document.querySelector('dialog[open]').textContent.includes('No matching runs')",
      );
      console.log(
        app,
        "automatic progress and private history search verified",
      );
      await evaluate("button('Close').click()");
      console.log(app, "application result and progress match CLI");
      await evaluate("button('Reports').click()");
      await until(
        "button('Run report') || document.querySelector('dialog[open] [role=alert]')",
      );
      assert.equal(
        await evaluate(
          "document.querySelector('dialog[open] [role=alert]')?.textContent??''",
        ),
        "",
      );
      console.log(app, "connected");
      const previous = await evaluate<number>(
        "document.querySelectorAll('dialog[open] code').length",
      );
      await evaluate("button('Run report').click()");
      await until(
        `document.querySelectorAll('dialog[open] code').length > ${previous}`,
      );
      const status =
        "document.querySelector('dialog[open] strong').textContent";
      for (
        let attempt = 0;
        attempt < 100 && (await evaluate<string>(status)) !== "complete";
        attempt++
      ) {
        await until("button('Refresh')");
        await evaluate("button('Refresh').click()");
        await until("button('Refresh')");
      }
      assert.equal(await evaluate<string>(status), "complete");
      assert.match(
        await evaluate<string>(
          "document.querySelector('dialog[open] pre').textContent",
        ),
        /measurement accepted/,
      );
      for (const extension of ["csv", "pdf"]) {
        const events = watch(downloadPath, {
          signal: AbortSignal.timeout(10000),
        });
        const next = events.next();
        await evaluate(`button('${extension.toUpperCase()}').click()`);
        let event = await next;
        while (!event.value?.filename?.endsWith("." + extension))
          event = await events.next();
        await events.return?.();
        assert.deepEqual(
          readFileSync(join(downloadPath, event.value.filename)),
          readFileSync(join(work, "flow." + extension)),
        );
        await until("button('Refresh')");
      }
      console.log(app, "CSV and PDF downloads match CLI");
      const original = live("status");
      let selection = original;
      for (const [operation, target, title] of [
        ["publish", reviewed, "Flow candidate"],
        ["rollback", original.active, "Flow summary"],
      ]) {
        selection = live(
          operation,
          "--active",
          selection.active,
          "--generation",
          String(selection.generation),
          "--reviewed",
          target,
        );
        assert.equal(selection.active, target);
        await evaluate("button('Refresh').click()");
        await until(
          `document.querySelector("dialog[open] h2")?.textContent===${JSON.stringify(title)}`,
        );
        await until("button('Refresh')");
        assert.equal(
          await evaluate(
            "document.querySelectorAll('dialog[open] code').length",
          ),
          0,
        );
      }
      console.log(app, "open dialog followed publication and rollback");
    });
  } finally {
    await server.close();
  }
}
