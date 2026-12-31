// Unit tests for web carrier/service edge cases: timer cleanup & >24.8-day chunking,
// dropped-call guard on service work, asset fetch AbortController cancellation, and OPFS
// writable abort on write error (LLP 1279 step 5).
import { expect, test } from 'bun:test';
import { start } from '../carrier.mjs';
import { Writer, createOpfsStore } from '../services.mjs';

function makeFakeLibrary(onTurn) {
  const memory = new WebAssembly.Memory({ initial: 4 });
  let bump = 1024;

  const alloc = (len) => {
    bump = Math.ceil(bump / 8) * 8;
    const ptr = bump;
    bump += Math.max(8, len);
    return ptr;
  };

  // Build static exports: one source `run` (`[[1, "run", ""]]`).
  const expWriter = new Writer();
  expWriter.list(1);
  expWriter.list(3);
  expWriter.number(1);
  expWriter.text('run');
  expWriter.text('');
  const expBytes = expWriter.buf.subarray(0, expWriter.length);
  const expPtr = alloc(expBytes.length);
  new Uint8Array(memory.buffer, expPtr, expBytes.length).set(expBytes);

  const tablePtr = alloc(44);
  const dv = new DataView(memory.buffer);
  dv.setUint32(tablePtr + 0, 1, true); // VERSION
  dv.setUint32(tablePtr + 4, 44, true); // LIBRARY_SIZE
  dv.setUint32(tablePtr + 8, expPtr, true);
  dv.setUint32(tablePtr + 12, expBytes.length, true);
  dv.setUint32(tablePtr + 16, 0, true);
  dv.setUint32(tablePtr + 20, 0, true);

  let turnIdx = 0;

  return {
    instantiate() {
      return {
        exports: {
          memory,
          exact_library: () => tablePtr,
          exact_reserve: (len) => alloc(len),
          exact_open: () => 1,
          exact_release: () => {},
          exact_close: () => {},
          exact_turn: (_app, eventsPtr, workPtr) => {
            const mem = new Uint8Array(memory.buffer);
            const view = new DataView(memory.buffer);
            const recPtr = view.getUint32(eventsPtr, true);
            const recLen = view.getUint32(eventsPtr + 4, true);
            const eventBytes = mem.slice(recPtr, recPtr + recLen);
            const w = new Writer();
            onTurn(turnIdx++, eventBytes, w);
            if (w.length > 0) {
              const outPtr = alloc(w.length);
              new Uint8Array(memory.buffer, outPtr, w.length).set(w.buf.subarray(0, w.length));
              const outView = new DataView(memory.buffer);
              outView.setUint32(workPtr + 0, outPtr, true);
              outView.setUint32(workPtr + 4, w.length, true);
              outView.setUint32(workPtr + 8, 0, true);
              outView.setUint32(workPtr + 12, 0, true);
            }
            return 0;
          },
        },
      };
    },
  };
}

function encodeUnitArgs() {
  const w = new Writer();
  w.list(0);
  return w.buf.subarray(0, w.length).slice();
}

test('web timers clean up fired timers and chunk delays beyond 2^31-1 ms without overflowing', async () => {
  const seenDelays = [];
  let activeHandles = 0;
  const origSet = globalThis.setTimeout;
  const origClear = globalThis.clearTimeout;
  const handles = new Set();
  globalThis.setTimeout = (fn, delay, ...rest) => {
    seenDelays.push(delay);
    let h;
    h = origSet(() => {
      handles.delete(h);
      activeHandles = handles.size;
      fn();
    }, delay, ...rest);
    handles.add(h);
    activeHandles = handles.size;
    return h;
  };
  globalThis.clearTimeout = (h) => {
    if (handles.delete(h)) activeHandles = handles.size;
    return origClear(h);
  };

  let firedLong = false;
  let firedShortCount = 0;
  let clearedOnCloseBefore = 0;
  try {
    const mod = makeFakeLibrary((turn, _ev, w) => {
      if (turn === 0) {
        // Arm 3 short timers (1 ms) + 1 long timer (~28.9 days > 0x7fffffff ms).
        w.list(4);
        for (let id = 1; id <= 3; id++) {
          w.list(5);
          w.number(20); // WORK_TIMER_SET
          w.number(1); // call 1
          w.number(id);
          w.number(0);
          w.number(1_000_000); // 1 ms
        }
        w.list(5);
        w.number(20); // WORK_TIMER_SET
        w.number(1); // call 1
        w.number(99);
        w.number(2_500_000); // ~28.9 days
        w.number(0);
      } else {
        // Count how many turns arrived from timer firings (check if timer 99 fired early).
        firedShortCount++;
        if (firedShortCount >= 4) firedLong = true;
      }
    });

    const carrier = start(mod, { send() {}, stop() {} });
    const p = carrier.ask('run', encodeUnitArgs());
    p.catch(() => {});
    await new Promise((r) => origSet(r, 40));

    expect(firedLong).toBe(false);
    for (const d of seenDelays) {
      expect(d).toBeLessThanOrEqual(0x7fffffff);
    }
    // Only the single long timer (99) should still be active after the 3 short timers fired.
    clearedOnCloseBefore = activeHandles;
    expect(clearedOnCloseBefore).toBe(1);
    carrier.close();
    expect(activeHandles).toBe(0);
  } finally {
    globalThis.setTimeout = origSet;
    globalThis.clearTimeout = origClear;
  }
});

test('web carrier aborts in-flight FILE_ASSET fetch on drop/close and skips work for dropped calls', async () => {
  const origFetch = globalThis.fetch;
  const fetchCalls = [];
  globalThis.fetch = (url, init) => {
    fetchCalls.push({ url: String(url), signal: init?.signal });
    return new Promise(() => {}); // stays pending until aborted
  };

  try {
    // 1. In-flight FILE_ASSET fetch receives an AbortSignal that is aborted when the call drops.
    const mod1 = makeFakeLibrary((turn, _ev, w) => {
      if (turn === 0) {
        w.list(1);
        w.list(7);
        w.number(25); // WORK_FILE
        w.number(1); // call 1
        w.number(1); // request 1
        w.number(2); // FILE_ASSET
        w.text('hello.txt');
        w.none();
        w.unit();
      }
    });
    const c1 = start(mod1, { send() {}, stop() {}, assetBase: 'https://example.test/' });
    const p1 = c1.ask('run', encodeUnitArgs());
    p1.catch(() => {});
    await new Promise((r) => setTimeout(r, 10));
    expect(fetchCalls.length).toBe(1);
    expect(fetchCalls[0].signal).toBeDefined();
    expect(fetchCalls[0].signal.aborted).toBe(false);
    c1.drop(p1.id);
    await new Promise((r) => setTimeout(r, 10));
    expect(fetchCalls[0].signal.aborted).toBe(true);
    c1.close();

    // 2. Call dropped before its turn emits WORK_FILE must not start a new fetch at all.
    fetchCalls.length = 0;
    const mod2 = makeFakeLibrary((turn, _ev, w) => {
      if (turn === 0) {
        w.list(1);
        w.list(7);
        w.number(25); // WORK_FILE
        w.number(1); // call 1 (already dropped in same batch!)
        w.number(1);
        w.number(2); // FILE_ASSET
        w.text('dropped.txt');
        w.none();
        w.unit();
      }
    });
    const c2 = start(mod2, { send() {}, stop() {}, assetBase: 'https://example.test/' });
    const p2 = c2.ask('run', encodeUnitArgs());
    p2.catch(() => {});
    c2.drop(p2.id);
    await new Promise((r) => setTimeout(r, 10));
    expect(fetchCalls.length).toBe(0);
    c2.close();
  } finally {
    globalThis.fetch = origFetch;
  }
});

test('createOpfsStore.write aborts writable stream when write fails', async () => {
  const origNav = globalThis.navigator;
  let aborted = false;
  const fakeStorage = {
    async getDirectory() {
      return {
        async getDirectoryHandle() {
          return this;
        },
        async getFileHandle() {
          return {
            async createWritable() {
              return {
                async write() {
                  throw new Error('disk full');
                },
                async close() {},
                async abort() {
                  aborted = true;
                },
              };
            },
          };
        },
      };
    },
  };
  Object.defineProperty(globalThis, 'navigator', {
    value: { storage: fakeStorage },
    configurable: true,
  });
  try {
    const store = createOpfsStore();
    await expect(store.write('notes/a.txt', new Uint8Array([1, 2, 3]))).rejects.toThrow('disk full');
    expect(aborted).toBe(true);
  } finally {
    Object.defineProperty(globalThis, 'navigator', {
      value: origNav,
      configurable: true,
    });
  }
});
