import '../bun-pin.mjs';
import assert from 'node:assert/strict';
import { test } from 'bun:test';
import { devicePage, pointer } from './device-harness.mjs';

const SLOTS = ['First', 'Second', 'Third', 'Fourth', 'Fifth', 'Sixth'], PHASES = ['Down', 'Move', 'Up', 'Cancel'];
const finger = (page, type, id, x = id) => page.canvas.dispatch(type, { ...pointer(id, 1, [10 + x, 20]), pointerType: 'touch' });

/** Each contact a page sent, as its slot's index, phase and x in points. */
const read = {
  keys: page => page.sent.filter(m => m.type === 'input' && m.kind.name === 'Contact').map(({ kind }) => [SLOTS.indexOf(kind[0].name), kind[1].phase.name, kind[1].position[0] / 64]),
  devices: page => page.events().filter(e => e.name === 'Pointer').map(e => [e[0][4] >> 2, PHASES[e[0][4] & 3], e[0][0] - 10]),
};

async function five(form, mutate) {
  const page = await devicePage({ devices: form === 'devices', keys: {}, multiTouch: true, mutate });
  try {
    const captured = [];
    page.canvas.setPointerCapture = id => captured.push(id);
    page.clear();
    for (const id of [11, 12, 13, 14, 15]) finger(page, 'pointerdown', id);
    finger(page, 'pointermove', 14, 40);
    finger(page, 'pointerup', 12);
    finger(page, 'lostpointercapture', 12);
    finger(page, 'pointermove', 12, 90);
    finger(page, 'pointerdown', 16);
    finger(page, 'pointercancel', 11, 0);
    assert.deepEqual(captured, [11, 12, 13, 14, 15, 16], 'each finger is captured');
    assert.deepEqual(read[form](page), [
      [0, 'Down', 11], [1, 'Down', 12], [2, 'Down', 13], [3, 'Down', 14], [4, 'Down', 15],
      [3, 'Move', 40], [1, 'Up', 12], [1, 'Down', 16], [0, 'Cancel', 11],
    ]);
    page.clear();
    page.win.dispatch('blur');
    if (form === 'keys') assert.deepEqual(read.keys(page).sort(), [[1, 'Cancel', 16], [2, 'Cancel', 13], [3, 'Cancel', 40], [4, 'Cancel', 15]]);
    page.clear();
    for (let id = 20; id < 37; id++) finger(page, 'pointerdown', id);
    assert.equal(read[form](page).length, 16, 'the page starts again with every slot free');
    assert.match(String(page.errors), /a contact beyond 16 is ignored/);
  } finally { await page.game.close(); }
}

for (const form of ['keys', 'devices']) test(`five fingers keep their slots on a page with ${form}`, () => five(form));

test('seeded: a page that keeps the first contact alone is refused', async () => {
  const alone = source => source.replace("MULTI_TOUCH ? phase !== 'Down' && !contacts.has(e.pointerId) : ", '').replace("true ? phase !== 'Down' && !contacts.has(e.pointerId) : ", '');
  await assert.rejects(five('keys', alone), /each finger is captured/);
});

test('a page without multiTouch sends its one pointer', async () => {
  const page = await devicePage({ devices: false, keys: {} });
  try {
    page.clear();
    finger(page, 'pointerdown', 1);
    finger(page, 'pointerdown', 2);
    assert.deepEqual(page.sent.map(m => m.kind.name), ['Pointer']);
  } finally { await page.game.close(); }
});

test('multiTouch and captured look are refused together', () =>
  assert.rejects(devicePage({ multiTouch: true, pointerLock: true }), /do not share a page; fix: remove multiTouch/));
