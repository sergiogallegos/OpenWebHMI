import { execFileSync } from "node:child_process";

export function resources(pid: number) {
  if (process.platform !== "win32") return null;
  return JSON.parse(execFileSync("pwsh.exe", ["-NoProfile", "-NonInteractive", "-Command",
    "$p = Get-Process -Id " + pid + " -ErrorAction Stop; " +
    "[pscustomobject]@{cpuMs=$p.TotalProcessorTime.TotalMilliseconds;rssBytes=$p.WorkingSet64;" +
    "peakRssBytes=$p.PeakWorkingSet64;privateBytes=$p.PrivateMemorySize64} | ConvertTo-Json -Compress",
  ], { windowsHide: true, encoding: "utf8" })) as {
    cpuMs: number; rssBytes: number; peakRssBytes: number; privateBytes: number;
  };
}
