import { strict as assert } from "node:assert";
import { once } from "node:events";
import { readdirSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";
import { withChrome } from "./headless_chrome.ts";

export async function withDesigner(
  checks: Parameters<typeof withChrome>[0],
  gatewayPort?: number,
) {
  if (gatewayPort !== undefined)
    assert(
      Number.isInteger(gatewayPort) && gatewayPort > 0 && gatewayPort <= 65535,
    );
  const connect = gatewayPort ? "ws://127.0.0.1:" + gatewayPort : "'none'";
  const root = join(import.meta.dirname, "..");
  const build = join(root, "apps/designer/dist");
  // Serve only the built renderer, never fixture files or credentials.
  const assets = new Map([["/", readFileSync(join(build, "index.html"))]]);
  for (const name of readdirSync(join(build, "assets"))) {
    if (/\.(css|js)$/.test(name))
      assets.set("/assets/" + name, readFileSync(join(build, "assets", name)));
  }
  const server = createServer((request, response) => {
    const path = request.url?.split("?")[0] ?? "";
    const bytes = assets.get(path);
    if (!bytes || request.method !== "GET")
      return response.writeHead(404).end();
    response.setHeader(
      "Content-Security-Policy",
      `default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src data:; connect-src ${connect}; frame-ancestors 'none'`,
    );
    response.setHeader(
      "Content-Type",
      path.endsWith(".js")
        ? "text/javascript"
        : path.endsWith(".css")
          ? "text/css"
          : "text/html; charset=utf-8",
    );
    response.end(bytes);
  });

  try {
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    const address = server.address();
    assert(address && typeof address !== "string");
    await withChrome(async (page) => {
      const { call, receive } = page;
      await call("Emulation.setScrollbarsHidden", { hidden: true });
      const loaded = receive(
        (message) => message.method === "Page.loadEventFired",
      );
      await call("Page.navigate", {
        url:
          "http://127.0.0.1:" +
          address.port +
          (gatewayPort ? "/" : "/?preview"),
      });
      await loaded;
      await checks(page);
    });
  } finally {
    server.close();
    server.closeAllConnections();
  }
}
