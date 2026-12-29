import assert from "node:assert/strict";
import { readFileSync, existsSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { once } from "node:events";
import { resolve, extname, sep } from "node:path";
import { withChrome } from "./headless_chrome.ts";

const root = resolve("apps/website/dist");
const types: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css",
  ".js": "text/javascript",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".woff2": "font/woff2",
};
function file(path: string) {
  const name = resolve(root, "." + path);
  assert(name.startsWith(root + sep) || name === root);
  return existsSync(name) && statSync(name).isDirectory()
    ? resolve(name, "index.html")
    : name;
}
const server = createServer((request, response) => {
  const path = new URL(request.url!, "http://localhost").pathname;
  const name = file(path);
  if (!existsSync(name)) {
    response.writeHead(404).end();
    return;
  }
  response
    .writeHead(200, {
      "Content-Type": types[extname(name)] ?? "application/octet-stream",
    })
    .end(readFileSync(name));
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const socket = server.address();
assert(socket && typeof socket !== "string");
const base = "http://127.0.0.1:" + socket.port;
try {
  await withChrome(async ({ call, receive, evaluate, version }) => {
    await call("Network.enable");
    await call("Network.setBlockedURLs", { urls: ["https://*"] });
    async function visit(path: string, width: number) {
      await call("Emulation.setDeviceMetricsOverride", {
        width,
        height: width === 390 ? 844 : 900,
        deviceScaleFactor: 1,
        mobile: false,
      });
      const loaded = receive((event) => event.method === "Page.loadEventFired");
      await call("Page.navigate", { url: base + path });
      await loaded;
      await evaluate(
        "new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done(true))))",
      );
    }
    const screens = new Map<string, string>();
    for (const path of [
      "/",
      "/demo/",
      "/download/",
      "/docs/",
      "/deployment/",
      "/about/",
    ]) {
      for (const width of [1440, 390]) {
        await visit(path, width);
        assert(
          await evaluate("document.documentElement.scrollWidth<=innerWidth"),
          path + " overflows at " + width,
        );
        if (!["/", "/demo/", "/download/"].includes(path)) continue;
        const cards = await evaluate<string[][]>(
          "Array.from(document.querySelectorAll('.demo-choice'),n=>Array.from(n.querySelectorAll('a'),a=>a.getAttribute('href')))",
        );
        assert.equal(cards.length, 8);
        for (const [zip, run, guide, image] of cards) {
          for (const link of [zip, run, guide, image].filter(Boolean))
            assert(existsSync(file(new URL(link, base).pathname)), link);
          if (path === "/demo/")
            assert(
              await evaluate(
                "!!document.getElementById(" +
                  JSON.stringify(guide.split("#")[1]) +
                  ")",
              ),
              guide,
            );
          screens.set(run, zip);
        }
        if (path === "/" && width === 1440) {
          const shot = await call<{ data: string }>("Page.captureScreenshot", {
            format: "png",
          });
          writeFileSync(
            "target/kit-catalog.png",
            Buffer.from(shot.data, "base64"),
          );
        }
      }
    }
    assert.equal(new Set(screens.values()).size, 8);
    for (const path of screens.keys()) {
      await visit(path, 1440);
      assert(await evaluate("document.body.innerText.trim().length>60"), path);
    }
    console.log(
      version,
      "6 catalog pages at 2 widths, 8 demo launches, downloads and guide anchors passed",
    );
  });
} finally {
  server.close();
}
