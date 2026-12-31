// Runs one plain WebAssembly app library for one session, in turns (LLP 1279 D1, D2; LLP 1279.000 D3).
import {
  Events,
  WEB_REFUSAL_BACKGROUND,
  WEB_REFUSAL_LIFE_BG_TASK,
  WEB_REFUSAL_PLATFORM,
  WEB_REFUSAL_SECRETS,
  asBytes,
  copyWorkOut,
  createOpfsStore,
  createWebStream,
  decodeExports,
  decodeWork,
  handleWebFileWork,
  scheduleChunkedTimeout,
} from './services.mjs';

const LIBRARY_SIZE = 44;
const VIEW_SIZE = 16;
const BATCH_SIZE = 16;
const HOST_SIZE = 16;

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
const EVENT_PACKAGE_RESULT = 60;
const EVENT_PACKAGE_EVENT = 61;
const EVENT_PLATFORM_MAIN_RESULT = 62;
const EVENT_STREAM_DEMAND = 63;

const WORK_ANSWER = 1;
const WORK_FAIL = 2;
const WORK_SEND = 3;
const WORK_KEEP = 4;
const WORK_RELEASE = 5;
const WORK_AGAIN = 6;
const WORK_REOPEN = 7;
const WORK_ANSWER_VIEW = 8;
const WORK_ANSWER_HANDLE = 9;
const WORK_TIMER_SET = 20;
const WORK_TIMER_CLEAR = 21;
const WORK_LIFE_BEGIN_TASK = 22;
const WORK_LIFE_END_TASK = 23;
const WORK_SECRET = 24;
const WORK_FILE = 25;
const WORK_BG = 27;
const WORK_PACKAGE_CALL = 60;
const WORK_PACKAGE_SUBSCRIBE = 61;
const WORK_PACKAGE_UNSUBSCRIBE = 62;
const WORK_PLATFORM_MAIN = 63;
const WORK_STREAM_OPEN = 64;
const WORK_STREAM_EMIT = 65;
const WORK_STREAM_EMIT_VIEW = 66;
const WORK_STREAM_EMIT_HANDLE = 67;
const WORK_STREAM_END = 68;
const WORK_REFRESH = 69;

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

const PKG_EVENT_ITEM = 1;
const PKG_EVENT_END = 2;
const PKG_EVENT_ERROR = 3;

const PLATFORM_HOSTLESS = 0;
const PLATFORM_IOS = 1;
const PLATFORM_MACOS = 2;
const PLATFORM_ANDROID = 3;
const PLATFORM_WINDOWS = 4;
const PLATFORM_LINUX = 5;
const PLATFORM_WEB = 6;
const PLATFORM_WATCHOS = 7;

const STREAM_LATEST = 1;
const STREAM_EVERY = 2;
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

const EVENT_IDS = {
  EVENT_OPENED,
  EVENT_CALL,
  EVENT_DROPPED,
  EVENT_REPLY,
  EVENT_REPLY_FAILED,
  EVENT_KEPT,
  EVENT_CLOCK,
  EVENT_TIMER_FIRED,
  EVENT_LIFE,
  EVENT_LIFE_TASK_RESULT,
  EVENT_SECRET_RESULT,
  EVENT_FILE_RESULT,
  EVENT_FILE_CHANGED,
  EVENT_BG_RESULT,
  EVENT_PACKAGE_RESULT,
  EVENT_PACKAGE_EVENT,
  EVENT_PLATFORM_MAIN_RESULT,
  EVENT_STREAM_DEMAND,
};

const WORK_IDS = {
  WORK_ANSWER,
  WORK_ANSWER_VIEW,
  WORK_ANSWER_HANDLE,
  WORK_FAIL,
  WORK_SEND,
  WORK_KEEP,
  WORK_RELEASE,
  WORK_AGAIN,
  WORK_REOPEN,
  WORK_TIMER_SET,
  WORK_TIMER_CLEAR,
  WORK_LIFE_BEGIN_TASK,
  WORK_LIFE_END_TASK,
  WORK_SECRET,
  WORK_FILE,
  WORK_BG,
  WORK_PACKAGE_CALL,
  WORK_PACKAGE_SUBSCRIBE,
  WORK_PACKAGE_UNSUBSCRIBE,
  WORK_PLATFORM_MAIN,
  WORK_STREAM_OPEN,
  WORK_STREAM_EMIT,
  WORK_STREAM_EMIT_VIEW,
  WORK_STREAM_EMIT_HANDLE,
  WORK_STREAM_END,
  WORK_REFRESH,
  STREAM_LATEST,
  STREAM_EVERY,
};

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
  const exports = decodeExports(exportsBytes, EXPORT_SOURCE, EXPORT_FUNCTION);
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
    givePackage(token, payload) {
      if (closed || !token) return;
      inbox.push({ type: 'service_reply', token, kind: EVENT_PACKAGE_RESULT, payload });
      scheduleMicrotask();
    },
    pushPackageEvent(openingNum, event) {
      if (closed) return;
      inbox.push({ type: 'pkg_event', opening: openingNum, event });
      scheduleMicrotask();
    },
  };

  const hostServices = typeof services === 'function'
    ? services(replies)
    : (services ?? { send() {}, stop() {} });

  let lastLife = LIFE_FOREGROUND;
  const emitLife = (kind) => {
    if (kind === lastLife) return;
    lastLife = kind;
    replies.pushLife(kind, 0);
  };
  const onVisibilityChange = () => {
    if (typeof document === 'undefined') return;
    emitLife(document.visibilityState === 'hidden' ? LIFE_BACKGROUND : LIFE_FOREGROUND);
  };
  const onPageHide = () => emitLife(LIFE_BACKGROUND);
  if (typeof document !== 'undefined' && typeof document.addEventListener === 'function') {
    document.addEventListener('visibilitychange', onVisibilityChange);
  }
  if (
    typeof window !== 'undefined'
    && typeof document !== 'undefined'
    && typeof window.addEventListener === 'function'
  ) {
    window.addEventListener('pagehide', onPageHide);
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
          const stream = opening.streams.get(message.id);
          if (stream) {
            opening.streams.delete(message.id);
            opening.events.dropped(message.id);
            opening.dropped.add(message.id);
          } else {
            const call = opening.calls.get(message.id);
            if (call && call.resolve !== null) {
              call.resolve = null;
              call.reject = null;
              opening.events.dropped(message.id);
              opening.dropped.add(message.id);
            }
          }
        }
        break;
      case 'stream_demand':
        if (
          opening !== null
          && opening.number === message.opening
          && opening.streams.has(message.call)
        ) {
          opening.events.streamDemand(message.call, message.credits);
        }
        break;
      case 'pkg_event':
        if (
          opening !== null
          && opening.number === message.opening
          && opening.pkgSubs.has(message.event.subId)
        ) {
          const ev = message.event;
          if (ev.kind !== PKG_EVENT_ITEM) opening.pkgSubs.delete(ev.subId);
          const viewEntries = (ev.views ?? []).map((b) => [++opening.lastHandle, b]);
          opening.events.packageEvent(
            ev.subId,
            ev.kind,
            ev.payload ?? null,
            viewEntries,
            ev.code ?? '',
            ev.message ?? '',
          );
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
          opening.assetAborts.delete(message.token.request);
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
          } else if (message.kind === EVENT_PACKAGE_RESULT) {
            const viewEntries = p.ok ? (p.views ?? []).map((b) => [++opening.lastHandle, b]) : [];
            opening.events.packageResult(
              message.token.request,
              p.ok,
              p.value ?? null,
              viewEntries,
              p.code ?? '',
              p.message ?? '',
            );
          } else if (message.kind === EVENT_PLATFORM_MAIN_RESULT) {
            opening.events.platformMainResult(
              message.token.request,
              p.ok,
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
      source: asked.source,
      allowStream: asked.allowStream,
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
      assetAborts: new Map(),
      timers: new Map(),
      pkgSubs: new Map(),
      streams: new Map(),
      monoStartMs: typeof performance !== 'undefined' ? performance.now() : Date.now(),
      lastRequest: 0,
      lastHandle: 0n,
      kept: new Map(),
      keptBytes: 0,
      turnViews: null,
      events: new Events(EVENT_IDS, LIMIT_RECORDS),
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
    const pkgSubs = new Set(state.pkgSubs.keys());
    const streams = new Set(state.streams.keys());
    let lastRequest = state.lastRequest;
    for (const item of work) {
      const waits = (id) => state.calls.has(id) && !answered.has(id);
      switch (item.kind) {
        case WORK_ANSWER:
        case WORK_ANSWER_VIEW:
          if (!waits(item.call) || streams.has(item.call)) return 'an answer to a call that does not wait';
          answered.add(item.call);
          break;
        case WORK_FAIL:
          if (!waits(item.call)) return 'an answer to a call that does not wait';
          answered.add(item.call);
          streams.delete(item.call);
          break;
        case WORK_ANSWER_HANDLE:
          if (!waits(item.call) || streams.has(item.call)) return 'an answer to a call that does not wait';
          if (events.viewed(item.handle) === undefined && !kept.has(item.handle)) {
            return 'it answers with a handle that it does not hold';
          }
          answered.add(item.call);
          break;
        case WORK_SEND:
        case WORK_LIFE_BEGIN_TASK:
        case WORK_SECRET:
        case WORK_FILE:
        case WORK_BG:
        case WORK_PACKAGE_CALL:
        case WORK_PLATFORM_MAIN:
          if (item.call !== SESSION && !waits(item.call)) return 'a request for a call that does not wait';
          if (item.request <= lastRequest) return 'the number of a request is used twice';
          lastRequest = item.request;
          break;
        case WORK_PACKAGE_SUBSCRIBE:
          if (item.call !== SESSION && !waits(item.call)) return 'a package subscription for a call that does not wait';
          if (pkgSubs.has(item.subId)) return 'the number of a package subscription is already active';
          pkgSubs.add(item.subId);
          break;
        case WORK_PACKAGE_UNSUBSCRIBE:
          pkgSubs.delete(item.subId);
          break;
        case WORK_STREAM_OPEN:
          if (!waits(item.call) || streams.has(item.call)) return 'a stream open for a call that cannot stream';
          streams.add(item.call);
          break;
        case WORK_STREAM_EMIT:
        case WORK_STREAM_EMIT_VIEW:
          if (!waits(item.call) || !streams.has(item.call)) return 'a stream sample for a call that is not streaming';
          break;
        case WORK_STREAM_EMIT_HANDLE:
          if (!waits(item.call) || !streams.has(item.call)) return 'a stream sample for a call that is not streaming';
          if (events.viewed(item.handle) === undefined && !kept.has(item.handle)) {
            return 'it streams a handle that it does not hold';
          }
          break;
        case WORK_STREAM_END:
          if (!waits(item.call) || !streams.delete(item.call)) return 'a stream end for a call that is not streaming';
          answered.add(item.call);
          break;
        case WORK_REFRESH:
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

  function armTimer(state, timerId, call, delayMs) {
    const openingNum = state.number;
    const entry = { call, handle: null };
    state.timers.set(timerId, entry);
    scheduleChunkedTimeout(
      delayMs,
      () => !closed && opening === state && state.timers.get(timerId) === entry,
      (handle) => {
        entry.handle = handle;
      },
      () => {
        inbox.push({ type: 'timer_fired', opening: openingNum, timerId });
        scheduleMicrotask();
      },
    );
  }

  function isLiveCall(state, callId) {
    const call = state.calls.get(callId);
    return Boolean(call && (call.resolve !== null || state.streams.has(callId)));
  }

  function startWorkItem(state, item, events) {
    switch (item.kind) {
      case WORK_ANSWER:
      case WORK_ANSWER_VIEW: {
        state.answered = true;
        const call = state.calls.get(item.call);
        state.calls.delete(item.call);
        call?.resolve?.(item.value);
        break;
      }
      case WORK_ANSWER_HANDLE: {
        state.answered = true;
        const call = state.calls.get(item.call);
        state.calls.delete(item.call);
        const bytes = state.kept.get(item.handle) ?? events.viewed(item.handle);
        call?.resolve?.(bytes);
        break;
      }
      case WORK_FAIL: {
        state.answered = true;
        const stream = state.streams.get(item.call);
        if (stream) {
          state.streams.delete(item.call);
          state.calls.delete(item.call);
          stream.fail(new LibraryFailure('app', item.message, item.code));
        } else {
          const call = state.calls.get(item.call);
          state.calls.delete(item.call);
          call?.reject?.(new LibraryFailure('app', item.message, item.code));
        }
        break;
      }
      case WORK_SEND: {
        state.lastRequest = item.request;
        const req = item.requestObj;
        if (item.call !== SESSION) {
          if (!isLiveCall(state, item.call)) {
            state.events.reply(item.request, { ok: false, reason: 'nobody waits for this call any more' }, 0n);
            return;
          }
          const call = state.calls.get(item.call);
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
        if (item.call !== SESSION && !isLiveCall(state, item.call)) return;
        const delayMs = item.delaySecs * 1000 + item.delayNanos / 1e6;
        armTimer(state, item.timerId, item.call, delayMs);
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
        if (item.call !== SESSION && !isLiveCall(state, item.call)) return;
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
        if (item.call !== SESSION && !isLiveCall(state, item.call)) return;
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
        if (item.call !== SESSION && !isLiveCall(state, item.call)) return;
        state.requests.set(item.request, item.call);
        const token = { opening: state.number, request: item.request };
        let signal;
        if (item.action === FILE_ASSET && typeof AbortController === 'function') {
          const ac = new AbortController();
          state.assetAborts.set(item.request, ac);
          signal = ac.signal;
        }
        handleWebFileWork(opfs, hostServices, replies, token, item, FILE_IDS, signal);
        break;
      }
      case WORK_BG: {
        state.lastRequest = item.request;
        if (item.call !== SESSION && !isLiveCall(state, item.call)) return;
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
      case WORK_PACKAGE_CALL: {
        state.lastRequest = item.request;
        if (item.call !== SESSION && !isLiveCall(state, item.call)) return;
        state.requests.set(item.request, item.call);
        const token = { opening: state.number, request: item.request };
        if (typeof hostServices.packageCall === 'function') {
          hostServices.packageCall(token, item, replies);
        } else {
          replies.givePackage(token, {
            ok: false,
            code: 'E_UNAVAILABLE',
            message: `package ${item.pkg}.${item.operation} is unavailable on this host`,
          });
        }
        break;
      }
      case WORK_PACKAGE_SUBSCRIBE: {
        if (item.call !== SESSION && !isLiveCall(state, item.call)) return;
        state.pkgSubs.set(item.subId, item.call);
        if (typeof hostServices.packageSubscribe === 'function') {
          hostServices.packageSubscribe(state.number, item.subId, item, replies);
        } else {
          replies.pushPackageEvent(state.number, {
            subId: item.subId,
            kind: PKG_EVENT_ERROR,
            code: 'E_UNAVAILABLE',
            message: `package event ${item.pkg}.${item.event} is unavailable on this host`,
          });
        }
        break;
      }
      case WORK_PACKAGE_UNSUBSCRIBE: {
        if (state.pkgSubs.delete(item.subId)) {
          hostServices.packageUnsubscribe?.(state.number, item.subId);
        }
        break;
      }
      case WORK_PLATFORM_MAIN: {
        state.lastRequest = item.request;
        if (item.call !== SESSION && !isLiveCall(state, item.call)) return;
        state.requests.set(item.request, item.call);
        replies.giveService({ opening: state.number, request: item.request }, EVENT_PLATFORM_MAIN_RESULT, {
          ok: false,
          code: 'E_UNSUPPORTED',
          message: WEB_REFUSAL_PLATFORM,
        });
        break;
      }
      case WORK_STREAM_OPEN: {
        state.answered = true;
        const call = state.calls.get(item.call);
        const openingNum = state.number;
        const callId = item.call;
        if (call && !call.allowStream) {
          const reject = call.reject;
          call.resolve = null;
          call.reject = null;
          state.events.dropped(callId);
          state.dropped.add(callId);
          reject?.(
            new LibraryFailure(
              'unavailable',
              `source \`${call.source}\` opened a stream, which this caller cannot receive`,
            ),
          );
          break;
        }
        const stream = createWebStream(
          item.streamKind === STREAM_LATEST,
          item.capacity,
          (credits) => {
            inbox.push({ type: 'stream_demand', opening: openingNum, call: callId, credits });
            scheduleMicrotask();
          },
          () => {
            if (!closed) {
              inbox.push({ type: 'drop', id: callId });
              scheduleMicrotask();
            }
          },
        );
        state.streams.set(callId, stream);
        if (call) {
          const resolve = call.resolve;
          call.resolve = null;
          call.reject = null;
          resolve?.(stream.handle);
        }
        break;
      }
      case WORK_STREAM_EMIT: {
        state.streams.get(item.call)?.push({ bytes: item.value, isView: false, isBytes: false });
        break;
      }
      case WORK_STREAM_EMIT_VIEW: {
        state.streams.get(item.call)?.push({ bytes: item.value, isView: true, isBytes: item.isBytes });
        break;
      }
      case WORK_STREAM_EMIT_HANDLE: {
        const bytes = state.kept.get(item.handle) ?? events.viewed(item.handle);
        if (bytes !== undefined) {
          state.streams.get(item.call)?.push({ bytes, isView: true, isBytes: item.isBytes });
        }
        break;
      }
      case WORK_STREAM_END: {
        const stream = state.streams.get(item.call);
        state.streams.delete(item.call);
        state.calls.delete(item.call);
        stream?.end();
        break;
      }
      case WORK_REFRESH: {
        const owned = libraryExports.filter((e) => !e.function).map((e) => e.name);
        const filtered = item.names.length === 0
          ? owned
          : item.names.filter((n) => owned.includes(n));
        if (filtered.length > 0) hostServices.onRefresh?.(filtered);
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
    const copied = copyWorkOut(state.memory, workPtr, LIMIT_BYTES, LIMIT_RECORDS);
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
      work = decodeWork(copied.records, copied.views, WORK_IDS, LIMIT_RECORDS);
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
    state.events = new Events(EVENT_IDS, LIMIT_RECORDS);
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
      const entropy = crypto.getRandomValues(new Uint32Array(8));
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
      if (
        !reopen
        || item.kind === WORK_ANSWER
        || item.kind === WORK_ANSWER_VIEW
        || item.kind === WORK_ANSWER_HANDLE
        || item.kind === WORK_FAIL
      ) {
        startWorkItem(state, item, events);
      }
    }
    if (dropped.size > 0) {
      for (const id of dropped) state.calls.delete(id);
      for (const [request, callId] of [...state.requests.entries()]) {
        if (dropped.has(callId)) {
          state.requests.delete(request);
          const ac = state.assetAborts.get(request);
          if (ac) {
            state.assetAborts.delete(request);
            ac.abort();
          }
          hostServices.stop({ opening: state.number, request });
        }
      }
      for (const [timerId, entry] of [...state.timers.entries()]) {
        if (dropped.has(entry.call)) {
          state.timers.delete(timerId);
          clearTimeout(entry.handle);
        }
      }
      for (const [subId, callId] of [...state.pkgSubs.entries()]) {
        if (dropped.has(callId)) {
          state.pkgSubs.delete(subId);
          hostServices.packageUnsubscribe?.(state.number, subId);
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
    for (const ac of state.assetAborts.values()) {
      ac.abort();
    }
    state.assetAborts.clear();
    for (const request of state.requests.keys()) {
      hostServices.stop({ opening: state.number, request });
    }
    state.requests.clear();
    for (const entry of state.timers.values()) {
      clearTimeout(entry.handle);
    }
    state.timers.clear();
    for (const subId of state.pkgSubs.keys()) {
      hostServices.packageUnsubscribe?.(state.number, subId);
    }
    state.pkgSubs.clear();
    for (const stream of state.streams.values()) {
      stream.fail(new LibraryFailure('unavailable', why));
    }
    state.streams.clear();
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
    if (
      typeof window !== 'undefined'
      && typeof document !== 'undefined'
      && typeof window.removeEventListener === 'function'
    ) {
      window.removeEventListener('pagehide', onPageHide);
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

    ask(source, args, tables = [], options = undefined) {
      const id = nextCallId++;
      const argsBytes = asBytes(args);
      const tableBytes = tables.map(asBytes);
      const allowStream = options?.stream !== false;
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
        allowStream,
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
