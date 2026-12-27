import { strict as assert } from "node:assert";
import { once } from "node:events";

export async function gatewaySession() {
  const endpoint = new URL(process.env.OWHMI_GATEWAY ?? "");
  assert(
    !endpoint.username &&
      !endpoint.password &&
      !endpoint.search &&
      !endpoint.hash &&
      (endpoint.protocol === "wss:" ||
        (endpoint.protocol === "ws:" &&
          ["127.0.0.1", "[::1]"].includes(endpoint.hostname))),
    "Use WSS or numeric loopback WS without URL credentials",
  );
  const gateway = endpoint.href;
  const signal = AbortSignal.timeout(30000);
  async function request(body: object) {
    const socket = new WebSocket(endpoint);
    try {
      await once(socket, "open", { signal });
      const reply = once(socket, "message", { signal });
      socket.send(JSON.stringify(body));
      const message = JSON.parse((await reply)[0].data);
      if (message.kind === "error") throw Error(message.code);
      return message;
    } finally {
      socket.close();
    }
  }
  const username = process.env.OWHMI_USER;
  const password = process.env.OWHMI_PASSWORD;
  assert(
    username && password,
    "Set OWHMI_USER and OWHMI_PASSWORD for this process",
  );
  const login = await request({ kind: "auth.login", username, password });
  assert(login.session_token, "Login failed");
  endpoint.searchParams.set("token", login.session_token);

  return { gateway, username, request };
}
