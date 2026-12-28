import { strict as assert } from "node:assert";
import { createRequire } from "node:module";
import { join } from "node:path";
import { withChrome } from "./headless_chrome.ts";

type Page = Parameters<Parameters<typeof withChrome>[0]>[0];
type RuntimeFixture = {
  work: string;
  url: string;
  username: string;
  password: string;
  project: string;
  view: string;
};

/** Build the production Runtime against a temporary loopback gateway and sign in. */
export async function withRuntime(
  fixture: RuntimeFixture,
  checks: (page: Page & {
    until(condition: string, description: string): Promise<void>;
    signIn(): Promise<void>;
  }) => Promise<void>,
) {
  const { url } = fixture;
  assert.match(url, /^ws:\/\/127\.0\.0\.1:\d+$/);
  const root = join(import.meta.dirname, "..", "apps", "runtime-web");
  const vite = createRequire(join(root, "package.json"))("vite");
  const config = {
    root,
    logLevel: "error",
    build: { outDir: join(fixture.work, "web") },
    define: { "import.meta.env.VITE_GATEWAY_URL": JSON.stringify(url) },
  };
  await vite.build(config);
  const server = await vite.preview({
    ...config,
    preview: { host: "127.0.0.1", port: 0, strictPort: true, open: false },
  });
  try {
    const port = server.httpServer.address().port;
    await withChrome(async (page) => {
      const { call, receive } = page;
      await call("Network.enable");
      const loaded = receive((message) => message.method === "Page.loadEventFired");
      await call("Page.navigate", {
        url: `http://127.0.0.1:${port}/?${new URLSearchParams({ project: fixture.project, view: fixture.view })}`,
      });
      await loaded;
      const { until, signIn } = await runtimeLogin(page, fixture);
      await checks({ ...page, until, signIn });
    });
  } finally {
    await server.close();
  }
}

export async function runtimeLogin(
  { evaluate }: Page,
  fixture: Pick<RuntimeFixture, "username" | "password">,
) {
  const until = (condition: string, description: string) =>
    evaluate(`new Promise((resolve, reject) => {
      const check = () => {
        if (${condition}) { observer.disconnect(); resolve(true); }
      };
      const observer = new MutationObserver(check);
      observer.observe(document.body, { subtree: true, attributes: true, childList: true, characterData: true });
      AbortSignal.timeout(15000).onabort = () => {
        observer.disconnect();
        reject(Error(${JSON.stringify(description)} + ": " + document.body.innerText.slice(0, 300)));
      };
      check();
    })`);
  async function signIn() {
    await until("document.querySelector('form input[type=password]')", "Missing sign-in form");
    const credentials = JSON.stringify([fixture.username, fixture.password]);
    await evaluate(`(() => {
      const form = document.querySelector("form");
      const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
      form.querySelectorAll("input").forEach((field, index) => {
        set.call(field, ${credentials}[index]);
        field.dispatchEvent(new Event("input", { bubbles: true }));
      });
      form.requestSubmit();
    })()`);
  }
  await signIn();
  return { until, signIn };
}
