import { strict as assert } from "node:assert";
import { randomUUID } from "node:crypto";
import { writeFileSync } from "node:fs";
import type {
  JobInputs,
  ReportCommand,
} from "../packages/protocol-ts/src/index.ts";
import { gatewaySession } from "./gateway_session.ts";

async function run() {
  const [project_id, action, ...args] = process.argv.slice(2);
  const usage =
    "node scripts/reports.ts PROJECT list | start | cancel ID | download ID csv|pdf OUTPUT | job-list | job-history [QUERY] | job-start REVISION [--parameters JSON] | job-cancel ID  (job commands accept a final --job ID)";
  assert(project_id, usage);
  let job_id: string | undefined;
  if (args.at(-2) === "--job") {
    job_id = args.pop();
    args.pop();
    assert(
      action?.startsWith("job-") &&
        job_id &&
        /^[a-z][a-z0-9_]{0,31}$/.test(job_id),
      usage,
    );
  }
  const [id, format, output] = args;
  let command: ReportCommand;
  if (action === "job-list" && !args.length) command = { action: "job_list" };
  else if (action === "job-history" && args.length <= 1)
    command = { action: "job_history", query: id ?? "" };
  else if (action === "job-start" && id) {
    assert(
      args.length === 1 ||
        (args.length === 3 && format === "--parameters" && output),
      usage,
    );
    const parameters: JobInputs | undefined = output
      ? JSON.parse(output)
      : undefined;
    assert(
      parameters === undefined ||
        (parameters &&
          typeof parameters === "object" &&
          !Array.isArray(parameters) &&
          Object.values(parameters).every(
            (value) =>
              typeof value === "boolean" ||
              typeof value === "string" ||
              Number.isFinite(value),
          )),
      "Invalid job parameters",
    );
    command = { action: "job_start", revision: id, parameters };
  } else if (action === "job-cancel" && id && args.length === 1)
    command = { action: "job_cancel", id };
  else if ((action === "start" || action === "list") && !args.length)
    command = { action };
  else if (action === "cancel" && id && args.length === 1)
    command = { action, id };
  else if (
    action === "download" &&
    id &&
    (format === "csv" || format === "pdf") &&
    output &&
    args.length === 3
  )
    command = { action, id, format };
  else throw Error(usage);
  const { request } = await gatewaySession();
  const request_id = randomUUID();
  const result = await request({
    kind: "report.request",
    job_id,
    request_id,
    project_id,
    command,
  });
  assert(
    result &&
      result.kind === "report.result" &&
      result.project_id === project_id &&
      result.request_id === request_id,
    "Unmatched report response",
  );
  if (!result.report) throw Error(result.error ?? "Report unavailable");
  if (job_id)
    assert.equal(result.report.job_id, job_id, "Unexpected job response");
  const { data, ...state } = result.report;
  if (command.action === "download") {
    assert(
      typeof data === "string" && data.length > 0 && data.length <= 65536,
      "Invalid artifact",
    );
    writeFileSync(output, data, { flag: "wx", mode: 0o600 });
  }
  console.log(JSON.stringify({ ok: true, ...state, output }));
}
run().catch((error) => {
  console.error(JSON.stringify({ ok: false, error: error.message }));
  process.exitCode = 1;
});
