/** Render a validated machine through Designer's offline project importer. */
import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { withDesigner } from "./headless_designer.ts";

const root = join(import.meta.dirname, "..");
const cli = join(
  root,
  "target/debug",
  process.platform === "win32" ? "owhmi.exe" : "owhmi",
);
const [project, output, option, revision] = process.argv.slice(2);
const sizes = [
  [1366, 768],
  [1024, 768],
];
const captures: object[] = [];
const issues: object[] = [];
const checks: string[] = [];
const feedback: { state: string; values: Record<string, string> }[] = [];
const labels = {
  motor: ["Stopped", "Running"],
  vfd: ["Stopped", "Running"],
  cylinder: ["Retracted", "Extended"],
  valve: ["Closed", "Open"],
  sensor: ["Clear", "Detected"],
  camera: ["Offline", "Online"],
};
interface Signal {
  path: string;
  station: string;
  kind: keyof typeof labels;
}
const digest = (bytes: Buffer) =>
  createHash("sha256").update(bytes).digest("hex");

function snapshot() {
  const result = spawnSync(cli, ["project", "preview", project], {
    encoding: "utf8",
    windowsHide: true,
  });
  if (result.error) throw result.error;
  const data = JSON.parse(result.stdout);
  if (result.status !== 0) throw data;
  if (data.revision !== revision)
    throw { code: "revision_mismatch", actual_revision: data.revision };
  if (!data.simulation || data.view?.root?.kind !== "MachineLayout") {
    throw {
      code: "template",
      message: "Expected a generated machine. Use pump_station.py for pumps.",
    };
  }
  return data;
}

async function render(preview: ReturnType<typeof snapshot>) {
  let browser = "";
  await withDesigner(async ({ call, evaluate, version }) => {
    browser = version;
    const imported = await evaluate<string>(`new Promise((resolve, reject) => {
        const input = document.querySelector('.agent-preview input[type=file]');
        if (!input) return reject(Error("Missing Designer file input"));
        const observer = new MutationObserver(() => {
          const error = document.querySelector('.agent-preview [role=alert]');
          if (error) return reject(Error(error.textContent));
          if (document.querySelector('.machine-frame')) {
            observer.disconnect();
            resolve(document.querySelector('.agent-preview code').title);
          }
        });
        observer.observe(document.body, {childList:true,subtree:true});
        const files = new DataTransfer();
        files.items.add(new File([${JSON.stringify(JSON.stringify(preview))}], "preview.json", {type:"application/json"}));
        input.files = files.files;
        input.dispatchEvent(new Event("change",{bubbles:true}));
      })`);
    assert.equal(imported, revision);
    const pages: string[] = preview.view.root.props.pages;
    const settle = () =>
      evaluate(`document.fonts.ready.then(() => new Promise(resolve =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve(true)))))`);
    async function select(index: number) {
      await evaluate(
        `document.querySelectorAll('.machine-frame nav button')[${index}].click()`,
      );
      await settle();
      assert.equal(
        await evaluate(
          "document.querySelector('.machine-content').getAttribute('aria-label')",
        ),
        pages[index],
      );
    }
    async function verifyFeedback(
      state: "first_cycle" | "second_cycle" | "stopped" | "fault" | "recovered",
    ) {
      const signals: Signal[] = preview.signals;
      const stations = [...new Set(signals.map((signal) => signal.station))];
      const values: Record<string, string> = {};
      for (const [index, station] of stations.entries()) {
        await select(index + 1);
        const badges = await evaluate<
          string[]
        >(`[...document.querySelectorAll('.machine-content .ow-device > .ow-badge')]
            .map(node => node.textContent.trim())`);
        const devices = signals.filter((signal) => signal.station === station);
        assert.equal(badges.length, devices.length, station);
        for (const [position, { path, kind }] of devices.entries()) {
          const active =
            kind === "camera"
              ? state !== "fault"
              : state === "first_cycle" ||
                (state === "second_cycle" && (kind === "motor" || kind === "vfd"));
          values[path] = badges[position];
          assert.equal(
            values[path],
            labels[kind][Number(active)],
            state + " " + path,
          );
          if (kind === "vfd") {
            const frequency = await evaluate<string>(
              `document.querySelectorAll(".machine-content .ow-device")[${position}].querySelector("output")?.textContent`,
            );
            assert.equal(frequency, active ? "30 Hz" : "0 Hz", state + " " + path);
            values["cell/" + path.slice("cell/device/".length) + "/hz"] = frequency;
          }
        }
      }
      feedback.push({ state, values });
      await select(0);
    }
    async function capture(
      index: number,
      state: string,
      width: number,
      height: number,
    ) {
      await select(index);
      const page = pages[index];
      const file = width + "-" + state + "-" + index + ".png";
      const overflow = await evaluate<object[]>(`(() => {
          const nodes = document.querySelectorAll('.machine-frame :is(header,h1,h2,nav button,.ow-device,.ow-device span,.ow-device output,.ow-faceplate[open] button,.heading,.commands button,.ow-kpi,.strip)');
          const issues = Array.from(nodes).filter(node => node.clientWidth &&
            (node.scrollWidth > node.clientWidth + 1 || node.scrollHeight > node.clientHeight + 1))
            .map(node => ({kind:"overflow", element:node.tagName, text:node.textContent.trim().slice(0,128),
              available:[node.clientWidth,node.clientHeight], required:[node.scrollWidth,node.scrollHeight]}));
          const luminance = css => {
            if (!css.startsWith('rgb(')) throw Error('Expected opaque device colors: ' + css);
            const [r,g,b] = css.match(/[0-9]+/g).map(value => value / 255)
              .map(v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
            return 0.2126*r + 0.7152*g + 0.0722*b;
          };
          for (const label of document.querySelectorAll('.machine-content .ow-device > span')) {
            const ink = getComputedStyle(label).color;
            const surface = getComputedStyle(label.parentElement).backgroundColor;
            const [dark,light] = [luminance(ink),luminance(surface)].sort((a,b) => a-b);
            const ratio = (light + 0.05) / (dark + 0.05);
            if (ratio < 4.5) issues.push({kind:'contrast',text:label.textContent,ink,surface,ratio});
          }
          const regions = [...document.querySelectorAll('.machine-frame > :is(header, nav, .machine-content, .commands, .strip)')];
          const nav = document.querySelector('.machine-frame nav');
          if (nav.scrollWidth > nav.clientWidth + 1) {
            const widest = [...nav.querySelectorAll("button")].sort((a,b) => b.scrollWidth-a.scrollWidth)[0];
            issues.push({kind:"navigation_overflow",text:widest.textContent,
              available:nav.clientWidth, required:nav.scrollWidth});
          }
          for (const [index, node] of regions.entries()) {
            const a = node.getBoundingClientRect();
            for (const other of regions.slice(index+1)) {
              const b = other.getBoundingClientRect();
              if (Math.min(a.right,b.right) > Math.max(a.left,b.left)+1 &&
                  Math.min(a.bottom,b.bottom) > Math.max(a.top,b.top)+1)
                issues.push({kind:"overlap", elements:[node.className||node.tagName, other.className||other.tagName]});
            }
          }
          return issues;
        })()`);
      for (const issue of overflow) issues.push({ file, page, ...issue });
      const image = await call<{ data: string }>("Page.captureScreenshot", {
        format: "png",
        captureBeyondViewport: true,
      });
      const bytes = Buffer.from(image.data, "base64");
      writeFileSync(join(output, file), bytes, { flag: "wx" });
      captures.push({
        file,
        page,
        state,
        width,
        height,
        sha256: digest(bytes),
      });
    }
    async function press(label: string, expected: string) {
      await evaluate(`(() => {
          const button = [...document.querySelectorAll('.commands button, .agent-preview > .mw-top button')]
            .find(node => (node.getAttribute("aria-label") || node.textContent.trim()) === ${JSON.stringify(label)});
          if (!button || button.disabled) throw Error("Unavailable simulation action: ${label}");
          button.click();
        })()`);
      await settle();
      assert.equal(
        await evaluate("document.querySelector('.heading .pill').textContent"),
        expected,
        label,
      );
      checks.push(label);
    }
    async function verifyDrives(width: number, height: number) {
      const signals: Signal[] = preview.signals;
      const stations = [...new Set(signals.map(signal => signal.station))];
      for (const [index, station] of stations.entries()) {
        const devices = signals.filter(signal => signal.station === station);
        if (!devices.some(device => device.kind === "vfd")) continue;
        await select(index + 1);
        const cards = 'document.querySelectorAll(".machine-content .ow-device")';
        if (!preview.view.root.children[index + 2].children[0].props.simulationTag) continue;
        await press("Manual", "Stopped");
        for (const [position, drive] of devices.entries()) {
          if (drive.kind !== "vfd") continue;
          const card = `${cards}[${position}]`;
          await evaluate(`${card}.click()`);
          await settle();
          for (const [label, hz] of [
            ["Run drive", 30], ["High speed", 60], ["Low speed", 30], ["Stop drive", 0],
          ] as const) {
            const button = `${card}.parentElement.querySelector('button[aria-label="${label}"]')`;
            assert.equal(await evaluate(`${button}?.disabled`), false, drive.path + " " + label);
            await evaluate(`${button}.click()`);
            await settle();
            const frequencies = await evaluate<string[]>(
              `[...${cards}].flatMap(node => [...node.querySelectorAll('output')].map(output => output.textContent))`,
            );
            assert.deepEqual(frequencies, devices.flatMap((device, slot) =>
              device.kind === "vfd" ? [(slot === position ? hz : 0) + " Hz"] : []),
              drive.path + " " + label);
            checks.push(drive.path + " " + label + " " + hz + " Hz");
            if (hz === 60) await capture(index + 1, "high-" + position, width, height);
          }
          await evaluate(`${card}.click()`);
        }
        await press("Auto", "Stopped");
        await select(0);
      }
    }
    for (const [width, height] of sizes) {
      await call("Emulation.setDeviceMetricsOverride", {
        width,
        height,
        deviceScaleFactor: 1,
        mobile: false,
      });
      if (!checks.length) {
        await press("Start", "Running");
        await press("Advance one cycle", "Running");
        assert.equal(
          await evaluate(
            `document.querySelector('[aria-label="Completed cycles"]').textContent`,
          ),
          "1",
        );
        await verifyFeedback("first_cycle");
        await press("Advance one cycle", "Running");
        assert.equal(
          await evaluate(
            `document.querySelector('[aria-label="Completed cycles"]').textContent`,
          ),
          "2",
        );
        await verifyFeedback("second_cycle");
        await press("Stop", "Stopped");
        await verifyFeedback("stopped");
      }
      for (const index of pages.keys())
        await capture(index, "stopped", width, height);
      await press("Start", "Running");
      await press("Simulate fault", "Fault");
      assert.equal(
        await evaluate(
          `document.querySelector('.commands button[aria-label="Start"]')?.disabled`,
        ),
        true,
      );
      await capture(0, "fault", width, height);
      if (width === sizes[0][0]) await verifyFeedback("fault");
      await press("Clear fault", "Stopped");
      if (width === sizes[0][0]) await verifyFeedback("recovered");
      await verifyDrives(width, height);
    }
  });
  return browser;
}

let created = false;
let result;
try {
  if (
    process.argv.length !== 6 ||
    option !== "--revision" ||
    !revision ||
    !project ||
    !output
  ) {
    throw {
      code: "usage",
      message: "node scripts/check_machine.ts PROJECT NEW_OUTPUT --revision ID",
    };
  }
  const preview = snapshot();
  try {
    const path = relative(
      realpathSync(project),
      realpathSync(dirname(resolve(output))),
    );
    if (!isAbsolute(path) && path !== ".." && !path.startsWith(".." + sep))
      throw Error("Choose a directory outside the project");
    mkdirSync(output);
    created = true;
  } catch (error) {
    throw { code: "destination", message: String(error) };
  }
  const browser = await render(preview);
  snapshot();
  result = {
    schema_version: 1,
    simulation: true,
    revision,
    browser,
    checks,
    feedback,
    captures,
    issues,
    outcome: issues.length ? "failed" : "passed",
  };
  if (issues.length) process.exitCode = 1;
} catch (error) {
  result = {
    schema_version: 1,
    simulation: true,
    revision,
    checks,
    feedback,
    captures,
    issues,
    outcome: "failed",
    ...(error instanceof Error
      ? { code: "render", message: error.message }
      : (error as object)),
  };
  process.exitCode = 2;
}
if (created)
  writeFileSync(
    join(output, "evidence.json"),
    JSON.stringify(result, null, 2) + "\n",
    { flag: "wx" },
  );
console.log(JSON.stringify(result));
