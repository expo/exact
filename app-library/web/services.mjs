// Step 5a web host services for compiled app libraries: OPFS private files, bundled assets,
// and table-driven refusal messages (LLP 1279 step 5, P15).

const UTF8_DECODE = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
const UTF8_ENCODE = new TextEncoder();
const DEEPEST = 64;
const TAG_NUMBER = 0;
const TAG_BOOL = 1;
const TAG_TEXT = 2;
const TAG_UNIT = 3;
const TAG_NONE = 4;
const TAG_SOME = 5;
const TAG_LIST = 6;
const TAG_RECORD = 7;

export const WEB_REFUSAL_LIFE_BG_TASK =
  'A web page cannot request extra background execution time after the page hides.';
export const WEB_REFUSAL_SECRETS =
  'A web page has no hardware-backed system secret store; keep secrets on a native host or on your server.';
export const WEB_REFUSAL_HOST_FILES =
  'A web page has no native filesystem folders or OS file watchers; use exact_app::files::private (OPFS) or exact_app::files::asset.';
export const WEB_REFUSAL_BACKGROUND =
  'A web page cannot wake an app in the background after the tab closes.';

/** Plan value writer for event batches. */
export class Writer {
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

  unit() {
    this.ensure(1);
    this.buf[this.length++] = TAG_UNIT;
  }

  none() {
    this.ensure(1);
    this.buf[this.length++] = TAG_NONE;
  }

  some() {
    this.ensure(1);
    this.buf[this.length++] = TAG_SOME;
  }

  value(v) {
    if (v === undefined) this.unit();
    else if (v === null) this.none();
    else if (typeof v === 'boolean') this.bool(v);
    else if (typeof v === 'number') this.number(v);
    else if (typeof v === 'string') this.text(v);
    else if (Array.isArray(v)) {
      this.list(v.length);
      for (const item of v) this.value(item);
    } else if (v && typeof v === 'object' && 'some' in v) {
      this.some();
      this.value(v.some);
    } else {
      throw new TypeError(`unsupported value ${typeof v}`);
    }
  }
}

/** Validates and decodes values in the plan's encoding (matches `exact-plan`). */
export class Reader {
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

  sliceValue(depth = 0) {
    const start = this.at;
    this.skip(depth);
    return this.bytes.slice(start, this.at);
  }

  readValue(depth = 0) {
    if (depth > DEEPEST) throw new Error('value too deep');
    const tag = this.u8();
    switch (tag) {
      case TAG_NUMBER:
        return this.f64();
      case TAG_BOOL:
        return this.u8() !== 0;
      case TAG_TEXT:
        return this.text();
      case TAG_UNIT:
        return undefined;
      case TAG_NONE:
        return null;
      case TAG_SOME:
        return { some: this.readValue(depth + 1) };
      case TAG_LIST:
      case TAG_RECORD: {
        const count = this.u32();
        if (count > this.left()) throw new Error('truncated container');
        const arr = new Array(count);
        for (let i = 0; i < count; i++) arr[i] = this.readValue(depth + 1);
        return arr;
      }
      default:
        throw new Error(`unknown value tag ${tag}`);
    }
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

export function asBytes(input) {
  if (input instanceof Uint8Array) return input;
  if (ArrayBuffer.isView(input)) {
    return new Uint8Array(input.buffer, input.byteOffset, input.byteLength);
  }
  if (input instanceof ArrayBuffer) return new Uint8Array(input);
  throw new TypeError('expected bytes as a Uint8Array');
}

export function isWhole(n) {
  return typeof n === 'number' && Number.isFinite(n) && n >= 0 && n < 9e15 && Math.trunc(n) === n;
}

const MAX_TIMEOUT_MS = 0x7fffffff;

/**
 * Arms a timer that may exceed JavaScript's 32-bit signed `setTimeout` limit (~24.8 days),
 * re-arming in chunks until `delayMs` elapses while `isLive()` stays true.
 */
export function scheduleChunkedTimeout(delayMs, isLive, onHandle, onFire) {
  const step = (remainingMs) => {
    const slice = Math.min(remainingMs, MAX_TIMEOUT_MS);
    const next = remainingMs - slice;
    const handle = setTimeout(() => {
      if (!isLive()) return;
      if (next > 0) {
        step(next);
        return;
      }
      onFire();
    }, slice);
    handle?.unref?.();
    onHandle(handle);
  };
  step(Math.max(0, delayMs));
}

export function decodeExports(bytes, exportSource, exportFunction) {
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
      if (kind === exportSource) isFunction = false;
      else if (kind === exportFunction) isFunction = true;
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

const BATCH_SIZE = 16;
const VIEW_SIZE = 16;

export function copyWorkOut(memory, workPtr, limitBytes, limitRecords) {
  const buf = memory.buffer;
  if (workPtr + BATCH_SIZE > buf.byteLength) {
    return { error: 'work batch outside memory' };
  }
  const dv = new DataView(buf);
  const recData = dv.getUint32(workPtr, true);
  const recLen = dv.getUint32(workPtr + 4, true);
  const viewsData = dv.getUint32(workPtr + 8, true);
  const viewCount = dv.getUint32(workPtr + 12, true);

  let room = limitBytes;
  if (recLen > room) return { error: 'WebAssembly memory limit: batch exceeds 16 MiB' };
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
  if (viewCount > limitRecords) {
    return { error: 'WebAssembly memory limit: too many views in batch' };
  }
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
      if (vLen > room) return { error: 'WebAssembly memory limit: batch exceeds 16 MiB' };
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

export function splitPrivatePath(raw) {
  if (typeof raw !== 'string') {
    throw Object.assign(new Error('invalid path'), { code: 'E_INVALID' });
  }
  const parts = raw.split('/').filter((p) => p.length > 0 && p !== '.');
  for (const part of parts) {
    if (part === '..' || part.includes('\\') || part.includes('\0')) {
      throw Object.assign(new Error(`path escapes private root: ${raw}`), { code: 'E_INVALID' });
    }
  }
  return parts;
}

/**
 * Origin Private File System store (`navigator.storage.getDirectory()`) with an isolated
 * in-memory fallback when run outside a browser context (such as unit tests).
 */
export function createOpfsStore() {
  const memFallback = new Map();
  const hasOpfs =
    typeof navigator !== 'undefined' && typeof navigator?.storage?.getDirectory === 'function';

  async function walkDir(parts, create) {
    let dir = await navigator.storage.getDirectory();
    for (const part of parts) {
      dir = await dir.getDirectoryHandle(part, { create });
    }
    return dir;
  }

  return {
    async read(rel) {
      const parts = splitPrivatePath(rel);
      if (parts.length === 0) throw Object.assign(new Error('empty path'), { code: 'E_INVALID' });
      if (!hasOpfs) {
        const key = parts.join('/');
        return memFallback.has(key) ? memFallback.get(key).slice() : null;
      }
      try {
        const dir = await walkDir(parts.slice(0, -1), false);
        const fh = await dir.getFileHandle(parts[parts.length - 1], { create: false });
        return new Uint8Array(await (await fh.getFile()).arrayBuffer());
      } catch (err) {
        if (err?.name === 'NotFoundError') return null;
        throw err;
      }
    },

    async write(rel, bytes) {
      const parts = splitPrivatePath(rel);
      if (parts.length === 0) throw Object.assign(new Error('empty path'), { code: 'E_INVALID' });
      const data = asBytes(bytes);
      if (!hasOpfs) {
        memFallback.set(parts.join('/'), data.slice());
        return;
      }
      const dir = await walkDir(parts.slice(0, -1), true);
      const fh = await dir.getFileHandle(parts[parts.length - 1], { create: true });
      const writable = await fh.createWritable();
      try {
        await writable.write(data);
        await writable.close();
      } catch (err) {
        if (typeof writable.abort === 'function') {
          await writable.abort().catch(() => {});
        }
        throw err;
      }
    },

    async remove(rel) {
      const parts = splitPrivatePath(rel);
      if (parts.length === 0) throw Object.assign(new Error('empty path'), { code: 'E_INVALID' });
      if (!hasOpfs) {
        memFallback.delete(parts.join('/'));
        return;
      }
      try {
        const dir = await walkDir(parts.slice(0, -1), false);
        await dir.removeEntry(parts[parts.length - 1], { recursive: false });
      } catch (err) {
        if (err?.name !== 'NotFoundError') throw err;
      }
    },

    async list(rel) {
      const parts = splitPrivatePath(rel);
      if (!hasOpfs) {
        const prefix = parts.length ? `${parts.join('/')}/` : '';
        const names = new Set();
        for (const key of memFallback.keys()) {
          if (key.startsWith(prefix)) {
            const rest = key.slice(prefix.length);
            const seg = rest.split('/')[0];
            if (seg) names.add(seg);
          }
        }
        return [...names].sort();
      }
      try {
        const dir = await walkDir(parts, false);
        const names = [];
        for await (const [name] of dir.entries()) names.push(name);
        names.sort();
        return names;
      } catch (err) {
        if (err?.name === 'NotFoundError') return [];
        throw err;
      }
    },
  };
}

/** Dispatches a `WORK_FILE` record on the web (OPFS private storage, bundled assets, refusals). */
export function handleWebFileWork(opfs, hostServices, replies, token, item, ids, signal) {
  const fail = (code, message) => {
    replies.giveService(token, ids.EVENT_FILE_RESULT, { ok: false, code, message });
  };
  const ok = (meta, data = null) => {
    replies.giveService(token, ids.EVENT_FILE_RESULT, { ok: true, meta, data });
  };
  if (typeof hostServices.file === 'function') {
    hostServices.file(token, item, replies);
    return;
  }
  switch (item.action) {
    case ids.FILE_PRIVATE_READ:
      opfs.read(item.arg).then(
        (bytes) => (bytes === null ? ok(false, null) : ok(true, bytes)),
        (err) => fail(err?.code ?? 'E_IO', String(err?.message ?? err)),
      );
      break;
    case ids.FILE_PRIVATE_WRITE:
      opfs.write(item.arg, item.data ?? new Uint8Array(0)).then(
        () => ok(undefined),
        (err) => fail(err?.code ?? 'E_IO', String(err?.message ?? err)),
      );
      break;
    case ids.FILE_PRIVATE_REMOVE:
      opfs.remove(item.arg).then(
        () => ok(undefined),
        (err) => fail(err?.code ?? 'E_IO', String(err?.message ?? err)),
      );
      break;
    case ids.FILE_PRIVATE_LIST:
      opfs.list(item.arg).then(
        (names) => ok(names),
        (err) => fail(err?.code ?? 'E_IO', String(err?.message ?? err)),
      );
      break;
    case ids.FILE_ASSET: {
      try {
        const parts = splitPrivatePath(item.arg);
        if (parts.length === 0) {
          fail('E_INVALID', 'empty asset path');
          return;
        }
        const base =
          typeof hostServices.assetBase === 'string'
            ? hostServices.assetBase
            : (globalThis.location?.href ?? null);
        if (!base || typeof fetch !== 'function') {
          fail('E_NOT_FOUND', `asset not available: ${item.arg}`);
          return;
        }
        const url = new URL(`assets/${parts.join('/')}`, base);
        fetch(url, signal ? { signal } : undefined)
          .then(async (res) => {
            if (!res.ok) {
              fail('E_NOT_FOUND', `asset ${item.arg} returned HTTP ${res.status}`);
              return;
            }
            ok(undefined, new Uint8Array(await res.arrayBuffer()));
          })
          .catch((err) => fail('E_IO', String(err?.message ?? err)));
      } catch (err) {
        fail(err?.code ?? 'E_INVALID', String(err?.message ?? err));
      }
      break;
    }
    default:
      fail('E_UNSUPPORTED', WEB_REFUSAL_HOST_FILES);
      break;
  }
}
