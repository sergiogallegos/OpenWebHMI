import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";
import { promisify } from "node:util";
import type { IncomingMessage, ServerResponse } from "node:http";
import type { Plugin } from "vite";

const execute = promisify(execFile);

async function canReadStation(gateway: string, token: string) {
  // Ask the same gateway for the same view. Client-side identity is display-only.
  return new Promise<boolean>((done) => {
    const socket = new WebSocket(
      gateway + "/?token=" + encodeURIComponent(token),
    );
    const deadline = AbortSignal.timeout(5000);
    function finish(allowed: boolean) {
      socket.onerror = socket.onclose = socket.onmessage = null;
      done(allowed);
      deadline.removeEventListener("abort", denied);
      socket.close();
    }
    function denied() {
      finish(false);
    }
    deadline.addEventListener("abort", denied);
    socket.onerror = socket.onclose = denied;
    socket.onopen = () =>
      socket.send(
        JSON.stringify({
          kind: "view.open",
          project_id: "cell1-station",
          view_id: "machine",
        }),
      );
    socket.onmessage = ({ data }) => {
      const reply = JSON.parse(data);
      if (reply.kind === "view.definition") finish(true);
      if (reply.kind === "error") denied();
    };
  });
}

export function isStationGateway(gateway: string) {
  return (
    /^ws:\/\/127\.0\.0\.1:\d{1,5}$/.test(gateway) &&
    Number(gateway.split(":")[2]) > 0 &&
    Number(gateway.split(":")[2]) <= 65535
  );
}

export function reportHandler(
  root: string,
  gateway: string,
  database: string,
  journal?: string,
  run = "station-01",
) {
  if (!isStationGateway(gateway))
    throw Error("Station requires a local gateway");
  return async (
    req: IncomingMessage,
    res: ServerResponse,
    next: () => void,
  ) => {
    const match = req.url?.match(
      /^\/station-production\/(json|pdf|csv|alarms)$/,
    );
    if (!match) return next();
    res.setHeader("Cache-Control", "no-store");
    const token = req.headers.authorization?.match(/^Bearer ([\w.-]+)$/)?.[1];
    if (
      req.method !== "GET" ||
      req.socket.remoteAddress !== "127.0.0.1" ||
      req.headers["sec-fetch-site"] !== "same-origin" ||
      !token ||
      !(await canReadStation(gateway, token))
    ) {
      res.writeHead(403).end();
      return;
    }
    const format = match[1];
    const source = format === "alarms" ? journal : database;
    if (!source || !existsSync(source)) {
      res.writeHead(503).end();
      return;
    }
    try {
      const result = await execute(
        process.platform === "win32" ? "python" : "python3",
        [
          resolve(root, "../../scripts/station_production.py"),
          "web",
          "--format",
          format,
          "--db",
          source,
          "--run",
          run,
        ],
        {
          encoding: "buffer",
          windowsHide: true,
          timeout: 15000,
          maxBuffer: 32 * 1024 * 1024,
        },
      );
      res.setHeader(
        "Content-Type",
        format === "csv"
          ? "text/csv"
          : "application/" + (format === "alarms" ? "json" : format),
      );
      res.end(result.stdout);
    } catch {
      res.writeHead(503).end();
    }
  };
}

export function stationReports(): Plugin {
  return {
    name: "station-reports",
    generateBundle() {
      const gateway = process.env.VITE_GATEWAY_URL;
      if (gateway && isStationGateway(gateway))
        this.emitFile({
          type: "asset",
          fileName: "station-gateway.txt",
          source: gateway,
        });
    },
    configureServer(server) {
      const gateway = process.env.VITE_GATEWAY_URL;
      if (!gateway || !isStationGateway(gateway)) return;
      const database = join(
        process.env.OPENWEBHMI_STATION_TEST_DIR ??
          join(homedir(), ".openwebhmi", "production"),
        process.pid + "-" + new URL(gateway).port + ".sqlite",
      );
      server.middlewares.use(
        reportHandler(
          server.config.root,
          gateway,
          database,
          process.env.OPENWEBHMI_STATION_JOURNAL,
        ),
      );
    },
  };
}
