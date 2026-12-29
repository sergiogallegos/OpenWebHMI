import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
import { Line } from "../apps/runtime-web/src/arroyo/model.ts";

for (let index = 0; index < 5; index++) {
  const line = new Line(index);
  const scenario = "S0" + index;
  const rows = execFileSync(
    process.env.OPENWEBHMI_PYTHON ?? "python3",
    ["examples/projects/arroyo-link/arroyo_replay.py", scenario],
    { encoding: "utf8" },
  )
    .trim()
    .split(/\r?\n/);
  assert.equal(rows.length, 121);
  for (const row of rows) {
    const actual = {
      ...line.values,
      scenario,
      t: line.t,
      quality: line.quality("RCV"),
      fresh_for_balance: line.eligible,
    };
    for (const [key, expected] of Object.entries(JSON.parse(row))) {
      const value = actual[key as keyof typeof actual];
      const description = [
        scenario,
        line.t,
        key,
        "expected",
        expected,
        "observed",
        value,
      ].join(" ");
      if (typeof expected === "number" && typeof value === "number")
        assert.ok(Math.abs(value - expected) < 0.005, description);
      else assert.equal(value, expected, description);
    }
    line.advance();
  }
  console.log(scenario, "121 frames matched");
}
