// js/src/time.js's AbortSignal.timeout, as Hermes runs it, against Web IDL's [EnforceRange] unsigned long long: the
// shim runs in a context of its own, over an AbortSignal of its own, with an answer's timers on a clock at 0.
import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { createContext, runInContext } from 'node:vm';

const source = readFileSync(new URL('./time.js', import.meta.url), 'utf8');

function realm(at = '0') {
  const context = createContext({ AbortController, AbortSignal: class extends AbortSignal {}, DOMException });
  runInContext(source, context);
  runInContext(`globalThis.__timers = __exact_time.timers(() => (globalThis.__call ?? {}), () => ${JSON.stringify(at)}, () => undefined, () => {}, () => null);`, context);
  return context;
}

test('AbortSignal.timeout truncates its delay before the range check, as [EnforceRange] converts it', () => {
  const said = runInContext(`[-0.5, -0.9, -0, 0, 1.5, -1, NaN, Infinity, 2 ** 53].map(ms => {
    try { return AbortSignal.timeout(ms).aborted; } catch (e) { return e.name; }
  })`, realm());
  expect(said).toEqual([false, false, false, false, false, 'TypeError', 'TypeError', 'TypeError', 'TypeError']);
});

test('setTimeout(fn, 0) stays due at or before a fractional clock while positive delays still round up', () => {
  const due = runInContext(`(() => {
    const zero = {}, positive = {};
    globalThis.__call = zero;
    setTimeout(() => {}, 0);
    globalThis.__call = positive;
    setTimeout(() => {}, 1);
    return [__timers.wait(zero), __timers.wait(positive)];
  })()`, realm('16.5'));
  expect(due).toEqual([16, 18]);
  expect(due[0]).toBeLessThanOrEqual(16.5);
});
