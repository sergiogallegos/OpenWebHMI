/** Exercise a genuine source defect, correction and stale evidence refusal in Designer. */
import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  cpSync,
  existsSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { watchPreview } from "./watch_machine.ts";
import { withDesigner } from "./headless_designer.ts";

const root = join(import.meta.dirname, "..");
const work = mkdtempSync(join(root, "target/machine-visuals-"));
const cli = join(
  root,
  "target/debug",
  process.platform === "win32" ? "owhmi.exe" : "owhmi",
);
function run(command: string, args: string[], expected: number) {
  const result = spawnSync(command, args, {
    encoding: "utf8",
    windowsHide: true,
  });
  assert.equal(
    result.status,
    expected,
    result.stderr + result.stdout.slice(-1000),
  );
  return JSON.parse(result.stdout);
}
function check(
  project: string,
  revision: string,
  name: string,
  expected: number,
) {
  return run(
    process.execPath,
    [
      join(root, "scripts/check_machine.ts"),
      project,
      join(work, name),
      "--revision",
      revision,
    ],
    expected,
  );
}
const spec = JSON.parse(
  readFileSync(join(root, "examples/authoring/assembly.json"), "utf8"),
);
const project = join(work, "original");
const input = join(work, "source.json");
spec.stations[0].label = "W".repeat(48);
spec.mode = "dark";
writeFileSync(input, JSON.stringify(spec));
const original = run(cli, ["project", "init", project, "--spec", input], 0);
const live = watchPreview(["--spec", input], work);
const snapshot = (file: string) => JSON.parse(readFileSync(file, "utf8"));
assert(live.refresh());
assert.equal(snapshot(live.file).revision, original.revision);
assert(!live.refresh());
writeFileSync(input, "<<<<<<< HEAD");
assert(live.refresh());
assert.equal(snapshot(live.file).ok, false);
writeFileSync(input, JSON.stringify(spec));
assert(live.refresh());
assert.equal(snapshot(live.file).revision, original.revision);
const failed = check(project, original.revision, "before", 1);
assert.equal(failed.outcome, "failed");
assert(
  failed.issues.some(
    (issue: { text: string }) => issue.text === spec.stations[0].label,
  ),
);
const patch = join(work, "patch.json");
writeFileSync(
  patch,
  JSON.stringify({
    schema_version: 1,
    operations: [{ op: "rename", id: "load", label: "Loading" }],
  }),
);
const corrected = join(work, "corrected");
const change = run(
  cli,
  ["project", "edit", project, "--patch", patch, "--out", corrected],
  0,
);
assert.notEqual(original.revision, change.candidate_revision);
assert.equal(
  check(corrected, original.revision, "stale", 2).code,
  "revision_mismatch",
);
assert(!existsSync(join(work, "stale")));
const passed = check(corrected, change.candidate_revision, "after", 0);
assert.equal(passed.revision, change.candidate_revision);
assert.equal(passed.outcome, "passed");
assert.deepEqual(passed.issues, []);
assert.deepEqual(
  JSON.parse(readFileSync(join(work, "after/evidence.json"), "utf8")),
  passed,
);
assert.equal(passed.captures.length, 16);
assert.deepEqual(
  passed.feedback.map((item: { state: string }) => item.state),
  ["first_cycle", "second_cycle", "stopped", "fault", "recovered"],
);
assert.equal(passed.feedback[0].values["cell/device/clamp"], "Extended");
assert.equal(passed.feedback[1].values["cell/device/clamp"], "Retracted");
assert.equal(passed.feedback[3].values["cell/device/vision"], "Offline");
assert.equal(passed.feedback[4].values["cell/device/vision"], "Online");
for (const capture of passed.captures) {
  const bytes = readFileSync(join(work, "after", capture.file));
  assert.equal(
    createHash("sha256").update(bytes).digest("hex"),
    capture.sha256,
  );
  assert.equal(bytes.readUInt32BE(16), capture.width);
}
assert.equal(check(corrected, passed.revision, "after", 2).code, "destination");
const damaged = join(work, "damaged");
cpSync(corrected, damaged, { recursive: true });
const directory = watchPreview([damaged], work);
assert(directory.refresh());
assert.equal(snapshot(directory.file).revision, passed.revision);
const view = join(damaged, "views/machine.json");
const moved = join(work, "moved.json");
renameSync(view, moved);
assert(directory.refresh());
assert.equal(snapshot(directory.file).ok, false);
renameSync(moved, view);
assert(directory.refresh());
assert.equal(snapshot(directory.file).revision, passed.revision);
writeFileSync(join(damaged, "views/machine.json"), "{}");
assert(directory.refresh());
assert.equal(snapshot(directory.file).code, "drift");
await withDesigner(async ({ call, evaluate }) => {
  // Chrome's native picker requires a person. Feed it the same disk file via CDP.
  await evaluate(`(() => {
    const input = document.createElement("input");
    input.type = "file";
    input.id = "selected";
    input.hidden = true;
    document.body.append(input);
    window.showOpenFilePicker = async () => [{getFile: async () => input.files[0]}];
  })()`);
  const { root } = await call<{ root: { nodeId: number } }>("DOM.getDocument");
  const { nodeId } = await call<{ nodeId: number }>("DOM.querySelector", {
    nodeId: root.nodeId,
    selector: "#selected",
  });
  async function update(button: string, revision: string, invalid = false) {
    await call("DOM.setFileInputFiles", { nodeId, files: [live.file] });
    const observed = await evaluate<string>(`new Promise((resolve,reject)=>{
      const observer = new MutationObserver(()=>{
        const error = document.querySelector(".agent-preview [role=alert]");
        const code = document.querySelector(".agent-preview code");
        if (Boolean(error) !== ${invalid} || !code || !document.querySelector(".machine-frame")) return;
        observer.disconnect();
        resolve(code.title);
      });
      observer.observe(document.body,{subtree:true,childList:true,attributes:true,characterData:true});
      const control = [...document.querySelectorAll("button")].find(item=>item.textContent===${JSON.stringify(button)});
      if (!control) return reject(Error("Missing follow control"));
      control.click();
    })`);
    assert.equal(observed, revision);
  }
  await update("Follow file", original.revision);
  writeFileSync(input, "<<<<<<< HEAD");
  assert(live.refresh());
  await update("Check now", original.revision, true);
  writeFileSync(input, readFileSync(join(corrected, "machine.spec.json")));
  assert(live.refresh());
  await update("Check now", passed.revision);
});
assert.equal(check(damaged, passed.revision, "drift", 2).code, "drift");
assert(!existsSync(join(work, "drift")));
const drives = join(work, "drives");
const generated = run(cli, [
  "project", "init", drives, "--spec", join(root, "examples/authoring/drives.json"),
], 0);
const verified = check(drives, generated.revision, "drives-rendered", 0);
for (const id of ["feed", "discharge"]) {
  const path = "cell/" + id + "/hz";
  assert.deepEqual(
    verified.feedback.map((item: { values: Record<string, string> }) => item.values[path]),
    ["30 Hz", "30 Hz", "0 Hz", "0 Hz", "0 Hz"],
  );
  for (const action of ["Run drive 30 Hz", "High speed 60 Hz", "Low speed 30 Hz", "Stop drive 0 Hz"]) {
    assert.equal(verified.checks.filter((entry: string) => entry === "cell/device/" + id + " " + action).length, 2);
  }
}
console.log(
  JSON.stringify({
    work,
    revision: passed.revision,
    screenshots: passed.captures.length,
    driveScreenshots: verified.captures.length,
  }),
);
