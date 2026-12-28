import assert from 'node:assert/strict';
import { test } from 'bun:test';
import { assertContentExports, gateSeams, readSource } from '../build.mjs';
import { presentationPath, presentationSource, presentationWorker } from '../../dev/presentation.mjs';
import { instrument, probing } from './inject.mjs';
import { deferred, gameWorker, turns } from './lifecycle-cases.mjs';

const host = await readSource('game/web/host.mjs');
const worker = await readSource('game/web/worker.mjs');
const refusalSource = await readSource('game/web/refusal.mjs');
const game = { name: 'sheet', presentation: 'web/sheet.mjs', keys: {}, startText: '{}' };
function source(page) {
  const sources = { './host.mjs': host, './worker.mjs': worker };
  gateSeams(sources, page, false, false);
  return sources['./worker.mjs'];
}
const start = { canvas: {}, facts: { width: 32, height: 32, ratio: 1 }, options: { held: true } };

test('the build pairs a presentation loader with its Wasm export and omits both by default', () => {
  assertContentExports(game, ['presentation'], false);
  assert.throws(() => assertContentExports(game, [], false), /presentation.*fix:/);
  assert.throws(() => assertContentExports({}, ['presentation'], true), /presentation.*fix:/);
  assert.doesNotMatch(source({ ...game, presentation: undefined }), /presentation/i);
});

test('preview and both check workers load from the page directory', async () => {
  assert.equal(presentationPath({ presentation: './web/sheet.mjs' }), game.presentation);
  assert.throws(() => presentationPath({ presentation: '../sheet.mjs' }), /presentation.*fix:/);
  assert.throws(() => presentationSource('export const sheet = 1;'), /default loader/);
  assert.throws(() => presentationSource("import './other.mjs'; export default () => 1;"), /no imports/);
  const preview = presentationWorker(await readSource('game/dev/web-worker.mjs'), game.presentation);
  assert.match(preview, /import loadPresentation from "\/web\/sheet.mjs"/);
  const built = source({ ...game, startText: '{ value: 3 }' });
  for (const script of [preview, instrument(host, built, '').worker, probing(host, built, '').worker]) {
    assert(script.includes("loadPresentation, new URL('../', import.meta.url)"));
    if (script !== preview) assert(script.includes("from '../presentation.mjs'"));
  }
});

test('sheet loading overlaps compilation and device setup and crosses once before make', async () => {
  const compiled = deferred(), adapter = deferred(), sheet = deferred();
  const loads = [], copied = [];
  const h = gameWorker(source(game), { compiled, adapter, refusalSource,
    env: { loadPresentation(base, signal) { loads.push({ base, signal }); return sheet.promise; } },
    wasm: memory => ({ presentation() { copied.push([...new Uint8Array(memory.buffer, 8192, 4)]); return 0; } }),
  });
  await turns();
  assert.equal(loads.length, 1);
  assert.equal(String(loads[0].base), 'https://example.test/');
  assert.equal(loads[0].signal, h.fetches[0].init.signal);
  const id = h.send('start', start);
  compiled.resolve({});
  adapter.resolve({ info: {}, requestDevice: async () => h.raw });
  await turns();
  const calls = () => h.calls.map(([name]) => name).filter(name => ['set_capabilities', 'presentation', 'make', 'frame'].includes(name));
  assert.deepEqual(calls(), ['set_capabilities']);
  sheet.resolve(Uint8Array.of(0, 11, 22, 33, 255, 0).subarray(1, 5));
  await turns();
  assert.equal(h.reply(id)?.error, '');
  assert.deepEqual(calls(), ['set_capabilities', 'presentation', 'make', 'frame']);
  assert.deepEqual(copied, [[11, 22, 33, 255]]);
  await h.stop();
});

test('rejected, empty or invalid results and cancellation stop before registration', async () => {
  for (const result of ['missing', undefined, new Uint8Array(), new Uint32Array(1), 'cancel']) {
    const sheet = deferred();
    const h = gameWorker(source(game), { refusalSource, env: { loadPresentation: () => sheet.promise } });
    const id = h.send('start', start);
    if (result === 'missing') sheet.reject(Error('missing sheet'));
    else if (result === 'cancel') {
      await turns();
      await h.stop();
      assert(h.fetches[0].init.signal.aborted);
      sheet.resolve(Uint8Array.of(1));
    } else sheet.resolve(result);
    await turns();
    assert.match(h.reply(id)?.error, result === 'cancel' ? /stopped/ : result === 'missing' ? /missing sheet/ : /presentation.*fix:/);
    assert(!h.calls.some(([name, freed]) => freed || ['presentation', 'make', 'frame'].includes(name)));
    await h.stop();
  }
});
