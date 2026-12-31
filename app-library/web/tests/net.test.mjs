// Step 5b web tests: streaming >16 MiB fetch replies, streaming uploads, OPFS file transfers,
// method-override write safety & grant checks (Known Fault #2), background transfer refusal,
// and browser WebSocket round-trip & browser-limit refusals.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { join } from 'node:path';
import { LibraryFailure, createWebNetService, start } from '../carrier.mjs';
import {
  ROOT,
  buildRustWasm,
  decodeValue,
  encodeArgs,
  text,
} from './support.mjs';

let mod;
let server;
let baseUrl;
let wsUrl;
let serverHits = 0;

beforeAll(async () => {
  mod = await buildRustWasm(
    join(ROOT, 'app-library/web/tests/net_fixture.rs'),
    'exact_library_net_fixture',
  );
  const bigChunk = new Uint8Array(1024 * 1024).fill(65); // 1 MiB
  const filePayload = new Uint8Array(100_000);
  for (let i = 0; i < filePayload.length; i++) filePayload[i] = i % 251;

  server = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    async fetch(req, srv) {
      const url = new URL(req.url);
      if (url.pathname === '/ws') {
        const reqProto = req.headers.get('sec-websocket-protocol');
        const chosen = reqProto ? reqProto.split(',')[0].trim() : undefined;
        const ok = srv.upgrade(req, {
          headers: chosen ? { 'Sec-WebSocket-Protocol': chosen } : undefined,
        });
        return ok ? undefined : new Response('upgrade failed', { status: 400 });
      }
      serverHits++;
      if (url.pathname === '/big') {
        // 20 MiB (> 16 MiB old web cap!) streamed in 20 x 1 MiB chunks.
        let sent = 0;
        const stream = new ReadableStream({
          pull(controller) {
            if (sent >= 20) {
              controller.close();
              return;
            }
            sent++;
            controller.enqueue(bigChunk);
          },
        });
        return new Response(stream, { status: 200 });
      }
      if (url.pathname === '/echo-upload') {
        const body = await req.text();
        return new Response(body, { status: 200 });
      }
      if (url.pathname === '/file-up') {
        const bytes = new Uint8Array(await req.arrayBuffer());
        const ok = bytes.byteLength === filePayload.byteLength
          && bytes.every((b, idx) => b === filePayload[idx]);
        return new Response(ok ? 'ok' : `bad:${bytes.byteLength}`, { status: 200 });
      }
      if (url.pathname === '/file-range') {
        const bytes = new Uint8Array(await req.arrayBuffer());
        const ok = bytes.byteLength === 4000
          && bytes.every((b, idx) => b === filePayload[1000 + idx]);
        return new Response(ok ? 'range' : `bad:${bytes.byteLength}`, { status: 200 });
      }
      if (url.pathname === '/file-down') {
        return new Response(filePayload, { status: 200 });
      }
      if (url.pathname === '/override') {
        return new Response(req.headers.get('x-http-method-override') ?? '', { status: 200 });
      }
      return new Response('not found', { status: 404 });
    },
    websocket: {
      message(ws, message) {
        ws.send(message);
      },
    },
  });
  baseUrl = `http://127.0.0.1:${server.port}`;
  wsUrl = `ws://127.0.0.1:${server.port}/ws`;
}, 120_000);

afterAll(() => {
  server?.stop(true);
});

describe('Step 5b web streaming HTTP, OPFS files, method-override safety, and WebSockets', () => {
  test('streams >16 MiB replies through open() and send() without hitting the 16 MiB batch cap', async () => {
    const carrier = start(
      mod,
      createWebNetService({
        allowHttp: (u) => u.origin === baseUrl,
        allowWs: () => false,
      }),
    );
    try {
      const n1 = decodeValue(await carrier.ask('bigStream', encodeArgs([text(`${baseUrl}/big`)])));
      expect(n1.value).toBe(20 * 1024 * 1024);

      const n2 = decodeValue(await carrier.ask('bigSend', encodeArgs([text(`${baseUrl}/big`)])));
      expect(n2.value).toBe(20 * 1024 * 1024);
    } finally {
      carrier.close();
    }
  });

  test('streams chunked upload bodies and performs OPFS file upload/range/download', async () => {
    const carrier = start(
      mod,
      createWebNetService({
        allowHttp: (u) => u.origin === baseUrl,
        allowWs: () => false,
      }),
    );
    try {
      const echoed = decodeValue(
        await carrier.ask('streamUpload', encodeArgs([text(`${baseUrl}/echo-upload`)])),
      );
      expect(echoed.value).toBe('hello web-stream');

      const rt = decodeValue(
        await carrier.ask(
          'fileRoundtrip',
          encodeArgs([
            text(`${baseUrl}/file-up`),
            text(`${baseUrl}/file-range`),
            text(`${baseUrl}/file-down`),
          ]),
        ),
      );
      expect(rt.value).toBe('ok|range|100000');
    } finally {
      carrier.close();
    }
  });

  test('Known Fault #2: GET with X-HTTP-Method-Override enforces method grants and counts as a write', async () => {
    const hitsBefore = serverHits;
    const readOnly = start(
      mod,
      createWebNetService({
        allowHttp: (u, m) => u.origin === baseUrl && m === 'GET',
        allowWs: () => false,
      }),
    );
    try {
      // GET + X-HTTP-Method-Override: DELETE must be refused on a GET-only grant before hitting server!
      await expect(
        readOnly.ask('overrideGet', encodeArgs([text(`${baseUrl}/override`), text('DELETE')])),
      ).rejects.toThrow(/Grant net\.fetch/);
      expect(serverHits).toBe(hitsBefore);

      // GET + X-HTTP-Method-Override: GET is still permitted.
      const ok = decodeValue(
        await readOnly.ask('overrideGet', encodeArgs([text(`${baseUrl}/override`), text('GET')])),
      );
      expect(ok.value).toBe('200:GET');
    } finally {
      readOnly.close();
    }

    // Crashing after GET with X-HTTP-Method-Override: POST must produce unknown=true (write!).
    const rw = start(
      mod,
      createWebNetService({
        allowHttp: (u) => u.origin === baseUrl,
        allowWs: () => false,
      }),
    );
    try {
      let caught = null;
      try {
        await rw.ask('overrideThenCrash', encodeArgs([text(`${baseUrl}/override`)]));
      } catch (err) {
        caught = err;
      }
      expect(caught).toBeInstanceOf(LibraryFailure);
      expect(caught.unknown).toBe(true);
    } finally {
      rw.close();
    }
  });

  test('refuses background HTTP transfers cleanly on the web', async () => {
    const carrier = start(
      mod,
      createWebNetService({
        allowHttp: (u) => u.origin === baseUrl,
        allowWs: () => false,
      }),
    );
    try {
      let caught = null;
      try {
        await carrier.ask('tryBgTransfer', encodeArgs([text(`${baseUrl}/file-down`)]));
      } catch (err) {
        caught = err;
      }
      expect(caught).toBeInstanceOf(LibraryFailure);
      expect(caught.code).toBe('E_UNSUPPORTED');
      expect(caught.message).toContain('cannot keep HTTP transfers running');
    } finally {
      carrier.close();
    }
  });

  test('WebSocket round-trips text/binary/subprotocol/close and refuses custom headers and ping', async () => {
    const carrier = start(
      mod,
      createWebNetService({
        allowHttp: () => false,
        allowWs: (u) => u.origin === `ws://127.0.0.1:${server.port}`,
      }),
    );
    try {
      const rt = decodeValue(await carrier.ask('wsRoundtrip', encodeArgs([text(wsUrl)])));
      expect(rt.value).toBe('chat.v2|hello ws|[1, 2, 3, 4]|4001:bye-web');

      await expect(
        carrier.ask('wsWithHeader', encodeArgs([text(wsUrl)])),
      ).rejects.toThrow(/cannot send custom upgrade headers/);

      await expect(
        carrier.ask('wsPing', encodeArgs([text(wsUrl)])),
      ).rejects.toThrow(/cannot send application pings/);
    } finally {
      carrier.close();
    }
  });
});
