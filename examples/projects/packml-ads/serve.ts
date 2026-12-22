/** Loopback-only PackML carton cell Viewer static host. Reads no project or credential files. */
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { join } from "node:path";
import { parseArgs } from "node:util";

const { values } = parseArgs({
  options: { port: { type: "string" }, simulation: { type: "boolean" } },
});
if (
  !values.port ||
  !/^[1-9]\d{0,4}$/.test(values.port) ||
  Number(values.port) > 65535
)
  throw Error("Specify --port with the local gateway port in 1..65535.");
const runtime = join(import.meta.dirname, "runtime");
const template = await readFile(join(runtime, "index.html"), "utf8");
if (!template.includes("<head>")) throw Error("Invalid runtime index");
const gateway = "ws://127.0.0.1:" + values.port;
const index = template.replace(
  "<head>",
  '<head><meta name="gateway" content="' +
    gateway +
    '">' +
    (values.simulation ? '<meta name="simulation" content="true">' : ""),
);
const mime: Record<string, string> = {
  js: "text/javascript",
  css: "text/css",
  woff2: "font/woff2",
  svg: "image/svg+xml",
  png: "image/png",
};
const server = createServer(async (req, res) => {
  res.setHeader("Cache-Control", "no-store");
  res.setHeader("X-Content-Type-Options", "nosniff");
  res.setHeader(
    "Content-Security-Policy",
    "default-src 'self'; connect-src " +
      gateway +
      "; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'",
  );
  if (
    req.headers.host !== "127.0.0.1:" + req.socket.localPort ||
    req.method !== "GET"
  ) {
    res.writeHead(403).end();
    return;
  }
  const path = req.url?.split("?")[0] ?? "";
  if (path === "/" || path === "/index.html") {
    res.setHeader("Content-Type", "text/html; charset=utf-8");
    res.end(index);
    return;
  }
  const asset = path.match(/^\/assets\/[\w.-]+\.(js|css|woff2|svg|png)$/);
  const legal = /^\/legal\/[\w-]+(?:\.[\w.-]+)?$/.test(path);
  if (!asset && !legal) {
    res.writeHead(404).end();
    return;
  }
  try {
    const file = await readFile(join(runtime, path.slice(1)));
    res.setHeader(
      "Content-Type",
      asset ? mime[asset[1]] : "text/plain; charset=utf-8",
    );
    res.end(file);
  } catch {
    res.writeHead(404).end();
  }
});
server.listen(0, "127.0.0.1", () => {
  const address = server.address();
  if (address && typeof address !== "string")
    console.log("PackML listening http://127.0.0.1:" + address.port + "/");
});
