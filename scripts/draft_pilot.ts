import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { randomUUID } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { promisify } from "node:util";
import { checkDraftBrowser } from "./check_draft_browser.ts";
import type { loopbackFixture } from "./loopback_fixture.ts";
import type { withRuntime } from "./runtime_browser.ts";

type Admin = Awaited<ReturnType<ReturnType<typeof loopbackFixture>["reader"]>>;

export async function runDraftPilot(fixture: Parameters<typeof withRuntime>[0], admin: Admin) {
  const { work, url, project } = fixture;
  const username = "draft-bot";
  const password = randomUUID();
  admin.send({ kind: "user.upsert", username, password, roles: ["DraftAuthor"] });
  assert.equal((await admin.next()).kind, "user.list");
  const cli = resolve(process.env.CARGO_TARGET_DIR ?? "target", "debug",
    process.platform === "win32" ? "owhmi.exe" : "owhmi");
  const file = join(work, "draft.json");
  async function run(action: string, ...args: string[]) {
    const credentials = action === "changes" ? {} : {
      OWHMI_GATEWAY: url, OWHMI_USER: username, OWHMI_PASSWORD: password,
    };
    const { stdout } = await promisify(execFile)(cli, ["project", action, ...args], {
      cwd: work, windowsHide: true, timeout: 20000,
      env: { SystemRoot: process.env.SystemRoot, ...credentials },
    });
    const report = JSON.parse(stdout);
    assert.equal(report.ok, true);
    return report;
  }
  let generation = 0;
  let version = 0;
  async function transition(action: "review" | "publish" | "rollback") {
    const request_id = randomUUID();
    admin.send({ kind: "project.revision", project_id: project, request_id, action, version, generation, views: null });
    const result = await admin.next();
    assert.equal(result.kind, "project.revision_result");
    assert.equal(result.request_id, request_id);
    assert(!result.error, result.error);
    const state = result.state;
    assert.equal(state.generation, generation + (action === "review" ? 0 : 1));
    assert.equal(state.version, version + (action === "review" ? 0 : 1));
    generation = state.generation;
    version = state.version;
    return state;
  }

  await checkDraftBrowser({
    ...fixture,
    async stage() {
      await run("pull", project, "--out", "draft.json");
      const draft = JSON.parse(readFileSync(file, "utf8"));
      assert.equal(draft.from_draft, false);
      assert.equal(draft.views[0].title, "Original screen");
      version = draft.version;
      draft.views[0].title = "Reviewed screen";
      writeFileSync(file, JSON.stringify(draft));
      const review = await run("changes", "draft.json");
      assert.equal(review.changes.length, 1);
      const args = ["draft.json", "--reviewed", review.review_id];
      const receipt = await run("submit", ...args);
      assert.equal(receipt.published, false);
      assert.equal(receipt.version, version);
      assert.equal(receipt.generation, 1);
      generation = receipt.generation;
      assert.equal((await run("reconcile", ...args)).status, "draft_matches");
      assert.deepEqual((await transition("review")).draft, draft.views);
    },
    async publish() { await transition("publish"); },
    async rollback() { await transition("rollback"); },
  });
  const index = new DatabaseSync(join(work, "projects", "_index.sqlite"), { readOnly: true, timeout: 5000 });
  try {
    const history = index.prepare(
      "SELECT actor, action, version, generation FROM view_journal_v1 WHERE project_id=? ORDER BY generation",
    ).all(project);
    assert.deepEqual(history.map(row => [row.actor, row.action, row.version, row.generation]), [
      [username, "Stage", version - 2, 1],
      ["admin", "Publish", version - 1, 2],
      ["admin", "Rollback", version, 3],
    ]);
  } finally {
    index.close();
  }
}
