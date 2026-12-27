/** Periodically validate a trusted local source and replace one browser-readable file. */
import { spawnSync } from "node:child_process";
import { mkdtempSync, renameSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const cli = join(
  import.meta.dirname,
  "../target/debug",
  process.platform === "win32" ? "owhmi.exe" : "owhmi",
);

export function watchPreview(args: string[], parent = tmpdir()) {
  if (
    args.length !== 1 &&
    !(args.length === 2 && ["--requirements", "--spec"].includes(args[0]))
  )
    throw Error(
      "Usage: node scripts/watch_machine.ts DIR | --spec FILE | --requirements FILE",
    );
  const folder = mkdtempSync(join(parent, "owhmi-"));
  const file = join(folder, "preview.json");
  const pending = join(folder, "pending.json");
  let previous = "";
  function refresh() {
    const result = spawnSync(cli, ["project", "preview", ...args], {
      encoding: "utf8",
      windowsHide: true,
      timeout: 10000,
      maxBuffer: 1048576,
    });
    const source =
      !result.error &&
      (result.status === 0 || result.status === 2) &&
      result.stdout
        ? result.stdout
        : JSON.stringify({
            ok: false,
            message: result.error?.message ?? "Preview command failed",
          });
    if (source === previous) return false;
    writeFileSync(pending, source, { mode: 0o600 });
    renameSync(pending, file);
    previous = source;
    return true;
  }
  return { file, refresh };
}

if (import.meta.main) {
  const { file, refresh } = watchPreview(process.argv.slice(2));
  refresh();
  console.log("Choose Follow file in Designer and select", file);
  console.log(
    "Ctrl+C stops updates. Remove the temporary preview directory after review.",
  );
  setInterval(() => {
    try {
      refresh();
    } catch (reason) {
      console.error(reason);
    }
  }, 1500);
}
