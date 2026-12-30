// Direct-function and IBSL v1 table runtime for plain WebAssembly app libraries on the web
// (LLP 1279 D1, D4). Tables are written once into Wasm linear memory via `exact_alloc`, passed
// by address on synchronous main-thread calls, and reclaimed via `FinalizationRegistry`.
// Never caches any view over `memory.buffer` so `memory.grow` stays safe.

import { inspectModule, reserve } from './carrier.mjs';

const LIMIT_BYTES = 16 << 20;
const UTF8_ENCODE = new TextEncoder();
const TABLE_META = Symbol('exact.table');
const DIRECT_ARG_SIZE = 16;
const DIRECT_SCRATCH_CAP = 256;
const align8 = (n) => Math.ceil(n / 8) * 8;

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
