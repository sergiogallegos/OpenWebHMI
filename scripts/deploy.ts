// Every mutation is a second invocation bound to the exact plan printed by the first.
import { strict as assert } from "node:assert";
import { createHash, randomUUID } from "node:crypto";
import { once } from "node:events";
import { readFileSync, statSync } from "node:fs";
import type {
  Application,
  RevisionAction,
  RevisionState,
} from "../packages/protocol-ts/src/index.ts";

async function run() {
  const [project_id, operation, ...args] = process.argv.slice(2);
  const usage =
    "node scripts/deploy.ts PROJECT review | stage FILE | publish | discard | rollback [--reviewed ID]";
  assert(
    project_id &&
      ["review", "stage", "publish", "discard", "rollback"].includes(operation),
    usage,
  );
  const action = operation as RevisionAction;
  const file = action === "stage" ? args.shift() : undefined;
  if (action === "stage")
    assert(
      file && statSync(file).size <= 1024 * 1024,
      "Expected an application file up to 1 MiB",
    );
  assert(
    args.length === 0 ||
      (action !== "review" &&
        args.length === 2 &&
        args[0] === "--reviewed" &&
        args[1]),
    usage,
  );
  const endpoint = new URL(process.env.OWHMI_GATEWAY ?? "");
  assert(
    !endpoint.username &&
      !endpoint.password &&
      !endpoint.search &&
      !endpoint.hash &&
      (endpoint.protocol === "wss:" ||
        (endpoint.protocol === "ws:" &&
          ["127.0.0.1", "[::1]"].includes(endpoint.hostname))),
    "Use WSS or numeric loopback WS without URL credentials",
  );
  const gateway = endpoint.href;
  const signal = AbortSignal.timeout(30000);
  async function request(body: object) {
    const socket = new WebSocket(endpoint);
    try {
      await once(socket, "open", { signal });
      const reply = once(socket, "message", { signal });
      socket.send(JSON.stringify(body));
      const message = JSON.parse((await reply)[0].data);
      if (message.kind === "error") throw Error(message.code);
      return message;
    } finally {
      socket.close();
    }
  }
  const username = process.env.OWHMI_USER;
  const password = process.env.OWHMI_PASSWORD;
  assert(
    username && password,
    "Set OWHMI_USER and OWHMI_PASSWORD for this process",
  );
  const login = await request({ kind: "auth.login", username, password });
  assert(login.session_token, "Login failed");
  endpoint.searchParams.set("token", login.session_token);

  async function deploy(
    action: RevisionAction,
    version = 0,
    generation = 0,
    application: Application | null = null,
  ): Promise<RevisionState<Application>> {
    const request_id = randomUUID();
    const result = await request({
      kind: "project.deploy",
      project_id,
      request_id,
      action,
      version,
      generation,
      application,
    });
    assert(
      result.kind === "project.deploy_result" &&
        result.project_id === project_id &&
        result.request_id === request_id,
      "Unmatched deployment response",
    );
    if (!result.state) throw Error(result.error ?? "No deployment state");
    return result.state;
  }
  async function load(version: number): Promise<Application> {
    const result = await request({ kind: "project.load", project_id });
    assert(
      result.kind === "project.snapshot" &&
        result.version === version &&
        result.project.id === project_id,
      "Project changed during review",
    );
    const { schema_version, tags, alarms, views, scripts } = result.project;
    assert(
      schema_version === 1 && scripts.length === 0,
      "Expected a script-free schema 1 project",
    );
    const application: Application = {
      project_id,
      schema_version,
      tags,
      alarms,
      views,
    };
    const [driver] = result.project.drivers;
    if (driver?.type === "modbus" && driver.config.monitor_only === true) {
      application.modbus_poll_ms = driver.config.poll_rate_ms;
    }
    return application;
  }
  const state = await deploy("review");
  const active = await load(state.version);
  const context = { gateway, username, project_id, action, state, active };
  if (action === "review") return context;
  let candidate: Application | null = null;
  if (file) {
    candidate = JSON.parse(readFileSync(file, "utf8"));
    assert(
      candidate?.project_id === project_id && candidate?.schema_version === 1,
      "Wrong project or schema",
    );
    assert.deepEqual(
      await deploy("review", state.version, state.generation, candidate),
      state,
    );
  }
  if (action === "publish" || action === "discard")
    assert(state.draft, "No draft");
  if (action === "rollback")
    assert(
      state.previous && !state.draft,
      "Expected a previous application and no draft",
    );
  const plan = { ...context, candidate };
  const review_id = createHash("sha256")
    .update(JSON.stringify(plan))
    .digest("base64url");
  if (!args.length) return { ...plan, review_id, applied: false };
  assert(args[1] === review_id, "Plan changed. Review again before applying.");
  const result = await deploy(
    action,
    state.version,
    state.generation,
    candidate,
  );
  const activate = action === "publish" || action === "rollback";
  assert.equal(result.generation, state.generation + 1);
  assert.equal(result.version, state.version + Number(activate));
  assert.deepEqual(result.draft, candidate);
  assert.deepEqual(result.previous, activate ? active : state.previous);
  const verified = await load(result.version);
  assert.deepEqual(
    verified,
    action === "publish"
      ? state.draft
      : action === "rollback"
        ? state.previous
        : active,
  );
  return {
    gateway,
    project_id,
    action,
    review_id,
    applied: true,
    version: result.version,
    generation: result.generation,
  };
}

try {
  console.log(JSON.stringify(await run()));
} catch (error) {
  console.error(
    JSON.stringify({
      ok: false,
      error: error instanceof Error ? error.message : "Deployment failed",
      recovery: "Review the current state before retrying.",
    }),
  );
  process.exitCode = 1;
}
