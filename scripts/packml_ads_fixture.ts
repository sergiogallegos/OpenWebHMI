// Loopback test fixture for the PackML gateway project. No TwinCAT router or PLC.
import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer, type Socket } from "node:net";

const words = 21;
const group = 0x4020;
const offset = 0x100;
const headerSize = 38; // AMS/TCP prefix (6) and AMS header (32).
const runtime = Buffer.from([127, 0, 0, 1, 1, 1, 0x53, 0x03]); // Port 851.

function statusWords(values: number[]) {
  assert.equal(values.length, words);
  for (const value of values) {
    assert(Number.isInteger(value) && value >= -0x80000000 && value <= 0x7fffffff);
  }
  return [...values];
}

function uint32(...values: number[]) {
  const bytes = Buffer.alloc(values.length * 4);
  values.forEach((value, index) => bytes.writeUInt32LE(value, index * 4));
  return bytes;
}

// Upload only the parent symbol. The driver must derive each indexed offset
// from the 51003 layout, even though the Viewer subscribes to just 21 words.
function symbolUpload() {
  const name = "GVL_HMI.Status";
  const type = "ARRAY [0..105] OF DINT";
  const strings = Buffer.from(name + "\0" + type + "\0\0", "ascii");
  const header = Buffer.alloc(30);
  uint32(header.length + strings.length, group, offset, 106 * 4, 65, 0x20).copy(header);
  header.writeUInt16LE(name.length, 24);
  header.writeUInt16LE(type.length, 26);
  const symbol = Buffer.concat([header, strings]);
  const info = Buffer.alloc(64);
  uint32(1, symbol.length).copy(info);
  return new Map([
    [0xf00f, info], // SYM_UPLOAD_INFO2
    [0xf00e, Buffer.alloc(0)], // SYM_DT_UPLOAD (no custom types)
    [0xf00b, symbol], // SYM_UPLOAD
  ]);
}

function send(socket: Socket, request: Buffer, payload: Buffer, notification = false) {
  const header = Buffer.alloc(headerSize);
  header.writeUInt32LE(32 + payload.length, 2);
  request.copy(header, 6, 14, 22);
  request.copy(header, 14, 6, 14);
  header.writeUInt16LE(notification ? 8 : request.readUInt16LE(22), 22);
  header.writeUInt16LE(notification ? 4 : 5, 24);
  header.writeUInt32LE(payload.length, 26);
  if (!notification) request.copy(header, 34, 34, 38);
  socket.write(Buffer.concat([header, payload]));
}

export async function packmlFixture(initial: number[]) {
  let current = statusWords(initial);
  let interrupted = false;
  const uploads = symbolUpload();
  const sessions = new Map<Socket, { handles: Map<number, number>; notify(previous?: number[]): void }>();
  const counts = { connections: 0, uploads: 0, registrations: 0, writes: 0, notifications: 0 };
  const errors: string[] = [];

  const server = createServer(socket => {
    if (interrupted) {
      socket.destroy();
      return;
    }
    counts.connections++;
    socket.setNoDelay(true);
    const handles = new Map<number, number>();
    let registration: Buffer | undefined;
    function notify(previous?: number[]) {
      if (!registration || handles.size !== words) return;
      const samples = [...handles].filter(([, index]) => previous?.[index] !== current[index]);
      if (!samples.length) return;
      // One ADS timestamp block per changed scan, using 100 ns ticks since 1601.
      const payload = Buffer.alloc(20 + samples.length * 12);
      payload.writeUInt32LE(payload.length - 4);
      payload.writeUInt32LE(1, 4);
      payload.writeBigUInt64LE((BigInt(Date.now()) + 11644473600000n) * 10000n, 8);
      payload.writeUInt32LE(samples.length, 16);
      samples.forEach(([handle, index], position) => {
        const at = 20 + position * 12;
        payload.writeUInt32LE(handle, at);
        payload.writeUInt32LE(4, at + 4);
        payload.writeInt32LE(current[index], at + 8);
      });
      send(socket, registration, payload, true);
      counts.notifications++;
    }
    sessions.set(socket, { handles, notify });
    socket.once("close", () => sessions.delete(socket));
    socket.on("error", error => {
      if (sessions.has(socket) && (error as NodeJS.ErrnoException).code !== "ECONNRESET") {
        errors.push(error.message);
      }
    });

    function respond(request: Buffer) {
      const data = request.subarray(headerSize);
      assert(request.subarray(6, 14).equals(runtime), "Unexpected AMS destination");
      assert.equal(request.readUInt16LE(24), 4);
      assert.equal(request.readUInt32LE(26), data.length);
      assert.equal(request.readUInt32LE(30), 0);
      const command = request.readUInt16LE(22);
      switch (command) {
        case 2: { // ADS Read
          assert.equal(data.length, 12);
          const bytes = uploads.get(data.readUInt32LE(0));
          assert(bytes, "Unexpected ADS read group");
          assert.equal(data.readUInt32LE(4), 0);
          assert.equal(data.readUInt32LE(8), bytes.length);
          if (data.readUInt32LE(0) === 0xf00b) counts.uploads++;
          send(socket, request, Buffer.concat([uint32(0, bytes.length), bytes]));
          break;
        }
        case 4: // ADS ReadState, RUN with device state zero
          assert.equal(data.length, 0);
          send(socket, request, uint32(0, 5));
          break;
        case 6: { // ADS AddDeviceNotification
          assert.equal(data.length, 40);
          assert.equal(data.readUInt32LE(0), group);
          const index = (data.readUInt32LE(4) - offset) / 4;
          assert(Number.isInteger(index) && index >= 0 && index < words);
          assert.equal(data.readUInt32LE(8), 4);
          assert.equal(data.readUInt32LE(12), 4); // ServerOnChange
          assert(![...handles.values()].includes(index), "Duplicate status subscription");
          const handle = ++counts.registrations;
          handles.set(handle, index);
          registration = request;
          send(socket, request, uint32(0, handle));
          notify();
          break;
        }
        case 7: // ADS DeleteDeviceNotification
          assert.equal(data.length, 4);
          assert(handles.delete(data.readUInt32LE(0)), "Unknown ADS handle");
          send(socket, request, uint32(0));
          break;
        default:
          if ([3, 5, 9].includes(command)) counts.writes++;
          throw Error("Unexpected ADS command " + command);
      }
    }

    let pending = Buffer.alloc(0);
    socket.on("data", chunk => {
      if (!sessions.has(socket)) return;
      try {
        assert(Buffer.isBuffer(chunk));
        pending = Buffer.concat([pending, chunk]);
        while (pending.length >= 6) {
          assert.equal(pending.readUInt16LE(0), 0);
          const length = 6 + pending.readUInt32LE(2);
          assert(length >= headerSize && length <= headerSize + 40);
          if (pending.length < length) break;
          respond(pending.subarray(0, length));
          pending = pending.subarray(length);
        }
      } catch (error) {
        errors.push(String(error));
        socket.destroy();
      }
    });
  });
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const address = server.address();
  assert(address && typeof address === "object");
  function interrupt() {
    interrupted = true;
    for (const socket of sessions.keys()) socket.destroy();
    sessions.clear();
  }
  return {
    port: address.port,
    publish(status: number[]) {
      const previous = current;
      current = statusWords(status);
      for (const session of sessions.values()) session.notify(previous);
    },
    interrupt,
    resume() { interrupted = false; },
    close() { interrupt(); server.close(); },
    snapshot() {
      const active = [...sessions.values()].reduce((sum, session) => sum + session.handles.size, 0);
      return { ...counts, active, errors: [...errors] };
    },
  };
}
