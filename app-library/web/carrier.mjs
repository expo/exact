// Runs one plain WebAssembly app library for one session, in turns (LLP 1279 D1, D2; LLP 1279.000 D3).
import {
  Reader,
  WEB_REFUSAL_BACKGROUND,
  WEB_REFUSAL_LIFE_BG_TASK,
  WEB_REFUSAL_SECRETS,
  Writer,
  createOpfsStore,
  handleWebFileWork,
} from './services.mjs';

const LIBRARY_SIZE = 40;
const VIEW_SIZE = 16;
const BATCH_SIZE = 16;
const HOST_SIZE = 16;
const DEEPEST = 64;

// BEGIN GENERATED FROM app-library/tables/capabilities.toml (P15)
const VERSION = 1;
const SESSION = 0;
const LIMIT_RECORDS = 4096;
export const LIMIT_BYTES = 16777216;
const LIMIT_KEPT = 268435456;

const EXPORT_SOURCE = 1;
const EXPORT_FUNCTION = 2;

const EVENT_OPENED = 1;
const EVENT_CALL = 2;
const EVENT_DROPPED = 3;
const EVENT_REPLY = 4;
const EVENT_REPLY_FAILED = 5;
const EVENT_KEPT = 6;
const EVENT_CLOCK = 20;
const EVENT_TIMER_FIRED = 21;
const EVENT_LIFE = 22;
const EVENT_LIFE_TASK_RESULT = 23;
const EVENT_SECRET_RESULT = 24;
const EVENT_FILE_RESULT = 25;
const EVENT_FILE_CHANGED = 26;
const EVENT_BG_RESULT = 27;

const WORK_ANSWER = 1;
const WORK_FAIL = 2;
const WORK_SEND = 3;
const WORK_KEEP = 4;
const WORK_RELEASE = 5;
const WORK_AGAIN = 6;
const WORK_REOPEN = 7;
const WORK_TIMER_SET = 20;
const WORK_TIMER_CLEAR = 21;
const WORK_LIFE_BEGIN_TASK = 22;
const WORK_LIFE_END_TASK = 23;
const WORK_SECRET = 24;
const WORK_FILE = 25;
const WORK_BG = 27;

const TAG_NUMBER = 0;
const TAG_BOOL = 1;
const TAG_TEXT = 2;
const TAG_UNIT = 3;
const TAG_NONE = 4;
const TAG_SOME = 5;
const TAG_LIST = 6;
const TAG_RECORD = 7;

const LIFE_FOREGROUND = 1;
const LIFE_BACKGROUND = 2;
const LIFE_MEMORY_WARNING = 3;
const LIFE_TASK_EXPIRING = 4;

const SECRET_READ = 1;
const SECRET_WRITE = 2;
const SECRET_DELETE = 3;
const SECRET_KEY_MAKE = 4;
const SECRET_KEY_PUBLIC = 5;
const SECRET_KEY_SIGN = 6;
const SECRET_KEY_DECRYPT = 7;
const SECRET_KEY_AGREE = 8;
const SECRET_KEY_DELETE = 9;

const SECRET_ACCESSIBLE_AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY = 0;
const SECRET_ACCESSIBLE_AFTER_FIRST_UNLOCK = 1;
const SECRET_ACCESSIBLE_WHEN_UNLOCKED_THIS_DEVICE_ONLY = 2;
const SECRET_ACCESSIBLE_WHEN_UNLOCKED = 3;
const SECRET_ACCESSIBLE_WHEN_PASSCODE_SET_THIS_DEVICE_ONLY = 4;

const SECRET_UNLOCK_NONE = 0;
const SECRET_UNLOCK_USER_PRESENCE = 1;
const SECRET_UNLOCK_BIOMETRY_ANY = 2;
const SECRET_UNLOCK_BIOMETRY_CURRENT_SET = 3;
const SECRET_UNLOCK_DEVICE_PASSCODE = 4;

const FILE_DIRS = 1;
const FILE_ASSET = 2;
const FILE_PICK = 3;
const FILE_OPEN_PICKED = 4;
const FILE_CLOSE_PICKED = 5;
const FILE_WATCH_START = 6;
const FILE_WATCH_STOP = 7;
const FILE_PRIVATE_READ = 8;
const FILE_PRIVATE_WRITE = 9;
const FILE_PRIVATE_REMOVE = 10;
const FILE_PRIVATE_LIST = 11;

const FILE_CHANGE_CREATED = 1;
const FILE_CHANGE_MODIFIED = 2;
const FILE_CHANGE_REMOVED = 3;
const FILE_CHANGE_RENAMED = 4;
const FILE_CHANGE_RESCAN = 5;

const BG_AVAILABILITY = 1;
const BG_REGISTER = 2;
const BG_REQUEST = 3;
const BG_UNREGISTER = 4;
// END GENERATED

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

export const align8 = (n) => Math.ceil(n / 8) * 8;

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

  clock(wallSecs, wallNanos, monoSecs, monoNanos, entropy) {
    this.begin(EVENT_CLOCK, 5);
    this.writer.number(wallSecs);
    this.writer.number(wallNanos);
    this.writer.number(monoSecs);
    this.writer.number(monoNanos);
    this.writer.list(8);
    for (let i = 0; i < 8; i++) this.writer.number(entropy[i] >>> 0);
  }

  timerFired(timerId) {
    this.begin(EVENT_TIMER_FIRED, 1);
    this.writer.number(timerId);
  }

  life(kind, taskId = 0) {
    this.begin(EVENT_LIFE, 2);
    this.writer.number(kind);
    this.writer.number(taskId);
  }

  lifeTaskResult(request, ok, taskId, remainingMs, code, message) {
    this.begin(EVENT_LIFE_TASK_RESULT, 6);
    this.writer.number(request);
    this.writer.bool(ok);
    this.writer.number(taskId);
    if (remainingMs === null || remainingMs === undefined) {
      this.writer.none();
    } else {
      this.writer.some();
      this.writer.number(remainingMs);
    }
    this.writer.text(code);
    this.writer.text(message);
  }

  dataMetaResult(eventKind, request, ok, dataBytes, handle, meta, code, message) {
    this.begin(eventKind, 6);
    this.writer.number(request);
    this.writer.bool(ok);
    if (ok && dataBytes !== null && dataBytes !== undefined) {
      this.writer.some();
      this.addView(handle, asBytes(dataBytes));
    } else {
      this.writer.none();
    }
    this.writer.value(ok ? meta : undefined);
    this.writer.text(code);
    this.writer.text(message);
  }

  bgResult(request, ok, value, code, message) {
    this.begin(EVENT_BG_RESULT, 5);
    this.writer.number(request);
    this.writer.bool(ok);
    this.writer.value(ok ? value : undefined);
    this.writer.text(code);
    this.writer.text(message);
  }

  viewed(handle) {
    return this.viewMap.get(handle);
  }

  prependClock(wallSecs, wallNanos, monoSecs, monoNanos, entropy) {
    const pre = new Writer(128);
    pre.list(this.count + 1);
    pre.list(6);
    pre.number(EVENT_CLOCK);
    pre.number(wallSecs);
    pre.number(wallNanos);
    pre.number(monoSecs);
    pre.number(monoNanos);
    pre.list(8);
    for (let i = 0; i < 8; i++) pre.number(entropy[i] >>> 0);
    const rest = this.writer.buf.subarray(5, this.writer.length);
    pre.raw(rest);
    this.writer = pre;
    this.count += 1;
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
        if (fields !== 8) throw new Error('wrong send record');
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
        const timeoutTag = reader.u8();
        let timeout = null;
        if (timeoutTag === TAG_SOME) {
          timeout = expectWhole();
        } else if (timeoutTag !== TAG_NONE) {
          throw new Error('wrong timeout option');
        }
        out[i] = { kind, call, request, requestObj: { method, url, headers, body, timeout } };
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
      case WORK_TIMER_SET: {
        if (fields !== 5) throw new Error('wrong timer_set record');
        const call = expectWhole();
        const timerId = expectWhole();
        if (timerId === 0) throw new Error('zero timer id');
        const delaySecs = expectWhole();
        const delayNanos = expectWhole();
        if (delayNanos >= 1_000_000_000) throw new Error('invalid delay nanos');
        out[i] = { kind, call, timerId, delaySecs, delayNanos };
        break;
      }
      case WORK_TIMER_CLEAR:
        if (fields !== 2) throw new Error('wrong timer_clear record');
        out[i] = { kind, timerId: expectWhole() };
        break;
      case WORK_LIFE_BEGIN_TASK:
        if (fields !== 4) throw new Error('wrong life_begin_task record');
        out[i] = { kind, call: expectWhole(), request: expectWhole(), name: expectText() };
        break;
      case WORK_LIFE_END_TASK:
        if (fields !== 2) throw new Error('wrong life_end_task record');
        out[i] = { kind, taskId: expectWhole() };
        break;
      case WORK_SECRET: {
        if (fields !== 7) throw new Error('wrong secret record');
        const call = expectWhole();
        const request = expectWhole();
        const action = expectWhole();
        const key = expectText();
        const optTag = reader.u8();
        let data = null;
        if (optTag === TAG_SOME) {
          const place = expectWhole();
          if (place >= views.length) throw new Error('view index out of range');
          data = views[place];
        } else if (optTag !== TAG_NONE) {
          throw new Error('wrong secret data option');
        }
        const options = reader.readValue(2);
        out[i] = { kind, call, request, action, key, data, options };
        break;
      }
      case WORK_FILE: {
        if (fields !== 7) throw new Error('wrong file record');
        const call = expectWhole();
        const request = expectWhole();
        const action = expectWhole();
        const arg = expectText();
        const optTag = reader.u8();
        let data = null;
        if (optTag === TAG_SOME) {
          const place = expectWhole();
          if (place >= views.length) throw new Error('view index out of range');
          data = views[place];
        } else if (optTag !== TAG_NONE) {
          throw new Error('wrong file data option');
        }
        const extra = reader.readValue(2);
        out[i] = { kind, call, request, action, arg, data, extra };
        break;
      }
      case WORK_BG: {
        if (fields !== 6) throw new Error('wrong bg record');
        const call = expectWhole();
        const request = expectWhole();
        const action = expectWhole();
        const taskId = expectText();
        const extra = reader.readValue(2);
        out[i] = { kind, call, request, action, taskId, extra };
        break;
      }
      default:
        throw new Error(`unknown work kind ${kind}`);
    }
  }
  if (reader.left() !== 0) throw new Error('trailing bytes in work');
  return out;
}

/** Reserves `length` bytes aligned to 8 in `instance` memory; returns 0 if refused. */
export function reserve(instance, length) {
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

export function inspectModule(module) {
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
  const opfs = createOpfsStore();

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
    giveService(token, kind, payload) {
      if (closed || !token) return;
      inbox.push({ type: 'service_reply', token, kind, payload });
      scheduleMicrotask();
    },
    pushLife(kind, taskId = 0) {
      if (closed) return;
      inbox.push({ type: 'life', kind, taskId });
      scheduleMicrotask();
    },
  };

  const hostServices = typeof services === 'function'
    ? services(replies)
    : (services ?? { send() {}, stop() {} });

  const onVisibilityChange = () => {
    if (typeof document === 'undefined') return;
    replies.pushLife(document.visibilityState === 'hidden' ? LIFE_BACKGROUND : LIFE_FOREGROUND, 0);
  };
  const onPageHide = () => {
    replies.pushLife(LIFE_BACKGROUND, 0);
  };
  if (typeof document !== 'undefined' && typeof document.addEventListener === 'function') {
    document.addEventListener('visibilitychange', onVisibilityChange);
  }
  if (typeof globalThis.addEventListener === 'function') {
    globalThis.addEventListener('pagehide', onPageHide);
  }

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
      case 'timer_fired':
        if (
          opening !== null
          && opening.number === message.opening
          && opening.timers.delete(message.timerId)
        ) {
          opening.events.timerFired(message.timerId);
        }
        break;
      case 'life':
        if (opening !== null) {
          opening.events.life(message.kind, message.taskId);
        }
        break;
      case 'service_reply':
        if (
          opening !== null
          && opening.number === message.token.opening
          && opening.requests.delete(message.token.request)
        ) {
          const p = message.payload;
          if (message.kind === EVENT_LIFE_TASK_RESULT) {
            opening.events.lifeTaskResult(
              message.token.request,
              p.ok,
              p.taskId ?? 0,
              p.remainingMs ?? null,
              p.code ?? '',
              p.message ?? '',
            );
          } else if (message.kind === EVENT_SECRET_RESULT || message.kind === EVENT_FILE_RESULT) {
            const handle = p.ok && p.data != null ? (opening.lastHandle += 1n) : 0n;
            opening.events.dataMetaResult(
              message.kind,
              message.token.request,
              p.ok,
              p.data ?? null,
              handle,
              p.meta,
              p.code ?? '',
              p.message ?? '',
            );
          } else if (message.kind === EVENT_BG_RESULT) {
            opening.events.bgResult(
              message.token.request,
              p.ok,
              p.value,
              p.code ?? '',
              p.message ?? '',
            );
          }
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
      timers: new Map(),
      monoStartMs: typeof performance !== 'undefined' ? performance.now() : Date.now(),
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
    const timers = new Set(state.timers.keys());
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
        case WORK_LIFE_BEGIN_TASK:
        case WORK_SECRET:
        case WORK_FILE:
        case WORK_BG:
          if (item.call !== SESSION && !waits(item.call)) return 'a request for a call that does not wait';
          if (item.request <= lastRequest) return 'the number of a request is used twice';
          lastRequest = item.request;
          break;
        case WORK_TIMER_SET:
          if (item.call !== SESSION && !waits(item.call)) return 'a timer for a call that does not wait';
          if (timers.has(item.timerId)) return 'the number of a timer is already active';
          timers.add(item.timerId);
          break;
        case WORK_TIMER_CLEAR:
          timers.delete(item.timerId);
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

  const FILE_IDS = {
    EVENT_FILE_RESULT,
    FILE_ASSET,
    FILE_PRIVATE_READ,
    FILE_PRIVATE_WRITE,
    FILE_PRIVATE_REMOVE,
    FILE_PRIVATE_LIST,
  };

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
        const req = item.requestObj;
        if (item.call !== SESSION) {
          const call = state.calls.get(item.call);
          if (call.resolve === null) {
            state.events.reply(item.request, { ok: false, reason: 'nobody waits for this call any more' }, 0n);
            return;
          }
          const method = req.method.toUpperCase();
          if (method !== 'GET' && method !== 'HEAD') call.wrote = true;
        }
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
      case WORK_TIMER_SET: {
        if (item.call !== SESSION) {
          const call = state.calls.get(item.call);
          if (!call || call.resolve === null) return;
        }
        const openingNum = state.number;
        const delayMs = item.delaySecs * 1000 + item.delayNanos / 1e6;
        const onFire = () => {
          if (closed) return;
          inbox.push({ type: 'timer_fired', opening: openingNum, timerId: item.timerId });
          scheduleMicrotask();
        };
        const handle = setTimeout(onFire, delayMs);
        handle?.unref?.();
        state.timers.set(item.timerId, { call: item.call, handle });
        break;
      }
      case WORK_TIMER_CLEAR: {
        const entry = state.timers.get(item.timerId);
        if (entry) {
          state.timers.delete(item.timerId);
          clearTimeout(entry.handle);
        }
        break;
      }
      case WORK_LIFE_BEGIN_TASK: {
        state.lastRequest = item.request;
        state.requests.set(item.request, item.call);
        const token = { opening: state.number, request: item.request };
        replies.giveService(token, EVENT_LIFE_TASK_RESULT, {
          ok: false,
          code: 'E_UNSUPPORTED',
          message: WEB_REFUSAL_LIFE_BG_TASK,
        });
        break;
      }
      case WORK_LIFE_END_TASK:
        break;
      case WORK_SECRET: {
        state.lastRequest = item.request;
        state.requests.set(item.request, item.call);
        const token = { opening: state.number, request: item.request };
        replies.giveService(token, EVENT_SECRET_RESULT, {
          ok: false,
          code: 'E_UNSUPPORTED',
          message: WEB_REFUSAL_SECRETS,
        });
        break;
      }
      case WORK_FILE: {
        state.lastRequest = item.request;
        state.requests.set(item.request, item.call);
        const token = { opening: state.number, request: item.request };
        handleWebFileWork(opfs, hostServices, replies, token, item, FILE_IDS);
        break;
      }
      case WORK_BG: {
        state.lastRequest = item.request;
        state.requests.set(item.request, item.call);
        const token = { opening: state.number, request: item.request };
        if (item.action === BG_AVAILABILITY) {
          replies.giveService(token, EVENT_BG_RESULT, {
            ok: true,
            value: ['none', WEB_REFUSAL_BACKGROUND],
          });
        } else {
          replies.giveService(token, EVENT_BG_RESULT, {
            ok: false,
            code: 'E_UNSUPPORTED',
            message: WEB_REFUSAL_BACKGROUND,
          });
        }
        break;
      }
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

    // Deliver fresh turn wall/monotonic clock + CSPRNG entropy before events unless disabled.
    if (hostServices.clock !== false) {
      const clk = globalThis.exactClock;
      const monoMs = clk
        ? Math.max(0, clk.now())
        : Math.max(0, (typeof performance !== 'undefined' ? performance.now() : Date.now()) - state.monoStartMs);
      const wallRaw = Date.now();
      const nowMs = clk && wallRaw < 1_600_000_000_000 ? 1_700_000_000_000 + monoMs : wallRaw;
      const wallSecs = Math.floor(nowMs / 1000);
      const wallNanos = Math.min(999_999_999, Math.floor((nowMs - wallSecs * 1000) * 1e6));
      const monoSecs = Math.floor(monoMs / 1000);
      const monoNanos = Math.min(999_999_999, Math.floor((monoMs - monoSecs * 1000) * 1e6));
      const entropy = new Uint32Array(8);
      if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') {
        crypto.getRandomValues(entropy);
      }
      events.prependClock(wallSecs, wallNanos, monoSecs, monoNanos, entropy);
    }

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
      for (const [timerId, entry] of [...state.timers.entries()]) {
        if (dropped.has(entry.call)) {
          state.timers.delete(timerId);
          clearTimeout(entry.handle);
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
    for (const entry of state.timers.values()) {
      clearTimeout(entry.handle);
    }
    state.timers.clear();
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
    if (typeof document !== 'undefined' && typeof document.removeEventListener === 'function') {
      document.removeEventListener('visibilitychange', onVisibilityChange);
    }
    if (typeof globalThis.removeEventListener === 'function') {
      globalThis.removeEventListener('pagehide', onPageHide);
    }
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

    pushLife(kind, taskId = 0) {
      replies.pushLife(kind, taskId);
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
