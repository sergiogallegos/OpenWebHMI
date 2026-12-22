// Local Station 01 demo. Only the built runtime and its reports are public routes.
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { reportHandler } from "./stationReports.ts";

const { values } = parseArgs({
  options: {
    dist: { type: "string", default: join(import.meta.dirname, "dist") },
    gateway: { type: "string" },
    db: { type: "string" },
    journal: { type: "string" },
    run: { type: "string", default: "station-01" },
  },
});
if (
  !values.db ||
  !values.journal ||
  !/^[A-Za-z0-9][\w.-]{0,47}$/.test(values.run)
)
  throw Error(
    "Supply --db PARTS.sqlite --journal ALARMS.sqlite [--run NAME] [--dist FOLDER]",
  );
const gateway = values.gateway ?? (
  await readFile(join(values.dist, "station-gateway.txt"), "utf8")
).trim();
const reports = reportHandler(
  import.meta.dirname,
  gateway,
  resolve(values.db),
  resolve(values.journal),
  values.run,
);
// The report handler validates the same loopback address used by the browser.
const template = await readFile(join(values.dist, "index.html"), "utf8");
if (values.gateway && !template.includes("</head>"))
  throw Error("Expected the built OpenWebHMI runtime in --dist");
const html = values.gateway
  ? template.replace("</head>", '<meta name="gateway" content="' + gateway + '"></head>')
  : template;
const server = createServer((req, res) => {
  res.setHeader("X-Content-Type-Options", "nosniff");
  res.setHeader("Cache-Control", "no-store");
  if (req.headers.host !== "127.0.0.1:" + req.socket.localPort) {
    res.writeHead(403).end();
    return;
  }
  void reports(req, res, async () => {
    const path = req.url?.split("?")[0] ?? "";
    const index = path === "/" || path === "/index.html";
    const asset = /^\/assets\/[\w.-]+\.(js|css)$/.test(path);
    const legal =
      /^\/legal\/(LICENSE|LICENSE-POLICY.md|MPL-2.0.txt|THIRD_PARTY_NOTICES.md)$/.test(
        path,
      );
    if (req.method !== "GET" || !(index || asset || legal)) {
      res.writeHead(404).end();
      return;
    }
    try {
      const data = index ? html : await readFile(join(values.dist, path.slice(1)));
      res.setHeader(
        "Content-Type",
        index
          ? "text/html"
          : legal
            ? "text/plain"
            : path.endsWith(".js")
              ? "text/javascript"
              : "text/css",
      );
      res.end(data);
    } catch {
      res.writeHead(404).end();
    }
  }).catch(() => res.writeHead(503).end());
});
server.listen(0, "127.0.0.1", () => {
  const address = server.address();
  if (address && typeof address !== "string")
    console.log(
      "Station listening http://127.0.0.1:" +
        address.port +
        "/?project=cell1-station&view=machine",
    );
});
