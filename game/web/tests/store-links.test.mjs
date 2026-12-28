import assert from 'node:assert/strict';
import { test } from 'bun:test';
import { readFile } from 'node:fs/promises';
import { gameWorker, turns } from './lifecycle-cases.mjs';
import { pageSeams } from '../pages.mjs';
import { assertStoreLinks } from '../build.mjs';

test('the store and app-managed saves each link live resume, only the store links its module', () => {
  assertStoreLinks({ resume: true }, ['resume_live'], []);
  assert.throws(() => assertStoreLinks({ resume: true }, [], []), /resume_live export missing/);
  assertStoreLinks({}, [], ['<exact_game_session::Session>::advance']);
  assertStoreLinks({ store: {} }, ['resume_live'], ['exact_game_web_store::resume_live']);
  assert.throws(() => assertStoreLinks({}, ['resume_live'], []), /resume_live export linked/);
  assert.throws(() => assertStoreLinks({ store: {} }, [], []), /resume_live export missing/);
  for (const name of ['exact_game_web_store::resume_live', '<exact_game_web_store::Entry>::run']) {
    assert.throws(() => assertStoreLinks({ resume: true }, ['resume_live'], [name]), /no store links its module/);
    assert.throws(() => assertStoreLinks({}, [], [name]), /no store links its module/);
  }
});

const read = file => readFile('game/web/' + file, 'utf8');
const host = await read('host.mjs'), worker = await read('worker.mjs'), refusalSource = await read('refusal.mjs');
function page(options) {
  const sources = { './host.mjs': host, './worker.mjs': worker };
  pageSeams(sources, { keys: {}, startText: '{}', ...options });
  return sources['./worker.mjs'];
}

const app = page({ resume: true });
async function start(source, resume, refuse) {
  let loaded;
  const h = gameWorker(source, { refusalSource, wasm: memory => ({
    load: () => {
      loaded = [...new Uint8Array(memory.buffer, 8192, 3)];
      if (refuse === 'load') throw Error('incompatible save');
      return 0;
    },
    resume_live: () => {
      if (refuse === 'resume_live') throw Error('cannot resume');
      return 0;
    },
  }) });
  const id = h.send('start', { canvas: {}, facts: { width: 100, height: 100, ratio: 1 }, options: { held: true, resume } });
  await turns();
  const calls = () => h.calls.map(([name]) => name).filter(name => ['load', 'resume_live', 'frame'].includes(name));
  return { h, calls, loaded, error: h.reply(id).error };
}

async function resumed(source, bytes) {
  const { h, calls, loaded, error } = await start(source, bytes);
  assert.equal(error, '');
  assert.deepEqual(calls(), ['load', 'resume_live', 'frame']);
  assert.deepEqual(loaded, [4, 2, 1]);
  const id = h.send('load', { bytes: [4, 2, 1] });
  await turns();
  assert.equal(h.reply(id).error, '');
  assert.deepEqual(calls(), ['load', 'resume_live', 'frame', 'load']);
  await h.stop();
}

test('a selected slot resumes before the first frame and a later load stays exact', async () => {
  assert.doesNotMatch(app, /store\.mjs/);
  assert.doesNotMatch(page({}), /resume_live/);
  assert.deepEqual((await start(app)).calls(), ['frame']);
  await resumed(app, [4, 2, 1]);
  await resumed(app, Uint8Array.of(0, 4, 2, 1, 0).subarray(1, 4));
});

test('a refused slot or failed reconciliation stops startup before drawing', async () => {
  for (const [refuse, reason] of [['load', /incompatible save/], ['resume_live', /cannot resume/]]) {
    const bytes = [4, 2, 1], result = await start(app, bytes, refuse);
    assert.match(result.error, reason);
    assert.deepEqual(result.calls(), refuse === 'load' ? ['load'] : ['load', 'resume_live']);
    assert.deepEqual(bytes, [4, 2, 1]);
    assert.equal(result.h.frames.size, 0);
  }
});

test('seeded startup without releasing saved input is refused', async () => {
  const seeded = app.replace("invoke('resume_live');", '');
  assert.notEqual(seeded, app);
  await assert.rejects(resumed(seeded, [4, 2, 1]), assert.AssertionError);
});

test('malformed bytes cannot become a different save through conversion', async () => {
  for (const bytes of [null, {}, [4, , 1], [4, -1, 1], [4, 256, 1], [4, 2.5, 1]]) {
    const result = await start(app, bytes);
    assert.match(result.error, /resume.*fix:.*save\(\)/);
    assert.deepEqual(result.calls(), []);
  }
});

test('a slot with an away clock carries the wall time saved with its world', async () => {
  const source = page({ resume: true, away: { topic: 'away', most: 1000 } });
  const bytes = [4, 2, 1];
  for (const invalid of [bytes, { bytes, wall: -1 }]) {
    const result = await start(source, invalid);
    assert.match(result.error, /resume.*fix:.*wall/);
    assert.deepEqual(result.calls(), []);
  }
  const { h, error, loaded } = await start(source, { bytes, wall: 123 });
  assert.equal(error, '');
  assert.deepEqual(loaded, bytes);
  const id = h.send('save');
  await turns();
  assert.equal(h.reply(id).result.wall, 123);
  await h.stop();
});
