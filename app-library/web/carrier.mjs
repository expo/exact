// Runs one plain WebAssembly app library for one session, in turns (LLP 1279 D1, D2; LLP 1279.000 D3).

const VERSION = 1;
const LIBRARY_SIZE = 40;
const VIEW_SIZE = 16;
const BATCH_SIZE = 16;
const HOST_SIZE = 16;

const LIMIT_RECORDS = 4096;
const LIMIT_BYTES = 16 << 20;
const LIMIT_KEPT = 256 << 20;
const DEEPEST = 64;

const EXPORT_SOURCE = 1;
const EXPORT_FUNCTION = 2;

const EVENT_OPENED = 1;
const EVENT_CALL = 2;
const EVENT_DROPPED = 3;
const EVENT_REPLY = 4;
const EVENT_REPLY_FAILED = 5;
const EVENT_KEPT = 6;

const WORK_ANSWER = 1;
const WORK_FAIL = 2;
const WORK_SEND = 3;
const WORK_KEEP = 4;
const WORK_RELEASE = 5;
const WORK_AGAIN = 6;
const WORK_REOPEN = 7;

const TAG_NUMBER = 0;
const TAG_BOOL = 1;
const TAG_TEXT = 2;
const TAG_UNIT = 3;
const TAG_NONE = 4;
const TAG_SOME = 5;
const TAG_LIST = 6;
const TAG_RECORD = 7;

const REQUIRED_EXPORTS = [
  ['memory', 'memory'],
  ['exact_library', 'function'],
  ['exact_reserve', 'function'],
  ['exact_open', 'function'],
  ['exact_turn', 'function'],
  ['exact_release', 'function'],
  ['exact_close', 'function'],
];

const UTF8_DECODE = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
const UTF8_ENCODE = new TextEncoder();

/** Why a call has no answer. `unknown` is true when a write may have happened. */
export class LibraryFailure extends Error {
  constructor(kind, message, code = null) {
    super(message);
    this.name = 'LibraryFailure';
    this.kind = kind;
    this.code = code;
    this.unknown = kind === 'unknown';
  }
}

const align8 = (n) => Math.ceil(n / 8) * 8;

function asBytes(input) {
  if (input instanceof Uint8Array) return input;
  if (ArrayBuffer.isView(input)) {
    return new Uint8Array(input.buffer, input.byteOffset, input.byteLength);
  }
  if (input instanceof ArrayBuffer) return new Uint8Array(input);
  throw new TypeError('expected bytes as a Uint8Array');
}

function isWhole(n) {
  return typeof n === 'number' && Number.isFinite(n) && n >= 0 && n < 9e15 && Math.trunc(n) === n;
}

/** Plan value writer for event batches. */
class Writer {
  constructor(capacity = 256) {
    this.buf = new Uint8Array(capacity);
    this.view = new DataView(this.buf.buffer);
    this.length = 0;
  }

  ensure(extra) {
    const need = this.length + extra;
    if (need <= this.buf.byteLength) return;
    let cap = this.buf.byteLength;
    while (cap < need) cap *= 2;
    const grown = new Uint8Array(cap);
    grown.set(this.buf.subarray(0, this.length));
    this.buf = grown;
    this.view = new DataView(this.buf.buffer);
  }

  number(v) {
    this.ensure(9);
    this.buf[this.length++] = TAG_NUMBER;
    this.view.setFloat64(this.length, v, true);
    this.length += 8;
  }

  bool(v) {
    this.ensure(2);
    this.buf[this.length++] = TAG_BOOL;
    this.buf[this.length++] = v ? 1 : 0;
  }

  text(s) {
    const bytes = UTF8_ENCODE.encode(s);
    this.ensure(5 + bytes.byteLength);
    this.buf[this.length++] = TAG_TEXT;
    this.view.setUint32(this.length, bytes.byteLength, true);
    this.length += 4;
    this.buf.set(bytes, this.length);
    this.length += bytes.byteLength;
  }

  list(count) {
    this.ensure(5);
    this.buf[this.length++] = TAG_LIST;
    this.view.setUint32(this.length, count, true);
    this.length += 4;
  }

  raw(bytes) {
    this.ensure(bytes.byteLength);
    this.buf.set(bytes, this.length);
    this.length += bytes.byteLength;
  }
}

/** Validates and decodes values in the plan's encoding (matches `exact-plan`). */
class Reader {
  constructor(bytes) {
    this.bytes = bytes;
    this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    this.at = 0;
  }

  left() {
    return this.bytes.byteLength - this.at;
  }

  u8() {
    if (this.at >= this.bytes.byteLength) throw new Error('truncated value');
    return this.bytes[this.at++];
  }

  u32() {
    if (this.left() < 4) throw new Error('truncated count');
    const v = this.view.getUint32(this.at, true);
    this.at += 4;
    return v;
  }

  f64() {
    if (this.left() < 8) throw new Error('truncated number');
    const v = this.view.getFloat64(this.at, true);
    this.at += 8;
    if (!Number.isFinite(v)) throw new Error('non-finite number');
    return v;
  }

  text() {
    const len = this.u32();
    if (len > this.left()) throw new Error('truncated text');
    const slice = this.bytes.subarray(this.at, this.at + len);
    this.at += len;
    return UTF8_DECODE.decode(slice);
  }

  /** Validates one value without constructing JS objects, returning its exact encoded bytes. */
  sliceValue(depth = 0) {
    const start = this.at;
    this.skip(depth);
    return this.bytes.slice(start, this.at);
  }

  skip(depth = 0) {
    if (depth > DEEPEST) throw new Error('value too deep');
    const tag = this.u8();
    switch (tag) {
      case TAG_NUMBER:
        this.f64();
        return;
      case TAG_BOOL:
        this.u8();
        return;
      case TAG_TEXT:
        this.text();
        return;
      case TAG_UNIT:
      case TAG_NONE:
        return;
      case TAG_SOME:
        this.skip(depth + 1);
        return;
      case TAG_LIST:
      case TAG_RECORD: {
        const count = this.u32();
        if (count > this.left()) throw new Error('truncated container');
        for (let i = 0; i < count; i++) this.skip(depth + 1);
        return;
      }
      default:
        throw new Error(`unknown value tag ${tag}`);
    }
  }
}

class Events {
  constructor() {
    this.count = 0;
    this.writer = new Writer();
    this.writer.list(0);
    this.views = [];
    this.viewMap = new Map();
  }

  isEmpty() {
    return this.count === 0;
  }

  isFull() {
    return this.count >= LIMIT_RECORDS;
  }

  begin(kind, fields) {
    this.count++;
    this.writer.list(fields + 1);
    this.writer.number(kind);
  }

  addView(handle, bytes) {
    const place = this.views.length;
    this.writer.number(place);
    this.views.push([handle, bytes]);
    this.viewMap.set(handle, bytes);
  }

  opened(afterFailure) {
    this.begin(EVENT_OPENED, 1);
    this.writer.bool(afterFailure);
  }

  call(id, source, args, tables) {
    this.begin(EVENT_CALL, 4);
    this.writer.number(id);
    this.writer.text(source);
    this.writer.raw(args);
    this.writer.list(tables.length);
    for (const [handle, bytes] of tables) this.addView(handle, bytes);
  }

  dropped(id) {
    this.begin(EVENT_DROPPED, 1);
    this.writer.number(id);
  }

  reply(request, reply, handle) {
    if (reply.ok) {
      const headers = reply.headers ?? [];
      this.begin(EVENT_REPLY, 4);
      this.writer.number(request);
      this.writer.number(reply.status);
      this.writer.list(headers.length);
      for (const [name, value] of headers) {
        this.writer.list(2);
        this.writer.text(String(name));
        this.writer.text(String(value));
      }
      this.addView(handle, asBytes(reply.body));
    } else {
      this.begin(EVENT_REPLY_FAILED, 2);
      this.writer.number(request);
      this.writer.text(String(reply.reason));
    }
  }

  kept(handle, ok) {
    this.begin(EVENT_KEPT, 2);
    this.writer.number(Number(handle));
    this.writer.bool(ok);
  }

  viewed(handle) {
    return this.viewMap.get(handle);
  }

  recordsBytes() {
    this.writer.view.setUint32(1, this.count, true);
    return this.writer.buf.subarray(0, this.writer.length);
  }
}

function decodeExports(bytes) {
  const reader = new Reader(bytes);
  try {
    if (reader.u8() !== TAG_LIST) return null;
    const count = reader.u32();
    if (count > reader.left()) return null;
    const result = new Array(count);
    for (let i = 0; i < count; i++) {
      if (reader.u8() !== TAG_LIST || reader.u32() !== 3) return null;
      if (reader.u8() !== TAG_NUMBER) return null;
      const kind = reader.f64();
      let isFunction;
      if (kind === EXPORT_SOURCE) isFunction = false;
      else if (kind === EXPORT_FUNCTION) isFunction = true;
      else return null;
      if (reader.u8() !== TAG_TEXT) return null;
      const name = reader.text();
      if (reader.u8() !== TAG_TEXT) return null;
      const digest = reader.text();
      result[i] = Object.freeze({ function: isFunction, name, digest });
    }
    return reader.left() === 0 ? Object.freeze(result) : null;
  } catch {
    return null;
  }
}

function decodeWork(records, views) {
  if (records.byteLength === 0) return [];
  const reader = new Reader(records);
  if (reader.u8() !== TAG_LIST) throw new Error('the work is not a list');
  const count = reader.u32();
  if (count > LIMIT_RECORDS) throw new Error('too many records');
  if (count > reader.left()) throw new Error('truncated work');
  const out = new Array(count);
  const expectWhole = () => {
    if (reader.u8() !== TAG_NUMBER) throw new Error('expected a whole number');
    const n = reader.f64();
    if (!isWhole(n)) throw new Error('expected a whole number');
    return n;
  };
  const expectText = () => {
    if (reader.u8() !== TAG_TEXT) throw new Error('expected text');
    return reader.text();
  };
  for (let i = 0; i < count; i++) {
    if (reader.u8() !== TAG_LIST) throw new Error('a record is not a list');
    const fields = reader.u32();
    if (fields === 0) throw new Error('empty record');
    const kind = expectWhole();
    switch (kind) {
      case WORK_ANSWER:
        if (fields !== 3) throw new Error('wrong answer record');
        out[i] = { kind, call: expectWhole(), value: reader.sliceValue(2) };
        break;
      case WORK_FAIL:
        if (fields !== 4) throw new Error('wrong fail record');
        out[i] = { kind, call: expectWhole(), code: expectText(), message: expectText() };
        break;
      case WORK_SEND: {
        if (fields !== 7) throw new Error('wrong send record');
        const call = expectWhole();
        const request = expectWhole();
        const method = expectText();
        const url = expectText();
        if (reader.u8() !== TAG_LIST) throw new Error('wrong headers list');
        const headerCount = reader.u32();
        if (headerCount > reader.left()) throw new Error('truncated headers');
        const headers = [];
        for (let j = 0; j < headerCount; j++) {
          if (reader.u8() !== TAG_LIST || reader.u32() !== 2) {
            throw new Error('wrong header pair');
          }
          headers.push([expectText(), expectText()]);
        }
        const optTag = reader.u8();
        let body = null;
        if (optTag === TAG_SOME) {
          const place = expectWhole();
          if (place >= views.length) throw new Error('view index out of range');
          body = views[place];
        } else if (optTag !== TAG_NONE) {
          throw new Error('wrong body option');
        }
        out[i] = { kind, call, request, requestObj: { method, url, headers, body } };
        break;
      }
      case WORK_KEEP:
        if (fields !== 2) throw new Error('wrong keep record');
        out[i] = { kind, handle: BigInt(expectWhole()) };
        break;
      case WORK_RELEASE:
        if (fields !== 2) throw new Error('wrong release record');
        out[i] = { kind, handle: BigInt(expectWhole()) };
        break;
      case WORK_AGAIN:
        if (fields !== 1) throw new Error('wrong again record');
        out[i] = { kind };
        break;
      case WORK_REOPEN:
        if (fields !== 1) throw new Error('wrong reopen record');
        out[i] = { kind };
        break;
      default:
        throw new Error(`unknown work kind ${kind}`);
    }
  }
  if (reader.left() !== 0) throw new Error('trailing bytes in work');
  return out;
}

/** Reserves `length` bytes aligned to 8 in `instance` memory; returns 0 if refused. */
function reserve(instance, length) {
  if (length < 0 || length > 0x7fffffff) return 0;
  const ptr = instance.exports.exact_reserve(length) >>> 0;
  const buf = instance.exports.memory.buffer;
  if (ptr === 0 || (ptr & 7) !== 0 || ptr + length > buf.byteLength) return 0;
  return ptr;
}

function checkModuleShape(module) {
  if (!(module instanceof WebAssembly.Module)) {
    throw new TypeError('expected a WebAssembly.Module');
  }
  for (const imp of WebAssembly.Module.imports(module)) {
    if (imp.module !== 'exact' || imp.kind !== 'function' || (imp.name !== 'wake' && imp.name !== 'read')) {
      throw new Error(`disallowed WebAssembly import ${imp.module}.${imp.name} (${imp.kind})`);
    }
  }
  const exportKinds = new Map();
  for (const exp of WebAssembly.Module.exports(module)) {
    exportKinds.set(exp.name, exp.kind);
  }
  for (const [name, kind] of REQUIRED_EXPORTS) {
    if (exportKinds.get(name) !== kind) {
      throw new Error(`the library does not export ${kind} ${name}`);
    }
  }
  return exportKinds;
}

function isBrowserLibrary(module) {
  return module !== null && typeof module === 'object' && typeof module.instantiate === 'function';
}

function checkBrowserExports(exports) {
  if (!exports || typeof exports !== 'object') {
    throw new TypeError('expected browser library instantiate() to return { exports }');
  }
  const exportKinds = new Map();
  for (const [name, value] of Object.entries(exports)) {
    if (value instanceof WebAssembly.Memory) exportKinds.set(name, 'memory');
    else if (typeof value === 'function') exportKinds.set(name, 'function');
  }
  for (const [name, kind] of REQUIRED_EXPORTS) {
    if (exportKinds.get(name) !== kind) {
      throw new Error(`the library does not export ${kind} ${name}`);
    }
  }
  return exportKinds;
}

function instantiateModule(module, imports) {
  return isBrowserLibrary(module)
    ? module.instantiate(imports)
    : new WebAssembly.Instance(module, imports);
}

function inspectModule(module) {
  const inert = { exact: { wake() {}, read() { return 1; } } };
  let exportKinds;
  let instance;
  if (isBrowserLibrary(module)) {
    instance = module.instantiate(inert);
    exportKinds = checkBrowserExports(instance.exports);
  } else {
    exportKinds = checkModuleShape(module);
    instance = new WebAssembly.Instance(module, inert);
  }
  const ptr = instance.exports.exact_library() >>> 0;
  const buf = instance.exports.memory.buffer;
  if (ptr === 0 || (ptr & 3) !== 0 || ptr + LIBRARY_SIZE > buf.byteLength) {
    throw new Error('the library gave no valid table');
  }
  const dv = new DataView(buf);
  const version = dv.getUint32(ptr, true);
  const size = dv.getUint32(ptr + 4, true);
  if (version !== VERSION || size !== LIBRARY_SIZE) {
    throw new Error(
      `the library has version ${version} of the interface in ${size} bytes, and this build of Exact has version ${VERSION} in ${LIBRARY_SIZE} bytes`,
    );
  }
  const exportsPtr = dv.getUint32(ptr + 8, true);
  const exportsLen = dv.getUint32(ptr + 12, true);
  const functionCount = dv.getUint32(ptr + 20, true);
  if (exportsPtr === 0 || exportsLen > LIMIT_BYTES || exportsPtr + exportsLen > buf.byteLength) {
    throw new Error('the library gave no exports');
  }
  const exportsBytes = new Uint8Array(buf, exportsPtr, exportsLen).slice();
  const exports = decodeExports(exportsBytes);
  if (!exports) throw new Error("the library's exports do not decode");
  const functions = exports.filter((entry) => entry.function);
  if (functions.length !== functionCount) {
    throw new Error(`the library exports ${functions.length} functions and gives ${functionCount}`);
  }
  for (const fn of functions) {
    const symbol = `exact_function_${fn.name}`;
    if (exportKinds.get(symbol) !== 'function') {
      throw new Error(`the library exports function ${fn.name} without ${symbol}`);
    }
  }
  return { exports, instance };
}

function copyWorkOut(memory, workPtr) {
  const buf = memory.buffer;
  if (workPtr + BATCH_SIZE > buf.byteLength) {
    return { error: 'work batch outside memory' };
  }
  const dv = new DataView(buf);
  const recData = dv.getUint32(workPtr, true);
  const recLen = dv.getUint32(workPtr + 4, true);
  const viewsData = dv.getUint32(workPtr + 8, true);
  const viewCount = dv.getUint32(workPtr + 12, true);

  let room = LIMIT_BYTES;
  if (recLen > room) return { error: 'too many bytes' };
  room -= recLen;
  let records;
  if (recLen === 0) {
    records = new Uint8Array(0);
  } else {
    if (recData === 0 || recData + recLen > buf.byteLength) {
      return { error: 'bytes outside memory' };
    }
    records = new Uint8Array(buf, recData, recLen).slice();
  }
  if (viewCount > LIMIT_RECORDS) return { error: 'too many views' };
  const views = new Array(viewCount);
  if (viewCount > 0) {
    const viewsBytes = viewCount * VIEW_SIZE;
    if (viewsData === 0 || (viewsData & 7) !== 0 || viewsData + viewsBytes > buf.byteLength) {
      return { error: 'views outside memory' };
    }
    for (let i = 0; i < viewCount; i++) {
      const off = viewsData + i * VIEW_SIZE;
      const handle = dv.getBigUint64(off, true);
      if (handle !== 0n) return { error: 'a view in work with a handle' };
      const vData = dv.getUint32(off + 8, true);
      const vLen = dv.getUint32(off + 12, true);
      if (vLen > room) return { error: 'too many bytes' };
      room -= vLen;
      if (vLen === 0) {
        views[i] = new Uint8Array(0);
      } else {
        if (vData === 0 || vData + vLen > buf.byteLength) {
          return { error: 'view bytes outside memory' };
        }
        views[i] = new Uint8Array(buf, vData, vLen).slice();
      }
    }
  }
  return { records, views };
}

/**
 * Starts one WebAssembly library for one session. The library opens at the first `ask`.
 * `services` is `(replies) => ({ send, stop })` or `{ send, stop }`.
 */
export function start(module, services) {
  const { exports: libraryExports, instance: initialDirect } = inspectModule(module);

  let directInstance = initialDirect;
  let nextCallId = 1;
  let openings = 0;
  let opening = null;
  let failed = false;
  let ended = null;
  let closed = false;
  let flushing = false;
  let scheduled = null;
  let channel = null;
  const inbox = [];

  const replies = {
    give(token, reply) {
      if (closed || !token) return;
      inbox.push({ type: 'reply', token, reply });
      scheduleMicrotask();
    },
  };

  const hostServices = typeof services === 'function'
    ? services(replies)
    : (services ?? { send() {}, stop() {} });

  function closeChannel() {
    if (!channel) return;
    channel.port1.onmessage = null;
    channel.port1.close();
    channel.port2.close();
    channel = null;
  }

  function scheduleMicrotask() {
    if (closed || flushing || scheduled !== null) return;
    scheduled = 'microtask';
    queueMicrotask(flush);
  }

  function scheduleMessage() {
    if (closed || scheduled !== null) return;
    scheduled = 'message';
    if (!channel) {
      channel = new MessageChannel();
      channel.port1.onmessage = () => {
        if (scheduled === 'message') flush();
      };
      channel.port1.unref?.();
      channel.port2.unref?.();
    }
    channel.port2.postMessage(null);
  }

  function isReady() {
    return opening !== null && (opening.again || !opening.events.isEmpty());
  }

  function flush() {
    scheduled = null;
    if (closed) return;
    flushing = true;
    try {
      while (inbox.length > 0) {
        take(inbox.shift());
        if (opening !== null && opening.events.isFull()) break;
      }
      if (isReady()) {
        runTurn();
      }
      if (closed) {
        closeSession('the session closed');
      }
    } finally {
      flushing = false;
    }
    if (!closed && (inbox.length > 0 || isReady())) {
      // Yield to the event loop between consecutive turns so macrotasks and close never starve.
      scheduleMessage();
    }
  }

  function take(message) {
    switch (message.type) {
      case 'ask':
        handleAsk(message);
        break;
      case 'drop':
        if (opening !== null) {
          const call = opening.calls.get(message.id);
          if (call && call.resolve !== null) {
            call.resolve = null;
            call.reject = null;
            opening.events.dropped(message.id);
            opening.dropped.add(message.id);
          }
        }
        break;
      case 'reply':
        if (
          opening !== null
          && opening.number === message.token.opening
          && opening.requests.delete(message.token.request)
        ) {
          opening.lastHandle += 1n;
          opening.events.reply(message.token.request, message.reply, opening.lastHandle);
        }
        break;
    }
  }

  function handleAsk(asked) {
    if (opening === null) {
      const error = openLibrary();
      if (error !== null) {
        asked.reject(new LibraryFailure('unavailable', error));
        return;
      }
    }
    const tables = asked.tables.map((bytes) => {
      opening.lastHandle += 1n;
      return [opening.lastHandle, bytes];
    });
    opening.events.call(asked.id, asked.source, asked.args, tables);
    opening.calls.set(asked.id, {
      resolve: asked.resolve,
      reject: asked.reject,
      wrote: false,
    });
  }

  function openLibrary() {
    if (ended !== null) return ended;
    const number = ++openings;
    const state = {
      number,
      instance: null,
      memory: null,
      app: 0,
      trapped: false,
      live: true,
      calls: new Map(),
      requests: new Map(),
      lastRequest: 0,
      lastHandle: 0n,
      kept: new Map(),
      keptBytes: 0,
      turnViews: null,
      events: new Events(),
      dropped: new Set(),
      again: false,
      afterFailure: failed,
      answered: false,
    };

    const imports = {
      exact: {
        wake(openingArg) {
          const target = BigInt.asUintN(64, openingArg);
          if (closed || opening === null || BigInt(opening.number) !== target) return;
          if (opening.again) return;
          opening.again = true;
          if (!flushing) scheduleMicrotask();
        },
        read(handleArg, fromArg, lengthArg, intoArg) {
          if (!state.live) return 1;
          const handle = BigInt.asUintN(64, handleArg);
          const data = state.turnViews?.get(handle) ?? state.kept.get(handle);
          if (!data) return 1;
          const start = fromArg >>> 0;
          const len = lengthArg >>> 0;
          const dst = intoArg >>> 0;
          if (start + len > data.byteLength) return 1;
          const mem = new Uint8Array(state.memory.buffer);
          if (dst + len > mem.byteLength) return 1;
          if (len > 0) mem.set(data.subarray(start, start + len), dst);
          return 0;
        },
      },
    };

    const failOpen = (why) => {
      state.live = false;
      if (failed) ended = why;
      failed = true;
      return why;
    };

    let instance;
    try {
      instance = instantiateModule(module, imports);
    } catch (err) {
      return failOpen(`the library could not start: ${err.message}`);
    }
    state.instance = instance;
    state.memory = instance.exports.memory;

    let hostPtr;
    try {
      hostPtr = reserve(instance, HOST_SIZE);
    } catch (err) {
      return failOpen(`the library trapped: ${err.message}`);
    }
    if (hostPtr === 0) return failOpen('the library reserved no memory');
    const dv = new DataView(state.memory.buffer);
    dv.setBigUint64(hostPtr, BigInt(number), true);
    dv.setUint32(hostPtr + 8, 0, true);
    dv.setUint32(hostPtr + 12, 0, true);

    let app;
    try {
      app = instance.exports.exact_open(hostPtr) >>> 0;
    } catch (err) {
      return failOpen(`the library trapped: ${err.message}`);
    }
    if (app === 0) return failOpen('the library could not start');

    state.app = app;
    state.events.opened(failed);
    opening = state;
    return null;
  }

  function checkWork(state, work, events) {
    const answered = new Set();
    const kept = new Set(state.kept.keys());
    let lastRequest = state.lastRequest;
    for (const item of work) {
      const waits = (id) => state.calls.has(id) && !answered.has(id);
      switch (item.kind) {
        case WORK_ANSWER:
        case WORK_FAIL:
          if (!waits(item.call)) return 'an answer to a call that does not wait';
          answered.add(item.call);
          break;
        case WORK_SEND:
          if (!waits(item.call)) return 'a request for a call that does not wait';
          if (item.request <= lastRequest) return 'the number of a request is used twice';
          lastRequest = item.request;
          break;
        case WORK_KEEP:
          if (events.viewed(item.handle) === undefined && !kept.has(item.handle)) {
            return 'it keeps a handle that it was not given';
          }
          kept.add(item.handle);
          break;
        case WORK_RELEASE:
          if (!kept.delete(item.handle)) return 'it releases a handle that it does not keep';
          break;
      }
    }
    return null;
  }

  function startWorkItem(state, item, events) {
    switch (item.kind) {
      case WORK_ANSWER: {
        state.answered = true;
        const call = state.calls.get(item.call);
        state.calls.delete(item.call);
        call?.resolve?.(item.value);
        break;
      }
      case WORK_FAIL: {
        state.answered = true;
        const call = state.calls.get(item.call);
        state.calls.delete(item.call);
        call?.reject?.(new LibraryFailure('app', item.message, item.code));
        break;
      }
      case WORK_SEND: {
        state.lastRequest = item.request;
        const call = state.calls.get(item.call);
        if (call.resolve === null) {
          state.events.reply(item.request, { ok: false, reason: 'nobody waits for this call any more' }, 0n);
          return;
        }
        const req = item.requestObj;
        const method = req.method.toUpperCase();
        if (method !== 'GET' && method !== 'HEAD') call.wrote = true;
        state.requests.set(item.request, item.call);
        hostServices.send({ opening: state.number, request: item.request }, req);
        break;
      }
      case WORK_KEEP: {
        const viewed = state.kept.has(item.handle) ? undefined : events.viewed(item.handle);
        const bytes = state.keptBytes + (viewed ? viewed.byteLength : 0);
        const fits = bytes <= LIMIT_KEPT;
        if (fits && viewed !== undefined) {
          state.kept.set(item.handle, viewed);
          state.keptBytes = bytes;
        }
        state.events.kept(item.handle, fits);
        break;
      }
      case WORK_RELEASE: {
        const table = state.kept.get(item.handle);
        if (table !== undefined) {
          state.kept.delete(item.handle);
          state.keptBytes -= table.byteLength;
        }
        break;
      }
      case WORK_AGAIN:
        state.again = true;
        break;
    }
  }

  function executeTurn(state, events) {
    const records = events.recordsBytes();
    const views = events.views;
    const total = BATCH_SIZE + BATCH_SIZE + views.length * VIEW_SIZE + records.byteLength;

    let base;
    try {
      base = reserve(state.instance, total);
    } catch (err) {
      state.trapped = true;
      return { error: `the library trapped: ${err.message}` };
    }
    if (base === 0) return { error: 'the library reserved no memory' };

    const buf = state.memory.buffer;
    const dv = new DataView(buf);
    const mem = new Uint8Array(buf);
    const eventsPtr = base;
    const workPtr = base + BATCH_SIZE;
    const viewsPtr = workPtr + BATCH_SIZE;
    const recordsPtr = viewsPtr + views.length * VIEW_SIZE;

    mem.set(records, recordsPtr);
    for (let i = 0; i < views.length; i++) {
      const [handle, bytes] = views[i];
      const off = viewsPtr + i * VIEW_SIZE;
      dv.setBigUint64(off, handle, true);
      dv.setUint32(off + 8, 0, true);
      dv.setUint32(off + 12, bytes.byteLength, true);
    }
    dv.setUint32(eventsPtr, recordsPtr, true);
    dv.setUint32(eventsPtr + 4, records.byteLength, true);
    dv.setUint32(eventsPtr + 8, views.length > 0 ? viewsPtr : 0, true);
    dv.setUint32(eventsPtr + 12, views.length, true);
    mem.fill(0, workPtr, workPtr + BATCH_SIZE);

    state.turnViews = events.viewMap;
    let code;
    try {
      code = state.instance.exports.exact_turn(state.app, eventsPtr, workPtr);
    } catch (err) {
      state.trapped = true;
      return { error: `the library trapped: ${err.message}` };
    } finally {
      state.turnViews = null;
    }
    if (code !== 0) {
      return { error: `the library failed with code ${code}` };
    }

    // Re-read memory.buffer after exact_turn in case linear memory grew.
    const copied = copyWorkOut(state.memory, workPtr);
    try {
      state.instance.exports.exact_release(state.app);
    } catch (err) {
      state.trapped = true;
      return { error: `the library trapped: ${err.message}` };
    }
    if (copied.error) {
      return { error: `the library's work was refused: ${copied.error}` };
    }
    let work;
    try {
      work = decodeWork(copied.records, copied.views);
    } catch (err) {
      return { error: `the library's work was refused: ${err.message}` };
    }
    const checkError = checkWork(state, work, events);
    if (checkError) {
      return { error: `the library's work was refused: ${checkError}` };
    }
    return { work };
  }

  function runTurn() {
    const state = opening;
    state.again = false;
    const events = state.events;
    state.events = new Events();
    const dropped = state.dropped;
    state.dropped = new Set();

    const result = executeTurn(state, events);
    if (result.error) {
      if (state.afterFailure && !state.answered) ended = result.error;
      failed = true;
      closeOpening(result.error);
      return;
    }

    const work = result.work;
    const reopen = work.some((item) => item.kind === WORK_REOPEN);
    for (const item of work) {
      if (closed) break;
      if (!reopen || item.kind === WORK_ANSWER || item.kind === WORK_FAIL) {
        startWorkItem(state, item, events);
      }
    }
    if (dropped.size > 0) {
      for (const id of dropped) state.calls.delete(id);
      for (const [request, callId] of [...state.requests.entries()]) {
        if (dropped.has(callId)) {
          state.requests.delete(request);
          hostServices.stop({ opening: state.number, request });
        }
      }
    }
    if (reopen) {
      failed = false;
      closeOpening('the app closed its library');
    }
  }

  function closeOpening(why) {
    const state = opening;
    if (state === null) return;
    opening = null;
    for (const request of state.requests.keys()) {
      hostServices.stop({ opening: state.number, request });
    }
    state.requests.clear();
    // Do not call exact_close on an instance that trapped.
    if (!state.trapped) {
      try {
        state.instance.exports.exact_close(state.app);
      } catch {
        // A trap while closing stays inside the library.
      }
    }
    state.live = false;
    state.kept.clear();
    state.keptBytes = 0;
    for (const call of state.calls.values()) {
      call.reject?.(new LibraryFailure(call.wrote ? 'unknown' : 'unavailable', why));
    }
    state.calls.clear();
  }

  function closeSession(why) {
    closed = true;
    scheduled = null;
    closeChannel();
    const droppedIds = new Set();
    for (const message of inbox) {
      if (message.type === 'drop') droppedIds.add(message.id);
    }
    if (opening !== null) {
      for (const id of droppedIds) {
        const call = opening.calls.get(id);
        if (call) {
          call.resolve = null;
          call.reject = null;
        }
      }
    }
    closeOpening(why);
    while (inbox.length > 0) {
      const message = inbox.shift();
      if (message.type === 'ask' && !droppedIds.has(message.id)) {
        message.reject(new LibraryFailure('unavailable', why));
      }
    }
  }

  function ensureDirectInstance() {
    if (directInstance !== null) return directInstance;
    const inert = { exact: { wake() {}, read() { return 1; } } };
    const instance = instantiateModule(module, inert);
    instance.exports.exact_library();
    directInstance = instance;
    return directInstance;
  }

  return {
    exports: libraryExports,

    offers(taken) {
      for (const want of taken) {
        const found = libraryExports.some(
          (entry) => entry.function === Boolean(want.function)
            && entry.name === want.name
            && entry.digest === want.digest,
        );
        if (!found) {
          throw new Error(`the library does not offer ${want.function ? 'function' : 'source'} ${want.name} (${want.digest})`);
        }
      }
    },

    function(name, digest) {
      const found = libraryExports.some(
        (entry) => entry.function && entry.name === name && entry.digest === digest,
      );
      if (!found) return null;
      const symbol = `exact_function_${name}`;
      return (views = [], outSize = 0) => {
        const instance = ensureDirectInstance();
        const byteViews = views.map(asBytes);
        const outAligned = align8(outSize);
        let total = byteViews.length * VIEW_SIZE + outAligned;
        for (const v of byteViews) total += align8(v.byteLength);

        let base;
        try {
          base = reserve(instance, total);
        } catch (err) {
          directInstance = null;
          throw new Error(`direct function ${name} trapped: ${err.message}`);
        }
        if (base === 0) throw new Error(`direct function ${name}: the library reserved no memory`);

        const memory = instance.exports.memory;
        const buf = memory.buffer;
        const dv = new DataView(buf);
        const mem = new Uint8Array(buf);
        const outPtr = base + byteViews.length * VIEW_SIZE;
        let dataPtr = outPtr + outAligned;
        const viewPtrs = new Array(byteViews.length);
        for (let i = 0; i < byteViews.length; i++) {
          const bytes = byteViews[i];
          const vPtr = base + i * VIEW_SIZE;
          viewPtrs[i] = vPtr;
          if (bytes.byteLength > 0) mem.set(bytes, dataPtr);
          dv.setBigUint64(vPtr, 1n, true);
          dv.setUint32(vPtr + 8, dataPtr, true);
          dv.setUint32(vPtr + 12, bytes.byteLength, true);
          dataPtr += align8(bytes.byteLength);
        }
        if (outSize > 0) mem.fill(0, outPtr, outPtr + outSize);

        let code;
        try {
          code = outSize > 0
            ? instance.exports[symbol](...viewPtrs, outPtr)
            : instance.exports[symbol](...viewPtrs);
        } catch (err) {
          directInstance = null;
          throw new Error(`direct function ${name} trapped: ${err.message}`);
        }
        if (code !== 0) {
          throw new Error(`direct function ${name} failed with code ${code}`);
        }
        if (outSize === 0) return new Uint8Array(0);
        // Re-read memory.buffer after the call in case memory grew.
        const outBuf = memory.buffer;
        if (outPtr + outSize > outBuf.byteLength) {
          throw new Error(`direct function ${name}: output outside memory`);
        }
        return new Uint8Array(outBuf, outPtr, outSize).slice();
      };
    },

    ask(source, args, tables = []) {
      const id = nextCallId++;
      const argsBytes = asBytes(args);
      const tableBytes = tables.map(asBytes);
      let resolve, reject;
      const promise = new Promise((res, rej) => {
        resolve = res;
        reject = rej;
      });
      promise.id = id;
      if (closed) {
        reject(new LibraryFailure('unavailable', 'the session closed'));
        return promise;
      }
      inbox.push({
        type: 'ask',
        id,
        source: String(source),
        args: argsBytes,
        tables: tableBytes,
        resolve,
        reject,
      });
      scheduleMicrotask();
      return promise;
    },

    drop(id) {
      if (closed) return;
      inbox.push({ type: 'drop', id });
      scheduleMicrotask();
    },

    close() {
      if (closed) return;
      if (flushing) {
        closed = true;
        return;
      }
      closeSession('the session closed');
    },
  };
}

const TABLE_META = Symbol('exact.table');
const DIRECT_ARG_SIZE = 16;
const DIRECT_SCRATCH_CAP = 256;

function writeIbsl(rows, sLo, sHi, stride, hasNull, cols, alloc) {
  if (!Array.isArray(rows)) throw new TypeError('expected an array of rows');
  const n = rows.length;
  const cLen = cols.length;
  let poolLen = 0;
  let ascii = 1;
  let enc = null;
  let hasStr = false;
  for (let c = 0; c < cLen; c++) {
    if (cols[c][1] === 5) {
      hasStr = true;
      break;
    }
  }
  if (hasStr) {
    for (let r = 0; r < n; r++) {
      const row = rows[r];
      if (row == null || typeof row !== 'object') throw new TypeError('expected record row');
      for (let c = 0; c < cLen; c++) {
        const col = cols[c];
        if (col[1] !== 5) continue;
        const v = row[col[0]];
        if (v == null) {
          if (!col[2]) throw new TypeError(`missing required field ${col[0]}`);
          continue;
        }
        if (typeof v !== 'string') throw new TypeError(`expected string for ${col[0]}`);
        let a = true;
        for (let k = 0; k < v.length; k++) {
          if (v.charCodeAt(k) >= 128) {
            a = false;
            break;
          }
        }
        if (a) {
          poolLen += v.length;
        } else {
          ascii = 0;
          const u = UTF8_ENCODE.encode(v);
          (enc ??= new Map()).set(r * cLen + c, u);
          poolLen += u.byteLength;
        }
      }
    }
  }
  const rowsOff = 64 + n * 24;
  const poolOff = rowsOff + n * stride;
  const total = Math.ceil((poolOff + poolLen) / 8) * 8;
  if (!Number.isFinite(total) || total > LIMIT_BYTES) {
    throw new RangeError('table exceeds 16 MiB limit');
  }
  const { buf, ptr, finish, abort } = alloc(total);
  try {
    const out = new Uint8Array(buf, ptr, total);
    out.fill(0);
    const dv = new DataView(buf, ptr, total);
    dv.setUint32(0, 0x4c534249, true);
    dv.setUint32(4, 1, true);
    dv.setUint32(8, sLo, true);
    dv.setUint32(12, sHi, true);
    dv.setUint32(16, 1, true);
    dv.setUint32(24, n, true);
    dv.setUint32(28, stride, true);
    dv.setUint32(32, ascii | (hasNull ? 4 : 0), true);
    dv.setUint32(36, 64, true);
    dv.setUint32(40, rowsOff, true);
    dv.setUint32(44, poolOff, true);
    dv.setUint32(48, poolLen, true);
    dv.setUint32(56, total, true);
    let pAt = 0;
    for (let r = 0; r < n; r++) {
      dv.setUint32(64 + r * 24 + 8, 1, true);
      const row = rows[r];
      if (row == null || typeof row !== 'object') throw new TypeError('expected record row');
      const base = rowsOff + r * stride;
      let nLo = 0;
      let nHi = 0;
      for (let c = 0; c < cLen; c++) {
        const [name, kind, nullable, off] = cols[c];
        const v = row[name];
        if (kind === 6) {
          if (nullable && v === null) {
            if (c < 32) nLo |= 1 << c;
            else nHi |= 1 << (c - 32);
          }
          continue;
        }
        if (v == null) {
          if (!nullable) throw new TypeError(`missing required field ${name}`);
          if (c < 32) nLo |= 1 << c;
          else nHi |= 1 << (c - 32);
          continue;
        }
        if (kind === 1) {
          if (typeof v !== 'number' || !Number.isFinite(v)) {
            throw new TypeError(`expected finite number for ${name}`);
          }
          dv.setFloat64(base + off, v, true);
        } else if (kind === 4) {
          if (typeof v !== 'boolean') throw new TypeError(`expected bool for ${name}`);
          dv.setUint32(base + off, v ? 1 : 0, true);
        } else if (kind === 5) {
          const u = enc?.get(r * cLen + c);
          if (u !== undefined) {
            const len = u.byteLength;
            dv.setUint32(base + off, pAt, true);
            dv.setUint32(base + off + 4, len, true);
            out.set(u, poolOff + pAt);
            pAt += len;
          } else {
            const len = v.length;
            dv.setUint32(base + off, pAt, true);
            dv.setUint32(base + off + 4, len, true);
            const dst = poolOff + pAt;
            for (let k = 0; k < len; k++) out[dst + k] = v.charCodeAt(k);
            pAt += len;
          }
        }
      }
      if (hasNull) {
        dv.setUint32(base, nLo >>> 0, true);
        dv.setUint32(base + 4, nHi >>> 0, true);
      }
    }
    return finish();
  } catch (err) {
    abort?.();
    throw err;
  }
}

/** Encodes a flat record list into a standalone IBSL v1 byte buffer for `ask(..., tables)`. */
export function encodeIbsl(rows, sLo, sHi, stride, hasNull, cols) {
  return writeIbsl(rows, sLo, sHi, stride, hasNull, cols, (total) => {
    const out = new Uint8Array(total);
    return { buf: out.buffer, ptr: 0, finish: () => out };
  });
}

function readDirectReturn(memory, outPtr, ret) {
  const dv = new DataView(memory.buffer);
  if (ret === 'N') return dv.getFloat64(outPtr, true);
  if (ret === 'B') return dv.getUint8(outPtr) !== 0;
  const obj = {};
  for (let i = 0; i < ret.fields.length; i++) {
    const [fieldName, kind, offset] = ret.fields[i];
    obj[fieldName] = kind === 'N'
      ? dv.getFloat64(outPtr + offset, true)
      : dv.getUint8(outPtr + offset) !== 0;
  }
  return obj;
}

/**
 * Opens one synchronous direct-function instance on the JS main thread (LLP 1279 D1, D4).
 * Tables are written once into linear memory via `exact_alloc` and reclaimed via `FinalizationRegistry`.
 * Never caches any view over `memory.buffer` so `memory.grow` stays safe.
 */
export function openDirect(module, imports = []) {
  const { exports: libraryExports, instance } = inspectModule(module);
  const byName = new Map();
  for (const entry of libraryExports) {
    if (entry.function) byName.set(entry.name, entry.digest);
  }
  for (const [name, digest] of imports) {
    const offered = byName.get(name);
    if (offered === undefined || typeof instance.exports[`exact_function_${name}`] !== 'function') {
      throw new Error(`app.ts imports direct function \`${name}\`, which app.rs does not offer.`);
    }
    if (offered !== digest) {
      throw new Error(`app.ts imports direct function \`${name}\` with other types than app.rs offers.`);
    }
  }
  if (
    typeof instance.exports.exact_alloc !== 'function'
    || typeof instance.exports.exact_free !== 'function'
  ) {
    throw new Error('the library does not export exact_alloc and exact_free');
  }

  const memory = instance.exports.memory;
  const exactAlloc = instance.exports.exact_alloc;
  const exactFree = instance.exports.exact_free;
  let live = true;
  let gen = 1;

  const scratchPtr = exactAlloc(DIRECT_SCRATCH_CAP) >>> 0;
  if (
    scratchPtr === 0
    || (scratchPtr & 7) !== 0
    || scratchPtr + DIRECT_SCRATCH_CAP > memory.buffer.byteLength
  ) {
    throw new RangeError('the library reserved no scratch memory');
  }

  const registry = typeof FinalizationRegistry === 'function'
    ? new FinalizationRegistry(({ ptr, len, g }) => {
      if (live && g === gen) exactFree(ptr, len);
    })
    : null;

  return {
    exports: libraryExports,
    memory,

    makeTable(sLo, sHi, stride, hasNull, cols, rows) {
      return writeIbsl(rows, sLo, sHi, stride, hasNull, cols, (total) => {
        if (!live) throw new Error('the library closed');
        const ptr = exactAlloc(total) >>> 0;
        const buf = memory.buffer;
        if (ptr === 0 || (ptr & 7) !== 0 || ptr + total > buf.byteLength) {
          throw new RangeError('the library reserved no memory for table');
        }
        const g = gen;
        return {
          buf,
          ptr,
          abort: () => {
            if (live && g === gen) exactFree(ptr, total);
          },
          finish: () => {
            const handle = Object.freeze({
              [TABLE_META]: { ptr, len: total, g, sLo, sHi },
            });
            registry?.register(handle, { ptr, len: total, g });
            return handle;
          },
        };
      });
    },

    bind(name, params, ret) {
      const fn = instance.exports[`exact_function_${name}`];
      if (typeof fn !== 'function') {
        throw new Error(`app.ts imports direct function \`${name}\`, which app.rs does not offer.`);
      }
      const pLen = params.length;
      const argBytes = pLen * DIRECT_ARG_SIZE;
      const outSize = ret === 'N' ? 8 : ret === 'B' ? 1 : ret.size;
      const outBytes = align8(outSize);
      const hasStrings = params.some((p) => p[0] === 'S');
      const useScratch = !hasStrings && argBytes + outBytes <= DIRECT_SCRATCH_CAP;

      return (...jsArgs) => {
        if (!live) throw new Error('the library closed');
        if (jsArgs.length !== pLen) {
          throw new TypeError(`direct function ${name} expects ${pLen} arguments, got ${jsArgs.length}`);
        }
        let base;
        let outPtr;
        let strBytes = null;
        if (useScratch) {
          base = scratchPtr;
          outPtr = base + argBytes;
        } else {
          let total = argBytes + outBytes;
          if (hasStrings) {
            strBytes = new Array(pLen);
            for (let i = 0; i < pLen; i++) {
              if (params[i][0] === 'S') {
                const v = jsArgs[i];
                if (typeof v !== 'string') throw new TypeError(`direct function ${name} expects a string argument`);
                const enc = UTF8_ENCODE.encode(v);
                strBytes[i] = enc;
                total += align8(enc.byteLength);
              }
            }
          }
          try {
            base = reserve(instance, total);
          } catch (err) {
            live = false;
            gen++;
            throw new Error(`direct function ${name} trapped: ${err.message}`);
          }
          if (base === 0) throw new Error(`direct function ${name}: the library reserved no memory`);
          outPtr = base + argBytes;
        }

        // Always take fresh views of `memory.buffer` before writing arguments.
        const buf = memory.buffer;
        const dv = new DataView(buf);
        const mem = hasStrings ? new Uint8Array(buf) : null;
        let strCursor = outPtr + outBytes;

        for (let i = 0; i < pLen; i++) {
          const p = params[i];
          const slot = base + i * DIRECT_ARG_SIZE;
          const v = jsArgs[i];
          switch (p[0]) {
            case 'T': {
              const meta = v && typeof v === 'object' ? v[TABLE_META] : null;
              if (!meta || meta.g !== gen) {
                throw new TypeError(`direct function ${name} expects a live table handle`);
              }
              if (meta.sLo !== p[1] || meta.sHi !== p[2]) {
                throw new TypeError(`direct function ${name} table schema mismatch`);
              }
              dv.setUint32(slot, 1, true);
              dv.setUint32(slot + 4, 0, true);
              dv.setUint32(slot + 8, meta.ptr, true);
              dv.setUint32(slot + 12, meta.len, true);
              break;
            }
            case 'N':
              if (typeof v !== 'number') {
                throw new TypeError(`direct function ${name} expects a number argument`);
              }
              dv.setFloat64(slot, v, true);
              break;
            case 'B':
              dv.setUint8(slot, v ? 1 : 0);
              break;
            case 'S': {
              const enc = strBytes[i];
              if (enc.byteLength > 0) mem.set(enc, strCursor);
              dv.setUint32(slot, strCursor, true);
              dv.setUint32(slot + 4, enc.byteLength, true);
              strCursor += align8(enc.byteLength);
              break;
            }
          }
        }

        let code;
        try {
          code = fn(base, outPtr);
        } catch (err) {
          live = false;
          gen++;
          throw new Error(`direct function ${name} trapped: ${err.message}`);
        }
        if (code !== 0) {
          throw new Error(`direct function ${name} failed with code ${code}`);
        }
        // Re-take a fresh view of `memory.buffer` after the call in case memory grew.
        return readDirectReturn(memory, outPtr, ret);
      };
    },

    close() {
      if (!live) return;
      live = false;
      gen++;
      try {
        exactFree(scratchPtr, DIRECT_SCRATCH_CAP);
      } catch {
        // Ignore teardown failures on a trapped instance.
      }
    },
  };
}
