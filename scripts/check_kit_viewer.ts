import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { once } from "node:events";
import { join } from "node:path";
import assert from "node:assert/strict";
import { withChrome } from "./headless_chrome.ts";
import { runtimeLogin } from "./runtime_browser.ts";

const child = spawn(
  process.execPath,
  [join(process.argv[2], "gateway.ts"), "--test-session"],
  { stdio: ["pipe", "pipe", "inherit"], windowsHide: true },
);
const exited = once(child, "exit");
const title = process.argv[3];
const batch = title === "Luma Batch";
const water = title === "Rio Claro";
const incident = new Map([
  [
    "Luma Batch",
    [
      "118 received",
      "0 pending",
      "AWAITING_REVIEW",
      "REST connected",
      "OPC UA · Good",
    ],
  ],
  ["Rio Claro", ["77 L/s", "Last 45 L/s"]],
  ["MC01", ["FWS.P01.Trip true", "FWS.P03.RunProof true", "66.99L/s"]],
  ["Arroyo Link", ["RCV STALE"]],
]).get(title);
const clients = batch || water ? 2 : 1;
let url = "",
  verified = false;
try {
  for await (const line of createInterface({ input: child.stdout })) {
    if (line.includes("http://"))
      url = line.slice(line.indexOf("http://")).trim();
    if (!line.startsWith("viewer ")) continue;
    assert.match(url, /^http:\/\/127\.0\.0\.1:\d+\//);
    await Promise.all(
      Array.from({ length: clients }, (_, index) =>
        withChrome(async (browser) => {
          if (batch && index === 1) {
            // Drop updates at the browser boundary while preserving the real
            // gateway session and independent, unmodified REST traffic.
            await browser.call("Page.addScriptToEvaluateOnNewDocument", {
              source: `
                window.WebSocket = class extends WebSocket {
                  constructor(...args) {
                    super(...args);
                    this.addEventListener("message", event => {
                      if (window.dropTrainingSamples && JSON.parse(event.data).kind === "tag.update") {
                        event.stopImmediatePropagation();
                      }
                    });
                  }
                };
              `,
            });
          }
          const loaded = browser.receive(
            (event) => event.method === "Page.loadEventFired",
          );
          await browser.call("Page.navigate", { url });
          await loaded;
          const { until } = await runtimeLogin(browser, {
            username: "viewer",
            password: line.split(/\s+/)[1],
          });
          await until(
            "document.body.innerText.includes(" +
              JSON.stringify(title) +
              ") && document.querySelector('.ow-kpi[data-quality=good]')",
            "No good native KPI",
          );
          if (batch) {
            const ready =
              "document.body.innerText.includes('REST connected') && document.body.innerText.includes('OPC UA · Good')";
            await until(ready, "Independent OPC UA and MES statuses missing");
            assert.equal(
              await browser.evaluate(
                "document.querySelector('[aria-label=\"Preview role\"]')",
              ),
              null,
            );
            if (index === 0) {
              await browser.call("Network.enable");
              await browser.call("Network.setBlockedURLs", {
                urls: ["*/mes/record"],
              });
              await until(
                "document.body.innerText.includes('REST unavailable') && document.body.innerText.includes('OPC UA · Good') && document.body.innerText.includes('No confirmed batch match')",
                "Missing independent REST failure indication",
              );
              await browser.call("Network.setBlockedURLs", { urls: [] });
              await until(ready, "MES did not reconnect");
              console.log(
                "PASS · REST outage and recovery with OPC UA samples",
              );
            } else {
              await until(
                `(${ready}) && (window.dropTrainingSamples = true)`,
                "Could not capture a current equipment snapshot",
              );
              await until(
                "document.body.innerText.includes('REST connected') && document.body.innerText.includes('OPC UA · STALE')",
                "Missing stale equipment indication",
              );
              assert.equal(
                await browser.evaluate(
                  "document.querySelectorAll('.native .ow-kpi[data-quality=good]').length",
                ),
                0,
                "Stale equipment presented as Good on native tiles",
              );
              await browser.evaluate("window.dropTrainingSamples = false");
              await until(ready, "Equipment samples did not recover");
              console.log(
                "PASS · browser dropped equipment updates, REST remained connected, OPC UA status recovered",
              );
            }
          }
          if (incident) {
            await browser.evaluate(`new Promise((resolve,reject)=>{
              const check=()=>{
                const text=" " + document.body.innerText.replace(/\\s+/g, " ") + " ";
                if(${JSON.stringify(incident)}.every(signal=>text.includes(" " + signal + " "))){
                  observer.disconnect();
                  resolve(true);
                }
              };
              const observer=new MutationObserver(check);
              observer.observe(document.body,{subtree:true,childList:true,characterData:true});
              AbortSignal.timeout(65000).onabort=()=>reject(Error(document.body.innerText.slice(0,600)));
              check();
            })`);
          }
          console.log(
            await browser.evaluate("document.body.innerText.slice(0,420)"),
          );
          verified = true;
        }),
      ),
    );
    console.log("PASS", title, clients, "Viewer sessions");
    break;
  }
  assert.ok(verified);
} finally {
  child.stdin.end();
  await exited;
}
