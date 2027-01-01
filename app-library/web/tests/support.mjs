import { existsSync, mkdirSync, readdirSync, unlinkSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { start } from '../carrier.mjs';
import { KOTLIN_WASM_OPTIONS, adaptKotlinWasm } from '../../kotlin/web/adapter.mjs';

export const ROOT = resolve(fileURLToPath(new URL('../../..', import.meta.url)));
export const TARGET = resolve(ROOT, process.env.CARGO_TARGET_DIR ?? 'target');
export const WASM_OUT = join(TARGET, 'wasm32-unknown-unknown', 'release');
export const TYPES = 'notes-1';
export const SOURCES = [
  'addNote',
  'putNote',
  'readNotes',
  'count',
  'sum',
  'crash',
  'addThenCrash',
  'signOut',
  'reading',
  'fanOut',
  'spawnWork',
  'makeTable',
  'echoTable',
];

const UTF8_ENCODE = new TextEncoder();
const UTF8_DECODE = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });

// Plan value constructors and codec matching `exact-plan` / `app-library/sdk/src/value.rs`.
export const num = (v) => ({ tag: 0, value: v });
export const bool = (v) => ({ tag: 1, value: Boolean(v) });
export const text = (v) => ({ tag: 2, value: String(v) });
export const unit = () => ({ tag: 3 });
export const none = () => ({ tag: 4 });
export const some = (v) => ({ tag: 5, value: v });
export const list = (items) => ({ tag: 6, items });
export const record = (items) => ({ tag: 7, items });

export function encodeValue(v) {
  const parts = [];
  const push = (bytes) => parts.push(bytes);
  const u32 = (n) => {
    const b = new Uint8Array(4);
    new DataView(b.buffer).setUint32(0, n, true);
    return b;
  };
  const write = (val) => {
    switch (val.tag) {
      case 0: {
        const b = new Uint8Array(9);
        b[0] = 0;
        new DataView(b.buffer).setFloat64(1, val.value, true);
        push(b);
        break;
      }
      case 1:
        push(new Uint8Array([1, val.value ? 1 : 0]));
        break;
      case 2: {
        const utf8 = UTF8_ENCODE.encode(val.value);
        push(new Uint8Array([2]));
        push(u32(utf8.byteLength));
        push(utf8);
        break;
      }
      case 3:
      case 4:
        push(new Uint8Array([val.tag]));
        break;
      case 5:
        push(new Uint8Array([5]));
        write(val.value);
        break;
      case 6:
      case 7:
        push(new Uint8Array([val.tag]));
        push(u32(val.items.length));
        for (const item of val.items) write(item);
        break;
      default:
        throw new Error(`unknown tag ${val.tag}`);
    }
  };
  write(v);
  let total = 0;
  for (const p of parts) total += p.byteLength;
  const out = new Uint8Array(total);
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.byteLength;
  }
  return out;
}

export function decodeValue(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let at = 0;
  const read = () => {
    const tag = bytes[at++];
    switch (tag) {
      case 0: {
        const value = view.getFloat64(at, true);
        at += 8;
        return { tag, value };
      }
      case 1:
        return { tag, value: bytes[at++] !== 0 };
      case 2: {
        const len = view.getUint32(at, true);
        at += 4;
        const value = UTF8_DECODE.decode(bytes.subarray(at, at + len));
        at += len;
        return { tag, value };
      }
      case 3:
      case 4:
        return { tag };
      case 5:
        return { tag, value: read() };
      case 6:
      case 7: {
        const len = view.getUint32(at, true);
        at += 4;
        const items = [];
        for (let i = 0; i < len; i++) items.push(read());
        return { tag, items };
      }
      default:
        throw new Error(`unknown tag ${tag}`);
    }
  };
  const v = read();
  if (at !== bytes.byteLength) throw new Error('trailing bytes');
  return v;
}

export const encodeArgs = (items = []) => encodeValue(list(items));
export const noteVal = (status, body) => record([num(status), text(body)]);
export const putVal = (status, body, etag, headers = []) => record([
  num(status),
  text(body),
  text(etag),
  list(headers.map(([k, v]) => list([text(k), text(v)]))),
]);
export const countVal = (n, afterFailure) => record([num(n), bool(afterFailure)]);
export const okReply = (status, body, headers = []) => ({
  ok: true,
  status,
  headers,
  body: typeof body === 'string' ? UTF8_ENCODE.encode(body) : body,
});
export const errReply = (reason) => ({ ok: false, reason });

/** Builds an IBSL v1 slab matching `orders(rows)` in `app-library/carrier/tests/library.rs`. */
export function orders(rows) {
  const HEADER = 64;
  const DIR_ENTRY = 24;
  const STRIDE = 32;
  const rowsOffset = HEADER + rows * DIR_ENTRY;
  const poolOffset = rowsOffset + rows * STRIDE;

  const expected = { total: 0, active: 0, row: 0 };
  let most = 0;
  let random = 1;
  const names = new Array(rows);
  const prices = new Float64Array(rows);
  const quantities = new Float64Array(rows);
  const actives = new Uint8Array(rows);
  let poolLen = 0;

  for (let i = 0; i < rows; i++) {
    random = (Math.imul(random, 1664525) + 1013904223) >>> 0;
    const price = random >>> 16;
    const quantity = (random >>> 8) & 0xff;
    const active = (random >>> 31) === 1;
    prices[i] = price;
    quantities[i] = quantity;
    actives[i] = active ? 1 : 0;
    if (active) {
      expected.total += price * quantity;
      if (expected.active === 0 || price * quantity > most) {
        most = price * quantity;
        expected.row = i;
      }
      expected.active += 1;
    }
    const s = UTF8_ENCODE.encode(`order ${i}`);
    names[i] = s;
    poolLen += s.byteLength;
  }

  const totalBytes = Math.ceil((poolOffset + poolLen) / 8) * 8;
  const buf = new Uint8Array(totalBytes);
  const dv = new DataView(buf.buffer);
  dv.setUint32(0, 0x4c534249, true); // IBSL
  dv.setUint32(4, 1, true);
  dv.setUint32(24, rows, true);
  dv.setUint32(28, STRIDE, true);
  dv.setUint32(32, 1, true); // ASCII only
  dv.setUint32(36, HEADER, true);
  dv.setUint32(40, rowsOffset, true);
  dv.setUint32(44, poolOffset, true);
  dv.setUint32(48, poolLen, true);
  dv.setUint32(52, poolLen, true);

  let poolAt = 0;
  for (let i = 0; i < rows; i++) {
    const off = rowsOffset + i * STRIDE;
    dv.setFloat64(off, prices[i], true);
    dv.setFloat64(off + 8, quantities[i], true);
    dv.setUint32(off + 16, actives[i], true);
    const s = names[i];
    dv.setUint32(off + 20, poolAt, true);
    dv.setUint32(off + 24, s.byteLength, true);
    buf.set(s, poolOffset + poolAt);
    poolAt += s.byteLength;
  }
  return { table: buf, expected };
}

export function decodeBest(bytes) {
  const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return {
    total: dv.getFloat64(0, true),
    active: dv.getUint32(8, true),
    row: dv.getUint32(12, true),
  };
}

/** Finds a clang capable of compiling C to wasm32 without a C library. */
export function findWasmClang() {
  const candidates = [];
  const xc = Bun.spawnSync(['xcrun', '--find', 'clang'], { stdout: 'pipe', stderr: 'ignore' });
  if (xc.exitCode === 0) candidates.push(xc.stdout.toString().trim());
  candidates.push('/opt/homebrew/opt/llvm/bin/clang');
  const ndkRoot = join(homedir(), 'Library/Android/sdk/ndk');
  if (existsSync(ndkRoot)) {
    for (const ver of readdirSync(ndkRoot).sort().reverse()) {
      const p = join(ndkRoot, ver, 'toolchains/llvm/prebuilt/darwin-x86_64/bin/clang');
      if (existsSync(p)) candidates.push(p);
    }
  }
  mkdirSync(WASM_OUT, { recursive: true });
  const probe = join(WASM_OUT, '.clang-probe.wasm');
  for (const clang of candidates) {
    if (!clang || !existsSync(clang)) continue;
    const res = Bun.spawnSync(
      [clang, '--target=wasm32', '-nostdlib', '-O2', '-Wl,--no-entry', '-x', 'c', '-', '-o', probe],
      { stdin: new TextEncoder().encode('int f(void){return 1;}'), stdout: 'ignore', stderr: 'ignore' },
    );
    if (res.exitCode === 0 && existsSync(probe)) {
      try { unlinkSync(probe); } catch {}
      return clang;
    }
  }
  return null;
}

function runChecked(cmd, env = {}) {
  const proc = Bun.spawnSync(cmd, {
    cwd: ROOT,
    env: { ...process.env, CARGO_BUILD_JOBS: '6', ...env },
    stdout: 'pipe',
    stderr: 'pipe',
  });
  if (proc.exitCode !== 0) {
    throw new Error(`${cmd.join(' ')} failed (${proc.exitCode}):\n${proc.stderr.toString()}`);
  }
  return proc;
}

let cachedFixtures;

/** Builds both fixtures (Rust and C) and returns their compiled WebAssembly.Modules and paths. */
export async function buildFixtures() {
  if (cachedFixtures) return cachedFixtures;
  mkdirSync(WASM_OUT, { recursive: true });
  runChecked([
    'cargo', 'rustc', '--locked', '--offline',
    '-p', 'exact-library-fixtures', '--lib', '--crate-type', 'cdylib',
    '--release', '--target', 'wasm32-unknown-unknown',
  ]);
  const rustPath = join(WASM_OUT, 'exact_library_fixtures.wasm');
  const rustBytes = new Uint8Array(await Bun.file(rustPath).arrayBuffer());
  const rustModule = new WebAssembly.Module(rustBytes);

  const clang = findWasmClang();
  let cPath = null;
  let cBytes = null;
  let cModule = null;
  if (clang) {
    cPath = join(WASM_OUT, 'notes_c.wasm');
    runChecked([
      clang, '--target=wasm32', '-nostdlib', '-O2', '-Wall', '-Wextra', '-Werror',
      '-Iapp-library/abi/include', '-Wl,--no-entry', '-Wl,--gc-sections', '-Wl,--strip-all',
      'app-library/fixtures/src/notes.c', '-o', cPath,
    ]);
    cBytes = new Uint8Array(await Bun.file(cPath).arrayBuffer());
    cModule = new WebAssembly.Module(cBytes);
  }
  const abiBuild = runChecked([
    'cargo', 'build', '--locked', '--offline',
    '-p', 'exact-app', '--release', '--target', 'wasm32-unknown-unknown',
    '--message-format=json',
  ]);
  const rlibs = {};
  for (const line of abiBuild.stdout.toString().split('\n')) {
    if (!line.startsWith('{')) continue;
    const row = JSON.parse(line);
    if (row.reason !== 'compiler-artifact') continue;
    const rlib = row.filenames?.find((f) => f.endsWith('.rlib'));
    if (rlib) rlibs[row.target.name] = rlib;
  }

  const kotlin = await buildKotlinWasm(
    [
      'app-library/kotlin/fixture/src/Notes.kt',
      'app-library/kotlin/fixture/src/NotesWasm.kt',
    ],
    'notes_kotlin',
  );

  cachedFixtures = { clang, rustPath, rustBytes, rustModule, cPath, cBytes, cModule, kotlin, rlibs };
  return cachedFixtures;
}

/**
 * Compiles shared `exact.app` Wasm sources plus `fixtureSources` with `kotlinc-js -Xwasm`.
 * Returns `null` when `EXACT_JAVA_HOME` or `EXACT_KOTLIN_HOME` is unset.
 */
export async function buildKotlinWasm(fixtureSources, outName) {
  const javaHome = process.env.EXACT_JAVA_HOME;
  const kotlinHome = process.env.EXACT_KOTLIN_HOME;
  if (!javaHome || !kotlinHome) return null;

  const kotlincJs = join(kotlinHome, 'bin/kotlinc-js');
  const stdlibKlib = join(kotlinHome, 'lib/kotlin-stdlib-wasm-js.klib');
  const outRoot = join(TARGET, 'kotlin-wasm', outName);
  const klibDir = join(outRoot, 'klib');
  const outDir = join(outRoot, 'out');
  mkdirSync(klibDir, { recursive: true });
  mkdirSync(outDir, { recursive: true });

  const commonDir = join(ROOT, 'app-library/kotlin/src/common');
  const commonFiles = readdirSync(commonDir)
    .filter((f) => f.endsWith('.kt'))
    .sort()
    .map((f) => join(commonDir, f));
  const sources = [
    ...commonFiles,
    join(ROOT, 'app-library/kotlin/src/wasm/Platform.kt'),
    ...fixtureSources.map((p) => resolve(ROOT, p)),
  ];

  const env = { JAVA_HOME: javaHome };
  runChecked(
    [
      kotlincJs, '-Xwasm', '-Xwasm-target=wasm-js',
      '-libraries', stdlibKlib,
      '-ir-output-dir', klibDir, '-ir-output-name', outName,
      '-nopack', `-Xir-module-name=${outName}`,
      ...sources,
    ],
    env,
  );
  runChecked(
    [
      kotlincJs, '-Xwasm', '-Xwasm-target=wasm-js',
      '-libraries', stdlibKlib,
      `-Xinclude=${klibDir}`,
      '-ir-output-dir', outDir, '-ir-output-name', outName,
      '-Xir-produce-js', `-Xir-module-name=${outName}`, '-Xir-dce',
    ],
    env,
  );

  // Stub module so the compiler-generated `import-object.mjs` resolves `./exact-host.mjs` cleanly
  // in ESM before `adaptKotlinWasm` injects each opening's real host callbacks.
  const hostStubPath = join(outDir, 'exact-host.mjs');
  writeFileSync(
    hostStubPath,
    'export function wake() {}\nexport function read() { return 1; }\nexport function grow() { return 0; }\n',
  );

  const wasmPath = join(outDir, `${outName}.wasm`);
  const importObjectPath = join(outDir, `${outName}.import-object.mjs`);
  const jsBuiltinsPath = join(outDir, `${outName}.js-builtins.mjs`);

  const wasmBytes = new Uint8Array(await Bun.file(wasmPath).arrayBuffer());
  const wasmModule = new WebAssembly.Module(wasmBytes, KOTLIN_WASM_OPTIONS);
  const { importObject } = await import(`${pathToFileURL(importObjectPath).href}?t=${Date.now()}`);
  const library = adaptKotlinWasm(wasmModule, importObject);

  return {
    outDir,
    wasmPath,
    wasmBytes,
    wasmModule,
    importObjectPath,
    jsBuiltinsPath,
    hostStubPath,
    library,
  };
}

/** Compiles a Rust test fixture against the already-built `exact_app` wasm32 rlib. */
export async function buildRustWasm(sourcePath, outName) {
  const { rlibs } = await buildFixtures();
  const outPath = join(WASM_OUT, `${outName}.wasm`);
  const depDirs = [...new Set(Object.values(rlibs).map((p) => dirname(p)))];
  runChecked([
    'rustc', '--edition=2021', '--crate-type=cdylib', '--target=wasm32-unknown-unknown',
    '-C', 'opt-level=2',
    ...depDirs.flatMap((dir) => ['-L', `dependency=${dir}`]),
    '--extern', `exact_app=${rlibs.exact_app}`,
    '--extern', `exact_library_abi=${rlibs.exact_library_abi}`,
    '-o', outPath,
    sourcePath,
  ]);
  return new WebAssembly.Module(await Bun.file(outPath).arrayBuffer());
}

/** Compiles a standalone freestanding C test fixture to wasm32. */
export async function buildCWasm(sourcePath, outName) {
  const { clang } = await buildFixtures();
  if (!clang) return null;
  const outPath = join(WASM_OUT, `${outName}.wasm`);
  runChecked([
    clang, '--target=wasm32', '-nostdlib', '-O2', '-Wall', '-Wextra', '-Werror',
    '-Iapp-library/abi/include', '-Wl,--no-entry', '-Wl,--gc-sections',
    sourcePath, '-o', outPath,
  ]);
  return new WebAssembly.Module(await Bun.file(outPath).arrayBuffer());
}

/** Session test harness mirroring `Session` in `app-library/carrier/tests/library.rs`. */
export function openSession(module) {
  const events = [];
  const waiters = [];
  let replies;

  const pushEvent = (ev) => {
    if (waiters.length > 0) waiters.shift()(ev);
    else events.push(ev);
  };

  const carrier = start(module, (r) => {
    replies = r;
    return {
      send(token, request) {
        pushEvent({ kind: 'sent', token, request });
      },
      stop(token) {
        pushEvent({ kind: 'stopped', token });
      },
    };
  });

  const nextEvent = (timeoutMs = 5000) => {
    if (events.length > 0) return Promise.resolve(events.shift());
    return new Promise((resolve, reject) => {
      let done = false;
      const timer = setTimeout(() => {
        if (done) return;
        done = true;
        const idx = waiters.indexOf(onEvent);
        if (idx >= 0) waiters.splice(idx, 1);
        reject(new Error('timed out waiting for host service event'));
      }, timeoutMs);
      const onEvent = (ev) => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        resolve(ev);
      };
      waiters.push(onEvent);
    });
  };

  return {
    carrier,
    replies,
    events,
    ask(source, args = [], tables = []) {
      return carrier.ask(source, encodeArgs(args), tables);
    },
    async get(source, args = [], tables = []) {
      return decodeValue(await carrier.ask(source, encodeArgs(args), tables));
    },
    async sent() {
      const ev = await nextEvent();
      if (ev.kind !== 'sent') throw new Error(`expected sent, got stopped ${JSON.stringify(ev.token)}`);
      return [ev.token, ev.request];
    },
    async stopped() {
      const ev = await nextEvent();
      if (ev.kind !== 'stopped') throw new Error(`expected stopped, got sent ${ev.request.method} ${ev.request.url}`);
      return ev.token;
    },
    close() {
      carrier.close();
    },
  };
}
