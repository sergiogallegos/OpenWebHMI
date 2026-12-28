/** Loopback-only relays for the shared gateway pilot and command recovery checks. */
import assert from "node:assert/strict";
import { once } from "node:events";
import { mkdtempSync, rmSync } from "node:fs";
import { createConnection, createServer, type Server, type Socket } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { loopbackFixture } from "./loopback_fixture.ts";

const host = "127.0.0.1";

export async function listen(server: Server, signal: AbortSignal) {
  signal.throwIfAborted();
  server.listen(0, host);
  await once(server, "listening", { signal });
  const address = server.address();
  assert(address && typeof address === "object");
  return address.port;
}

export function upstream(client: Socket, port: number, clients: Set<Socket>) {
  const source = createConnection({ host, port });
  clients.add(client);
  client.on("close", () => { clients.delete(client); source.destroy(); });
  client.on("error", () => source.destroy());
  source.on("close", () => client.destroy());
  source.on("error", () => client.destroy());
  return source;
}

// Modbus TCP can fragment or combine frames. The MBAP length includes the unit ID.
export function frames(socket: Socket, receive: (frame: Buffer) => void) {
  let input = Buffer.alloc(0);
  socket.on("data", chunk => {
    assert(Buffer.isBuffer(chunk));
    input = Buffer.concat([input, chunk]);
    while (input.length >= 7) {
      const length = 6 + input.readUInt16BE(4);
      assert(length >= 8 && length <= 260);
      if (input.length < length) break;
      receive(input.subarray(0, length));
      input = input.subarray(length);
    }
  });
}

export async function pilotTransport(simulatorPort: number, signal: AbortSignal) {
  const devices = new Set<Socket>();
  const displays = new Set<Socket>();
  const counts = { reads: 0, writes: 0, connections: 0, groupReads: 0 };
  const permittedWrite = Buffer.from([5, 0, 1, 255, 0]);
  let invalidRequest: Error | undefined;
  let gate: ReturnType<typeof Promise.withResolvers<() => void>> | undefined;
  function holdPermissive() {
    assert(!gate);
    gate = Promise.withResolvers<() => void>();
    return gate.promise;
  }
  function snapshot() {
    if (invalidRequest) throw invalidRequest;
    return { ...counts };
  }
  const modbus = createServer(client => {
    counts.connections++;
    const simulator = upstream(client, simulatorPort, devices);
    simulator.pipe(client);
    frames(client, frame => {
      // Report protocol violations inside the caller's cleanup scope.
      if (invalidRequest || frame.readUInt16BE(2) !== 0 || frame.length !== 12 ||
          frame[6] !== 1 || (frame[7] !== 1 && !frame.subarray(7).equals(permittedWrite))) {
        invalidRequest ??= Error("Expected only unit 1 coil reads or FC5 coil 1 = true");
        client.destroy();
        return;
      }
      if (frame[7] === 1) {
        counts.reads++;
        if (frame.readUInt16BE(8) === 0 && frame.readUInt16BE(10) >= 3) counts.groupReads++;
        // Only the final preflight read addresses coil zero alone. Group polls pass through.
        if (gate && frame.readUInt16BE(8) === 0 && frame.readUInt16BE(10) === 1) {
          gate.resolve(() => { simulator.write(frame); });
          gate = undefined;
          return;
        }
      } else {
        counts.writes++;
      }
      simulator.write(frame);
    });
  });

  // A reconnect during restart must wait for the new ephemeral gateway port.
  let destination: number | undefined;
  function forward(client: Socket, port: number) {
    client.pipe(upstream(client, port, displays)).pipe(client);
  }
  const web = createServer(client => {
    displays.add(client);
    client.once("close", () => displays.delete(client));
    client.once("error", () => client.destroy());
    if (destination !== undefined) forward(client, destination);
  });
  function route(port: number) {
    assert.equal(destination, undefined);
    destination = port;
    for (const client of displays) if (!client.destroyed) forward(client, port);
  }
  function disconnect() {
    destination = undefined;
    for (const client of displays) client.destroy();
    displays.clear();
  }
  function close() {
    signal.removeEventListener("abort", close);
    disconnect();
    for (const device of devices) device.destroy();
    if (modbus.listening) modbus.close();
    if (web.listening) web.close();
  }
  signal.addEventListener("abort", close, { once: true });
  try {
    const modbusPort = await listen(modbus, signal);
    const url = "ws://" + host + ":" + await listen(web, signal);
    return { modbusPort, url, route, disconnect, snapshot, close, holdPermissive };
  } catch (error) {
    close();
    throw error;
  }
}

// Run directly with Node 24 after building sim-modbus. Route raw bytes through
// both relays so neither the simulator nor the counters depend on a browser.
if (import.meta.main) {
  const work = mkdtempSync(join(tmpdir(), "pilot-transport-"));
  const signal = AbortSignal.timeout(30_000);
  const { start } = loopbackFixture(work, signal);
  let simulator: Awaited<ReturnType<typeof start>> | undefined;
  let relay: Awaited<ReturnType<typeof pilotTransport>> | undefined;
  try {
    simulator = await start("sim-modbus");
    relay = await pilotTransport(simulator.port, signal);
    const port = Number(new URL(relay.url).port);
    const read = Buffer.from([0, 1, 0, 0, 0, 6, 1, 1, 0, 0, 0, 3]);
    const write = Buffer.from([0, 2, 0, 0, 0, 6, 1, 5, 0, 1, 255, 0]);
    const first = createConnection({ host, port, signal });
    await once(first, "connect", { signal });
    const replies: Buffer[] = [];
    const applied = Promise.withResolvers<void>();
    frames(first, frame => {
      replies.push(frame);
      if (replies.length === 2) applied.resolve();
    });
    first.write(read.subarray(0, 5));
    relay.route(relay.modbusPort);
    first.write(Buffer.concat([read.subarray(5), write]));
    await applied.promise;
    assert.deepEqual([...replies[0]], [0, 1, 0, 0, 0, 4, 1, 1, 1, 1]);
    assert.deepEqual(replies[1], write);
    const closed = once(first, "close", { signal });
    relay.disconnect();
    await closed;
    const second = createConnection({ host, port, signal });
    await once(second, "connect", { signal });
    const response = Promise.withResolvers<Buffer>();
    frames(second, response.resolve);
    second.write(read);
    relay.route(relay.modbusPort);
    assert.deepEqual([...(await response.promise)], [0, 1, 0, 0, 0, 4, 1, 1, 1, 3]);
    assert.deepEqual(relay.snapshot(), { connections: 2, reads: 2, groupReads: 2, writes: 1 });
    const rejected = once(second, "close", { signal });
    // A forwarded FC5 would immediately return an echo, so fail without waiting for a timeout.
    second.once("data", () => second.destroy());
    second.write(Buffer.from([0, 3, 0, 0, 0, 6, 1, 5, 0, 1, 0, 0]));
    await rejected;
    assert.throws(relay.snapshot, /FC5 coil 1 = true/);
    console.log("PASS · two connections · two group reads · one confirmed coil write · unexpected write blocked");
  } finally {
    relay?.close();
    await simulator?.stop();
    rmSync(work, { recursive: true, force: true });
  }
}
