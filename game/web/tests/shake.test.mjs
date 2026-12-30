import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { describe, test } from 'bun:test';
import { recognizer, watch } from '../shake.mjs';
import { cargoArtifact } from '../../scripts/artifact.mjs';
import { deviceFeatures, embedSource, games, readPage, withoutWarmup } from '../build.mjs';
import { devicePage } from './device-harness.mjs';
import { compile, gameWorker } from './lifecycle-cases.mjs';

const traces = [];
for (const line of (await readFile('game/web/tests/shake-samples.txt', 'utf8')).split('\n').filter(line => line && line[0] !== '#')) {
  if (line[0] === '=') { const [, name, shakes] = line.split(' '); traces.push({ name, shakes: Number(shakes), samples: [] }); }
  else traces.at(-1).samples.push(line.split(' ').map(Number));
}
const count = (samples, sign = 1, sees = recognizer()) => samples.filter(([t, ...a]) => sees(...a.map(v => v * sign), t)).length;

describe('the recognizer', () => {
  test('counts each trace\'s shakes, whichever sign the browser gives acceleration', () => {
    assert(traces.length >= 9);
    for (const { name, shakes, samples } of traces) for (const sign of [1, -1]) assert.equal(count(samples, sign), shakes, `${name} (${sign})`);
  });
  test('a recognizer that counts every strong sample fails the traces', () => {
    const peaks = traces.map(({ samples }) => samples.filter(([, ...a]) => Math.hypot(...a) > 21).length);
    assert.notDeepEqual(peaks, traces.map(t => t.shakes));
  });
  test('ignores samples with no numbers, and starts over after a gap', () => {
    const sees = recognizer();
    assert.equal(sees(null, null, null, 1), false);
    const { samples } = traces.find(t => t.name === 'shake');
    const half = samples.findIndex(([t]) => t > 1500);
    assert.equal(count(samples.slice(0, half), 1, sees), 0);
    assert.equal(count(samples.slice(half).map(([t]) => [t + 5000, 0, 0, 9.8]), 1, sees), 0);
  });
});

const shake = traces.find(t => t.name === 'shake').samples;

/** A window with a motion sensor that a test shakes. */
function sensor({ permission, secure = true, api = true } = {}) {
  const listeners = new Map(), of = name => listeners.get(name) ?? listeners.set(name, new Set()).get(name);
  const target = {
    addEventListener: (name, fn, { signal } = {}) => { of(name).add(fn); signal?.addEventListener('abort', () => of(name).delete(fn)); },
    removeEventListener: (name, fn) => of(name).delete(fn),
    fire: (name, event = {}) => { for (const fn of [...of(name)]) fn(event); },
  };
  return Object.assign(target, {
    isSecureContext: secure, focused: true, hasFocus: () => target.focused,
    ...(api ? { DeviceMotionEvent: permission ? { requestPermission: permission } : {} } : {}),
    listening: () => of('devicemotion').size,
    sample: ([t, x, y, z]) => target.fire('devicemotion', { timeStamp: t, accelerationIncludingGravity: { x, y, z } }),
    shake: (from = 0) => { for (const [t, ...a] of shake) target.sample([t + from, ...a]); },
  });
}
function watched(options) {
  const win = sensor(options), abort = new AbortController(), sent = [];
  let active = true;
  const handle = watch(recognizer, e => sent.push(e.timeStamp), abort.signal, () => active, win, win);
  return { win, abort, sent, handle, active: value => { active = value; handle.update(); } };
}

describe('the watcher', () => {
  test('reads motion only while a binding wants it and the page is in front', () => {
    const { win, abort, sent, handle, active } = watched();
    assert.equal(win.listening(), 0);
    handle.want(true); assert.equal(win.listening(), 1);
    win.shake(); assert.equal(sent.length, 1);
    win.shake(10_000); assert.equal(sent.length, 2);
    for (const [off, on] of [[() => win.fire('blur'), () => win.fire('focus')], [() => active(false), () => active(true)], [() => handle.want(false), () => handle.want(true)]]) {
      off(); assert.equal(win.listening(), 0); win.shake(20_000);
      on(); assert.equal(win.listening(), 1);
    }
    assert.equal(sent.length, 2);
    abort.abort(); assert.equal(win.listening(), 0);
  });
  test('half a shake before the page is left does not finish after it', () => {
    const { win, sent, handle } = watched();
    handle.want(true);
    const half = shake.findIndex(([t]) => t > 1650);
    for (const s of shake.slice(0, half)) win.sample(s);
    win.fire('blur'); win.fire('focus');
    win.sample(shake[half]);
    assert.equal(sent.length, 0);
  });
  test('allow tells a denial from a missing sensor', async () => {
    const denied = watched({ permission: async () => 'denied' }); denied.handle.want(true);
    assert.equal(await denied.handle.allow(), 'denied');
    const unanswered = watched({ permission: async () => 'prompt' }); unanswered.handle.want(true);
    const later = unanswered.handle.allow(); await 0; await 0; await 0; unanswered.win.sample([1, null, null, null]);
    assert.equal(await later, 'denied');
    for (const none of [{ secure: false }, { api: false }]) assert.equal(await watched(none).handle.allow(), 'unavailable');
    for (const [sample, answer] of [[[1, 0, 0, 9.8], 'granted'], [[1, null, null, null], 'unavailable']]) {
      const { win, handle } = watched(); handle.want(true);
      const asked = handle.allow(); await 0; win.sample(sample);
      assert.equal(await asked, answer);
      assert.equal(win.listening(), 1);
    }
    // Before a binding names a shake, and while the game rests, allow looks for itself and stops.
    for (const wanted of [false, true]) for (const [sample, answer] of [[[1, 0, 0, 9.8], 'granted'], [[1, null, null, null], 'unavailable'], [[1, 0, null, 9.8], 'unavailable']]) {
      const { win, handle, active, sent } = watched(); handle.want(wanted); active(!wanted);
      const asked = handle.allow(); await 0; assert.equal(win.listening(), 1); win.sample(sample);
      assert.equal(await asked, answer);
      assert.equal(win.listening(), 0);
      assert.deepEqual(sent, []);
    }
    const outside = watched({ permission: async () => { throw Error('no gesture'); } });
    await assert.rejects(outside.handle.allow(), /click handler/);
  });
  test('a grant that arrives late leaves nothing reading for a game that closed or stopped wanting it', async () => {
    for (const leave of ['close', 'unbind']) {
      let grant;
      const { win, abort, handle } = watched({ permission: () => new Promise(resolve => { grant = resolve; }) });
      handle.want(true);
      const asked = handle.allow();
      if (leave === 'close') abort.abort(); else handle.want(false);
      grant('granted'); await 0; await 0; await 0; win.sample([1, 0, 0, 9.8]);
      if (leave === 'close') await assert.rejects(asked, /session closed/); else assert.equal(await asked, 'granted');
      assert.equal(win.listening(), 0);
    }
  });
});

describe('a closed game', () => {
  test('rejects at once and asks nothing', async () => {
    let asked = 0;
    for (const options of [{ permission: async () => { asked++; return 'granted'; } }, {}, { api: false }]) {
      const { win, abort, handle } = watched(options);
      abort.abort();
      const answer = handle.allow();
      assert.equal(win.listening(), 0);
      await assert.rejects(answer, /session closed/);
    }
    assert.equal(asked, 0);
  });
  test('rejects when it closes while a sample is awaited', async () => {
    const { win, abort, handle } = watched();
    const answer = handle.allow();
    assert.equal(win.listening(), 1);
    abort.abort();
    await assert.rejects(answer, /session closed/);
    assert.equal(win.listening(), 0);
  });
});

test('a settled question leaves no listener on the session', async () => {
  const { win, abort, handle } = watched(), { signal } = abort, held = new Set();
  const { addEventListener, removeEventListener } = signal;
  signal.addEventListener = (name, fn, options) => { held.add(fn); addEventListener.call(signal, name, fn, options); };
  signal.removeEventListener = (name, fn) => { held.delete(fn); removeEventListener.call(signal, name, fn); };
  const answer = handle.allow();
  assert.equal(held.size, 1);
  win.sample([1, 0, 0, 9.8]);
  assert.equal(await answer, 'granted');
  assert.equal(held.size, 0);
});

describe('a page with export_shake!()', () => {
  const page = (options = {}) => devicePage({ shake: true, browser: sensor(), ...options });
  test('sends one shake to the worker, and none while suspended or closed', async () => {
    const { game, win, events } = await page();
    win.shake();
    assert.deepEqual(events().filter(e => e.name === 'Shake'), [{ name: 'Shake' }]);
    await game.suspend(true); assert.equal(win.listening(), 0);
    await game.suspend(false); assert.equal(win.listening(), 1);
    await game.rebind('roll Space'); assert.equal(win.listening(), 0);
    await game.close(); assert.equal(win.listening(), 0);
  });
  test('reads nothing while the browser has frozen it', async () => {
    const { game, win, doc, events } = await page({ away: { topic: 'away', most: 1000 } });
    assert.equal(win.listening(), 1);
    doc.dispatch('freeze'); assert.equal(win.listening(), 0);
    doc.dispatch('resume'); assert.equal(win.listening(), 1);
    win.shake(); assert.equal(events().filter(e => e.name === 'Shake').length, 1);
    await game.close();
  });
  test('an embedded page hands on the question only when it reads a shake', async () => {
    const source = await Bun.file('game/web/embed.mjs').text();
    const embed = shake => embedSource(source, undefined, undefined, false, false, shake);
    assert.match(embed(true), /\.\.\.\(true \? \{ async allowShake\(\)/);
    assert.match(embed(false), /\.\.\.\(false \? \{ async allowShake\(\)/);
  });

  test('a page without the export has no watcher and no allowShake', async () => {
    const { game, win, events } = await page({ shake: false });
    assert.equal(game.allowShake, undefined);
    assert.equal(win.listening(), 0);
    win.shake(); assert.deepEqual(events(), []);
  });
});

// The page, the worker and a game's release Wasm. Only the browser's window, sensor and GPU are stood in for.
test('a shaken phone presses the bound action once at one tick', async () => {
  const description = await readPage(games.greybox.dir);
  const build = ['build', '--locked', '--manifest-path', 'game/Cargo.toml', '-p', description.package, '--example'];
  const file = await cargoArtifact([...build, 'virtual_controls', '--release', '--target', 'wasm32-unknown-unknown'], { name: 'virtual_controls', kind: 'example', extension: 'wasm' });
  const shapes = compile(execFileSync(await cargoArtifact([...build, 'schema'], { name: 'schema', kind: 'example', executable: true }), { encoding: 'utf8' }), {}, '({ input, argumentsShape, seed, tickRate, actions })');
  const wire = compile(await readFile('game/web/wire.mjs', 'utf8'), { BRIDGE: true }, '({ encode, decode })');
  const refusalSource = await readFile('game/web/refusal.mjs', 'utf8');
  const wasm = new WebAssembly.Instance(await WebAssembly.compile(await readFile(file))).exports;
  const { pointerLock, wheel, shake: exported } = deviceFeatures(Object.keys(wasm));
  assert.equal(exported, true);
  assert.equal(deviceFeatures(['devices_lock']).shake, false);
  const pointer = wasm.session_new(1, 0n), presses = [];
  const counted = { ...wasm, devices_shake: at => { presses.push(wasm.next_tick(at)); return wasm.devices_shake(at); } };
  const win = sensor();
  const page = await devicePage({
    shake: true, pointerLock, wheel, actions: shapes.actions, bridge: true, startText: description.startText, browser: win,
    connect(built, receive) {
      const source = built['./worker.mjs'];
      const port = gameWorker('pipeline_hints' in wasm ? source : withoutWarmup(source), { receive, refusalSource, sidecars: true, flags: { BRIDGE: true } });
      Object.assign(port.env, shapes, wire, { bindEncoder: () => ({ wasm: counted, pointer, device: port.device, draw() {} }) });
      return port;
    },
  });
  const { game } = page;
  try {
    assert.equal(win.listening(), 0, 'its own bindings name no shake');
    const save = await game.save();
    const after = async (rows, act) => {
      await game.load(save);
      await game.rebind(rows);
      await game.advance(3);
      await act?.();
      return (await game.advance(4)).hash;
    };
    const still = await after('jump Space\njump Shake');
    assert.equal(win.listening(), 1);
    const shaken = await after('jump Space\njump Shake', () => win.shake());
    assert.equal(presses.length, 1);
    assert.notEqual(shaken, still, 'the player jumped');
    assert.equal(await after('jump Space', () => win.shake()), still, 'bindings without a shake read no motion');
    assert.equal(win.listening(), 0);
    assert.deepEqual(page.errors, []);
  } finally { await game.close(); }
}, 600_000);
