// Step 5b web networking for compiled app libraries: streaming fetch replies (no 16 MiB cap),
// streaming request bodies, OPFS file transfers, method-override write safety, and browser
// WebSockets (LLP 1279 step 5b, P12, P15).

import { asBytes } from './services.mjs';

export const WEB_REFUSAL_BACKGROUND_TRANSFER =
  'A web page cannot keep HTTP transfers running after the tab closes; stream with fetch while open or use a native host.';
export const WEB_REFUSAL_WS_HEADERS =
  'The browser WebSocket API cannot send custom upgrade headers; pass authentication in the URL or subprotocol.';
export const WEB_REFUSAL_WS_PING =
  'The browser WebSocket API manages ping and pong frames itself and cannot send application pings.';

const FORBIDDEN_HEADER =
  /^(accept-charset|accept-encoding|access-control-request-headers|access-control-request-method|connection|content-length|cookie|cookie2|date|dnt|expect|host|keep-alive|origin|referer|set-cookie|te|trailer|transfer-encoding|upgrade|via|proxy-.*|sec-.*)$/;
const METHOD_OVERRIDE_HEADER = /^(x-http-method|x-http-method-override|x-method-override)$/;
const FORBIDDEN_METHOD = /^(CONNECT|TRACE|TRACK)$/;
const METHOD_TOKEN = /^[!#$%&'*+\-.^_`|~0-9A-Z]+$/;

/** Maximum single chunk passed across one Wasm turn (well under the 16 MiB batch cap). */
const MAX_STREAM_CHUNK = 4 << 20;
const UPLOAD_WANT_BYTES = 256 * 1024;
const TAG_NONE = 4;
const TAG_SOME = 5;
const TAG_LIST = 6;
const TAG_BOOL = 1;

/**
 * Extracts every effective uppercased HTTP method from `X-HTTP-Method`, `X-HTTP-Method-Override`,
 * and `X-Method-Override` headers so method-restricted grants and write tracking enforce overrides.
 */
export function overrideMethods(headers) {
  const out = [];
  if (!headers) return out;
  for (const [name, value] of headers) {
    if (METHOD_OVERRIDE_HEADER.test(String(name).toLowerCase())) {
      for (const part of String(value).split(',')) {
        const tok = part.trim().toUpperCase();
        if (tok.length > 0) out.push(tok);
      }
    }
  }
  return out;
}

/** True when a request must be treated as a write (non-GET/HEAD method or method override). */
export function isWriteHttp(method, headers) {
  const upper = String(method).toUpperCase();
  if (upper !== 'GET' && upper !== 'HEAD') return true;
  return overrideMethods(headers).some((m) => m !== 'GET' && m !== 'HEAD');
}

function readOptWhole(reader, expectWhole) {
  const tag = reader.u8();
  if (tag === TAG_NONE) return null;
  if (tag === TAG_SOME) return expectWhole();
  throw new Error('wrong optional whole number');
}

function readOptView(reader, views, expectWhole) {
  const tag = reader.u8();
  if (tag === TAG_NONE) return null;
  if (tag === TAG_SOME) {
    const place = expectWhole();
    if (place >= views.length) throw new Error('view index out of range');
    return views[place];
  }
  throw new Error('wrong optional view');
}

function readHeaders(reader, expectText) {
  if (reader.u8() !== TAG_LIST) throw new Error('wrong headers list');
  const count = reader.u32();
  if (count > reader.left()) throw new Error('truncated headers');
  const headers = [];
  for (let i = 0; i < count; i++) {
    if (reader.u8() !== TAG_LIST || reader.u32() !== 2) throw new Error('wrong header pair');
    headers.push([expectText(), expectText()]);
  }
  return headers;
}

function readStrings(reader, expectText) {
  if (reader.u8() !== TAG_LIST) throw new Error('wrong string list');
  const count = reader.u32();
  if (count > reader.left()) throw new Error('truncated string list');
  const out = [];
  for (let i = 0; i < count; i++) out.push(expectText());
  return out;
}

/** Decodes Step 5b streaming HTTP, transfer, and WebSocket work records. */
export function decodeNetWork(kind, fields, reader, views, expectWhole, expectText, ids) {
  switch (kind) {
    case ids.WORK_HTTP_OPEN: {
      if (fields !== 9) throw new Error('wrong http_open record');
      const call = expectWhole();
      const request = expectWhole();
      const method = expectText();
      const url = expectText();
      const headers = readHeaders(reader, expectText);
      if (reader.u8() !== TAG_LIST) throw new Error('wrong body spec');
      const bFields = reader.u32();
      if (bFields === 0) throw new Error('empty body spec');
      const bodyKind = expectWhole();
      let body;
      if (bodyKind === ids.HTTP_BODY_NONE && bFields === 1) {
        body = { kind: bodyKind };
      } else if (bodyKind === ids.HTTP_BODY_BYTES && bFields === 2) {
        const place = expectWhole();
        if (place >= views.length) throw new Error('view index out of range');
        body = { kind: bodyKind, bytes: views[place] };
      } else if (bodyKind === ids.HTTP_BODY_STREAM && bFields === 2) {
        body = { kind: bodyKind, length: readOptWhole(reader, expectWhole) };
      } else if (bodyKind === ids.HTTP_BODY_FILE && bFields === 4) {
        body = {
          kind: bodyKind,
          path: expectText(),
          start: expectWhole(),
          length: readOptWhole(reader, expectWhole),
        };
      } else {
        throw new Error('invalid body spec');
      }
      if (reader.u8() !== TAG_LIST) throw new Error('wrong response spec');
      const rFields = reader.u32();
      if (rFields === 0) throw new Error('empty response spec');
      const respKind = expectWhole();
      let response;
      if (respKind === ids.HTTP_RESPONSE_STREAM && rFields === 1) {
        response = { kind: respKind };
      } else if (respKind === ids.HTTP_RESPONSE_FILE && rFields === 2) {
        response = { kind: respKind, path: expectText() };
      } else {
        throw new Error('invalid response spec');
      }
      const timeout = readOptWhole(reader, expectWhole);
      return {
        kind,
        call,
        request,
        requestObj: { method, url, headers, body, response, timeout },
      };
    }
    case ids.WORK_HTTP_READ:
      if (fields !== 2) throw new Error('wrong http_read record');
      return { kind, request: expectWhole() };
    case ids.WORK_HTTP_BODY_CHUNK: {
      if (fields !== 4) throw new Error('wrong http_body_chunk record');
      const request = expectWhole();
      const bytes = readOptView(reader, views, expectWhole);
      if (reader.u8() !== TAG_BOOL) throw new Error('wrong eof bool');
      const eof = reader.u8() !== 0;
      return { kind, request, bytes, eof };
    }
    case ids.WORK_HTTP_CANCEL:
      if (fields !== 2) throw new Error('wrong http_cancel record');
      return { kind, request: expectWhole() };
    case ids.WORK_TRANSFER: {
      if (fields !== 6) throw new Error('wrong transfer record');
      return {
        kind,
        call: expectWhole(),
        request: expectWhole(),
        action: expectWhole(),
        transferId: expectText(),
        extra: reader.readValue(2),
      };
    }
    case ids.WORK_WS_CONNECT: {
      if (fields !== 6) throw new Error('wrong ws_connect record');
      return {
        kind,
        call: expectWhole(),
        socket: expectWhole(),
        requestObj: {
          url: expectText(),
          headers: readHeaders(reader, expectText),
          protocols: readStrings(reader, expectText),
        },
      };
    }
    case ids.WORK_WS_SEND: {
      if (fields !== 5) throw new Error('wrong ws_send record');
      return {
        kind,
        socket: expectWhole(),
        seq: expectWhole(),
        msgKind: expectWhole(),
        payload: readOptView(reader, views, expectWhole),
      };
    }
    case ids.WORK_WS_READ:
      if (fields !== 3) throw new Error('wrong ws_read record');
      return { kind, socket: expectWhole(), credits: expectWhole() };
    case ids.WORK_WS_CLOSE:
      if (fields !== 4) throw new Error('wrong ws_close record');
      return { kind, socket: expectWhole(), code: expectWhole(), reason: expectText() };
    default:
      return null;
  }
}

/** Encodes a Step 5b HTTP stream, transfer, or WebSocket event into an `Events` batch. */
export function writeNetEvent(events, kind, p, handleFn, ids) {
  switch (kind) {
    case ids.EVENT_HTTP_HEAD: {
      const headers = p.headers ?? [];
      events.begin(ids.EVENT_HTTP_HEAD, 3);
      events.writer.number(p.request);
      events.writer.number(p.status);
      events.writer.list(headers.length);
      for (const [k, v] of headers) {
        events.writer.list(2);
        events.writer.text(String(k));
        events.writer.text(String(v));
      }
      break;
    }
    case ids.EVENT_HTTP_CHUNK: {
      events.begin(ids.EVENT_HTTP_CHUNK, 3);
      events.writer.number(p.request);
      if (p.bytes != null && p.bytes.byteLength > 0) {
        events.writer.some();
        events.addView(handleFn(), asBytes(p.bytes));
      } else {
        events.writer.none();
      }
      events.writer.bool(Boolean(p.done));
      break;
    }
    case ids.EVENT_HTTP_BODY_WANT:
      events.begin(ids.EVENT_HTTP_BODY_WANT, 2);
      events.writer.number(p.request);
      events.writer.number(p.maxBytes);
      break;
    case ids.EVENT_HTTP_FILE_DONE:
      events.begin(ids.EVENT_HTTP_FILE_DONE, 2);
      events.writer.number(p.request);
      events.writer.number(p.bytesWritten);
      break;
    case ids.EVENT_HTTP_FAILED:
      events.begin(ids.EVENT_HTTP_FAILED, 2);
      events.writer.number(p.request);
      events.writer.text(String(p.reason));
      break;
    case ids.EVENT_TRANSFER_RESULT:
      events.begin(ids.EVENT_TRANSFER_RESULT, 5);
      events.writer.number(p.request);
      events.writer.bool(Boolean(p.ok));
      events.writer.value(p.ok ? p.value : undefined);
      events.writer.text(p.code ?? '');
      events.writer.text(p.message ?? '');
      break;
    case ids.EVENT_WS_OPENED: {
      const headers = p.headers ?? [];
      events.begin(ids.EVENT_WS_OPENED, 3);
      events.writer.number(p.socket);
      events.writer.text(String(p.protocol ?? ''));
      events.writer.list(headers.length);
      for (const [k, v] of headers) {
        events.writer.list(2);
        events.writer.text(String(k));
        events.writer.text(String(v));
      }
      break;
    }
    case ids.EVENT_WS_MESSAGE:
      events.begin(ids.EVENT_WS_MESSAGE, 3);
      events.writer.number(p.socket);
      events.writer.number(p.msgKind);
      if (p.payload != null && p.payload.byteLength > 0) {
        events.writer.some();
        events.addView(handleFn(), asBytes(p.payload));
      } else {
        events.writer.none();
      }
      break;
    case ids.EVENT_WS_SENT:
      events.begin(ids.EVENT_WS_SENT, 4);
      events.writer.number(p.socket);
      events.writer.number(p.seq);
      events.writer.bool(Boolean(p.ok));
      events.writer.text(String(p.reason ?? ''));
      break;
    case ids.EVENT_WS_CLOSED:
      events.begin(ids.EVENT_WS_CLOSED, 4);
      events.writer.number(p.socket);
      events.writer.number(p.code);
      events.writer.text(String(p.reason ?? ''));
      events.writer.bool(Boolean(p.clean));
      break;
    case ids.EVENT_WS_FAILED:
      events.begin(ids.EVENT_WS_FAILED, 2);
      events.writer.number(p.socket);
      events.writer.text(String(p.reason ?? ''));
      break;
  }
}

function validateHttpRequest(req, allowHttp) {
  let target;
  try {
    target = new URL(req.url, globalThis.location?.href);
  } catch {
    return { error: `Invalid URL: ${req.url}` };
  }
  const method = String(req.method).toUpperCase();
  if (!METHOD_TOKEN.test(method) || FORBIDDEN_METHOD.test(method)) {
    return { error: `Invalid or forbidden HTTP method: ${req.method}` };
  }
  if (!allowHttp(target, method)) {
    return { error: `Grant net.fetch for ${target.origin}` };
  }
  let headers;
  if (req.headers && req.headers.length) {
    headers = new Headers();
    for (const [name, value] of req.headers) {
      const lower = String(name).toLowerCase();
      if (FORBIDDEN_HEADER.test(lower)) {
        return { error: `The browser forbids the \`${name}\` request header` };
      }
      if (METHOD_OVERRIDE_HEADER.test(lower)) {
        for (const part of String(value).split(',')) {
          const ov = part.trim().toUpperCase();
          if (!ov) continue;
          if (FORBIDDEN_METHOD.test(ov)) {
            return { error: `The browser forbids the \`${name}\` request header` };
          }
          if (!allowHttp(target, ov)) {
            return { error: `Grant net.fetch for ${target.origin} (${ov})` };
          }
        }
      }
      try {
        if (/[\0-\x08\n-\x1f\x7f]/.test(value)) throw 0;
        headers.append(name, value);
      } catch {
        return { error: `Invalid request header \`${name}\`` };
      }
    }
  }
  return { target, method, headers };
}

/**
 * Browser networking service for compiled WebAssembly app libraries.
 * Supports streaming `fetch` replies (no 16 MiB cap), streaming uploads (`ReadableStream` with
 * `duplex: 'half'`), direct OPFS file upload/download, and browser `WebSocket`s.
 */
export function createWebNetService({ allowHttp = () => false, allowWs = () => false } = {}) {
  return (replies, opfs) => {
    const httpActive = new Map();
    const wsActive = new Map();

    const httpKey = (t) => `${t.opening}:${t.request}`;
    const wsKey = (t) => `${t.opening}:${t.socket}`;

    function clearTimer(entry) {
      if (entry.timer !== null) {
        clearTimeout(entry.timer);
        entry.timer = null;
      }
    }

    function sendChunkQueue(entry) {
      while (!entry.closed && entry.credits > 0 && entry.pendingChunks.length > 0) {
        const next = entry.pendingChunks.shift();
        entry.credits -= 1;
        const done = entry.eof && entry.pendingChunks.length === 0;
        replies.giveHttpEvent(entry.token, { kind: 'chunk', bytes: next, done });
        if (done) {
          entry.closed = true;
          clearTimer(entry);
          httpActive.delete(entry.key);
          return;
        }
      }
      if (!entry.closed && entry.eof && entry.pendingChunks.length === 0 && entry.credits > 0) {
        entry.closed = true;
        clearTimer(entry);
        httpActive.delete(entry.key);
        replies.giveHttpEvent(entry.token, { kind: 'chunk', bytes: null, done: true });
        return;
      }
      if (!entry.closed && entry.credits > 0 && !entry.reading && entry.reader) {
        pumpReader(entry);
      }
    }

    function pumpReader(entry) {
      entry.reading = true;
      entry.reader.read().then(
        ({ done, value }) => {
          entry.reading = false;
          if (entry.closed) return;
          if (done) {
            entry.eof = true;
            sendChunkQueue(entry);
            return;
          }
          const bytes = asBytes(value);
          for (let off = 0; off < bytes.byteLength; off += MAX_STREAM_CHUNK) {
            entry.pendingChunks.push(bytes.subarray(off, Math.min(bytes.byteLength, off + MAX_STREAM_CHUNK)));
          }
          sendChunkQueue(entry);
        },
        (err) => {
          entry.reading = false;
          if (entry.closed) return;
          entry.closed = true;
          clearTimer(entry);
          httpActive.delete(entry.key);
          replies.giveHttpEvent(entry.token, {
            kind: 'failed',
            reason: entry.timedOut ? 'The request timed out.' : String(err?.message ?? err),
          });
        },
      );
    }

    function drainWs(entry) {
      while (!entry.closed && entry.credits > 0 && entry.queue.length > 0) {
        const msg = entry.queue.shift();
        entry.credits -= 1;
        replies.giveWsEvent(entry.token, { kind: 'message', msgKind: msg.msgKind, payload: msg.payload });
      }
    }

    return {
      // Legacy buffered send (used by C/Kotlin or older carriers; capped at 16 MiB by single view).
      send(token, req) {
        const checked = validateHttpRequest(req, allowHttp);
        if (checked.error) {
          replies.give(token, { ok: false, reason: checked.error });
          return;
        }
        const key = httpKey(token);
        const ac = new AbortController();
        const entry = { key, token, ac, timer: null, timedOut: false, closed: false };
        if (typeof req.timeout === 'number' && req.timeout > 0) {
          entry.timer = setTimeout(() => {
            entry.timedOut = true;
            ac.abort();
          }, req.timeout);
        }
        httpActive.set(key, entry);
        const body = req.body && req.body.byteLength ? req.body : undefined;
        fetch(checked.target, {
          method: checked.method,
          headers: checked.headers,
          body,
          credentials: 'omit',
          redirect: 'error',
          signal: ac.signal,
        })
          .then(async (res) => {
            const bytes = new Uint8Array(await res.arrayBuffer());
            clearTimer(entry);
            if (httpActive.delete(key)) {
              replies.give(token, { ok: true, status: res.status, headers: [...res.headers], body: bytes });
            }
          })
          .catch((err) => {
            clearTimer(entry);
            if (httpActive.delete(key)) {
              replies.give(token, {
                ok: false,
                reason: entry.timedOut ? 'The request timed out.' : String(err?.message ?? err),
              });
            }
          });
      },

      async httpOpen(token, req) {
        const checked = validateHttpRequest(req, allowHttp);
        if (checked.error) {
          replies.giveHttpEvent(token, { kind: 'failed', reason: checked.error });
          return;
        }
        const key = httpKey(token);
        const ac = new AbortController();
        const entry = {
          key,
          token,
          ac,
          timer: null,
          timedOut: false,
          closed: false,
          credits: 1,
          reading: false,
          eof: false,
          reader: null,
          pendingChunks: [],
          uploadCtrl: null,
          uploadQueue: [],
          uploadEof: false,
        };
        if (typeof req.timeout === 'number' && req.timeout > 0) {
          entry.timer = setTimeout(() => {
            entry.timedOut = true;
            ac.abort();
          }, req.timeout);
        }
        httpActive.set(key, entry);

        const init = {
          method: checked.method,
          headers: checked.headers,
          credentials: 'omit',
          redirect: 'error',
          signal: ac.signal,
        };
        try {
          if (req.body.kind === 1 && req.body.bytes && req.body.bytes.byteLength > 0) {
            init.body = req.body.bytes;
          } else if (req.body.kind === 2) {
            init.duplex = 'half';
            init.body = new ReadableStream({
              start(controller) {
                entry.uploadCtrl = controller;
              },
              pull(controller) {
                if (entry.uploadQueue.length > 0) {
                  controller.enqueue(entry.uploadQueue.shift());
                  if (entry.uploadEof && entry.uploadQueue.length === 0) controller.close();
                  return;
                }
                if (entry.uploadEof) {
                  controller.close();
                  return;
                }
                if (!entry.closed) {
                  replies.giveHttpEvent(token, { kind: 'body_want', maxBytes: UPLOAD_WANT_BYTES });
                }
              },
              cancel() {
                entry.uploadCtrl = null;
              },
            });
          } else if (req.body.kind === 3) {
            init.body = await opfs.openReadBlob(req.body.path, req.body.start, req.body.length);
          }
          if (entry.closed) return;

          const res = await fetch(checked.target, init);
          if (entry.closed) {
            res.body?.cancel?.().catch(() => {});
            return;
          }
          replies.giveHttpEvent(token, { kind: 'head', status: res.status, headers: [...res.headers] });

          if (req.response.kind === 1) {
            const writable = await opfs.openWritable(req.response.path);
            let written = 0;
            try {
              if (res.body) {
                const reader = res.body.getReader();
                entry.reader = reader;
                for (;;) {
                  const { done, value } = await reader.read();
                  if (entry.closed) {
                    await writable.abort();
                    return;
                  }
                  if (done) break;
                  const b = asBytes(value);
                  await writable.write(b);
                  written += b.byteLength;
                }
              }
              await writable.close();
              clearTimer(entry);
              if (!entry.closed && httpActive.delete(key)) {
                entry.closed = true;
                replies.giveHttpEvent(token, { kind: 'file_done', bytesWritten: written });
              }
            } catch (err) {
              await writable.abort().catch(() => {});
              throw err;
            }
            return;
          }

          if (!res.body) {
            const bytes = new Uint8Array(await res.arrayBuffer());
            if (entry.closed) return;
            for (let off = 0; off < bytes.byteLength; off += MAX_STREAM_CHUNK) {
              entry.pendingChunks.push(bytes.subarray(off, Math.min(bytes.byteLength, off + MAX_STREAM_CHUNK)));
            }
            entry.eof = true;
            sendChunkQueue(entry);
            return;
          }
          entry.reader = res.body.getReader();
          sendChunkQueue(entry);
        } catch (err) {
          clearTimer(entry);
          if (!entry.closed && httpActive.delete(key)) {
            entry.closed = true;
            replies.giveHttpEvent(token, {
              kind: 'failed',
              reason: entry.timedOut ? 'The request timed out.' : String(err?.message ?? err),
            });
          }
        }
      },

      httpRead(token) {
        const entry = httpActive.get(httpKey(token));
        if (!entry || entry.closed) return;
        entry.credits += 1;
        sendChunkQueue(entry);
      },

      httpBodyChunk(token, bytes, eof) {
        const entry = httpActive.get(httpKey(token));
        if (!entry || entry.closed) return;
        const ctrl = entry.uploadCtrl;
        if (bytes && bytes.byteLength > 0) {
          if (ctrl && entry.uploadQueue.length === 0) {
            try {
              ctrl.enqueue(bytes);
            } catch {}
          } else {
            entry.uploadQueue.push(bytes);
          }
        } else if (!eof) {
          replies.giveHttpEvent(token, { kind: 'body_want', maxBytes: UPLOAD_WANT_BYTES });
        }
        if (eof) {
          entry.uploadEof = true;
          if (ctrl && entry.uploadQueue.length === 0) {
            try {
              ctrl.close();
            } catch {}
          }
        }
      },

      stop(token) {
        const key = httpKey(token);
        const entry = httpActive.get(key);
        if (!entry) return;
        entry.closed = true;
        httpActive.delete(key);
        clearTimer(entry);
        try {
          entry.uploadCtrl?.error?.(new Error('cancelled'));
        } catch {}
        entry.reader?.cancel?.().catch(() => {});
        entry.ac.abort();
      },

      wsConnect(token, req) {
        let target;
        try {
          target = new URL(req.url, globalThis.location?.href);
        } catch {
          replies.giveWsEvent(token, { kind: 'failed', reason: `Invalid WebSocket URL: ${req.url}` });
          return;
        }
        if (target.protocol !== 'ws:' && target.protocol !== 'wss:') {
          replies.giveWsEvent(token, { kind: 'failed', reason: `Unsupported WebSocket scheme: ${target.protocol}` });
          return;
        }
        if (!allowWs(target)) {
          replies.giveWsEvent(token, { kind: 'failed', reason: `Grant net.websocket for ${target.origin}` });
          return;
        }
        if (req.headers && req.headers.length > 0) {
          replies.giveWsEvent(token, { kind: 'failed', reason: WEB_REFUSAL_WS_HEADERS });
          return;
        }
        if (typeof WebSocket !== 'function') {
          replies.giveWsEvent(token, { kind: 'failed', reason: 'WebSocket is not available in this environment.' });
          return;
        }
        const key = wsKey(token);
        let ws;
        try {
          ws = req.protocols && req.protocols.length > 0
            ? new WebSocket(target.href, req.protocols)
            : new WebSocket(target.href);
        } catch (err) {
          replies.giveWsEvent(token, { kind: 'failed', reason: String(err?.message ?? err) });
          return;
        }
        ws.binaryType = 'arraybuffer';
        const entry = { key, token, ws, opened: false, closed: false, credits: 0, queue: [] };
        wsActive.set(key, entry);

        ws.addEventListener('open', () => {
          if (entry.closed) return;
          entry.opened = true;
          replies.giveWsEvent(token, { kind: 'opened', protocol: ws.protocol || '', headers: [] });
        });
        ws.addEventListener('message', async (ev) => {
          if (entry.closed) return;
          let msgKind;
          let payload;
          if (typeof ev.data === 'string') {
            msgKind = 1;
            payload = new TextEncoder().encode(ev.data);
          } else if (ev.data instanceof ArrayBuffer) {
            msgKind = 2;
            payload = new Uint8Array(ev.data);
          } else if (ev.data && typeof ev.data.arrayBuffer === 'function') {
            msgKind = 2;
            payload = new Uint8Array(await ev.data.arrayBuffer());
          } else {
            return;
          }
          if (entry.closed) return;
          entry.queue.push({ msgKind, payload });
          drainWs(entry);
        });
        ws.addEventListener('error', () => {
          if (entry.closed || entry.opened) return;
          entry.closed = true;
          wsActive.delete(key);
          replies.giveWsEvent(token, { kind: 'failed', reason: 'WebSocket connection failed' });
        });
        ws.addEventListener('close', (ev) => {
          if (entry.closed) return;
          entry.closed = true;
          wsActive.delete(key);
          if (!entry.opened) {
            replies.giveWsEvent(token, { kind: 'failed', reason: ev.reason || `WebSocket closed (${ev.code})` });
          } else {
            replies.giveWsEvent(token, {
              kind: 'closed',
              code: ev.code || 1005,
              reason: ev.reason || '',
              clean: Boolean(ev.wasClean),
            });
          }
        });
      },

      wsSend(token, seq, msgKind, payload) {
        const entry = wsActive.get(wsKey(token));
        if (!entry || entry.closed) {
          replies.giveWsEvent(token, { kind: 'sent', seq, ok: false, reason: 'socket is closed' });
          return;
        }
        if (msgKind === 3 || msgKind === 4) {
          replies.giveWsEvent(token, { kind: 'sent', seq, ok: false, reason: WEB_REFUSAL_WS_PING });
          return;
        }
        try {
          if (msgKind === 1) {
            const text = payload ? new TextDecoder('utf-8', { fatal: true }).decode(payload) : '';
            entry.ws.send(text);
          } else {
            entry.ws.send(payload ?? new Uint8Array(0));
          }
          replies.giveWsEvent(token, { kind: 'sent', seq, ok: true, reason: '' });
        } catch (err) {
          replies.giveWsEvent(token, { kind: 'sent', seq, ok: false, reason: String(err?.message ?? err) });
        }
      },

      wsRead(token, credits) {
        const entry = wsActive.get(wsKey(token));
        if (!entry || entry.closed) return;
        entry.credits += credits;
        drainWs(entry);
      },

      wsClose(token, code, reason) {
        const entry = wsActive.get(wsKey(token));
        if (!entry || entry.closed) return;
        try {
          if (code === 0) entry.ws.close();
          else entry.ws.close(code, reason || '');
        } catch {
          try {
            entry.ws.close();
          } catch {}
        }
      },

      wsDrop(token) {
        const key = wsKey(token);
        const entry = wsActive.get(key);
        if (!entry) return;
        entry.closed = true;
        wsActive.delete(key);
        try {
          entry.ws.close();
        } catch {}
      },
    };
  };
}
