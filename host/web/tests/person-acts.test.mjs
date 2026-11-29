// The person's acts on the web's wasm target (LLP 1123 D6): an act is an input event a person makes with a device,
// which the browser marks trusted; each listener for that event carries the act's mark while it runs, and the acts end
// together after their task. The wasm glue's own declarations run in a real page beside a stand-in `host` and
// `endAct`; Playwright's mouse and keyboard are the browser's own input, so their events are trusted, and a script's
// `click()` is not.
import { expect } from 'bun:test';
import { resolve } from 'node:path';
import { readFileSync } from 'node:fs';
import { suiteBrowser, chromium } from '../../../scripts/agent-launch.mjs';
import { need } from '../../../scripts/coverage.mjs';
import { glueDeclarations } from './glue-fixture.mjs';

const INPUT = readFileSync(resolve(import.meta.dir, '../wasm/input.js'), 'utf8');
const GLUE = glueDeclarations(INPUT, ['ACTS', 'attested', 'acts', 'ending', 'beginAct', 'heardAsAct', 'withAct', 'beginActs']);
const { unavailable } = chromium();
const check = need('chrome', unavailable);

const PAGE = `<!doctype html>
<div id="box"><button id="target" style="width:200px;height:100px">Press</button></div>
<input id="check" type="checkbox"><input id="field"><button id="other">Other</button>
<script>
  const host = { marking: true, act: false, trapped: false, incarnation: 1, effect: false };
  const isInputClick = () => false;
  window.heard = [];
  window.ended = 0;
  const endAct = () => window.ended++;
  ${GLUE}
  window.host = host;
  beginActs();
  const hear = (el, type, capture = false) =>
    el.addEventListener(type, e => heardAsAct(e, type, () => window.heard.push([type, el.id, host.act])), capture);
  const box = document.getElementById('box'), target = document.getElementById('target');
  hear(box, 'click', true);
  hear(target, 'click');
  hear(target, 'pointermove');
  hear(document.getElementById('other'), 'focus');
  for (const type of ['click', 'input', 'change']) hear(document.getElementById('check'), type);
  // A microtask a listener queues runs between listeners, outside the act
  target.addEventListener('click', () => queueMicrotask(() => window.heard.push(['microtask', 'target', host.act])));
  // An event a command with lineage raises within the act keeps its mark; any other an act's listener raises is bare
  window.raise = (effect) => document.getElementById('box').addEventListener('click', e => heardAsAct(e, 'click', () => {
    host.effect = effect;
    try { document.getElementById('other').focus(); } finally { host.effect = false; }
    document.getElementById('other').blur();
  }), { once: true });
</script>`;

check('an act is the trusted input event a person makes, whose listeners carry its mark, and the acts end once', async () => {
  const browser = await suiteBrowser('chromium');
  const page = await browser.newPage();
  try {
    await page.setContent(PAGE);
    // Each read waits for a task to pass, so every act begun before it has ended
    const state = () => page.evaluate(() => new Promise(done => setTimeout(() => done([window.heard.splice(0), window.ended]), 0)));
    const ended = async () => (await state())[1];
    // The browser's own click: the capture listener and the target's carry the mark, and nothing between them does.
    // Its down and its up end an act each, or one when the up comes before the down's act has ended
    await page.click('#target');
    const [click, ends] = await state();
    expect(click.filter(([type]) => type === 'click' || type === 'microtask')).toEqual([
      ['click', 'box', true], ['click', 'target', true], ['microtask', 'target', false],
    ]);
    expect([1, 2]).toContain(ends);
    // A script's click is no act, and nor are the trusted input and change it makes a checkbox raise
    await page.evaluate(() => { document.getElementById('target').click(); document.getElementById('check').click(); });
    const [scripted, none] = await state();
    expect(scripted.filter(([type]) => type !== 'microtask').every(([, , act]) => !act)).toBe(true);
    expect(scripted.map(([type]) => type)).toContain('change');
    expect(none).toBe(ends);
    // The person's click on the checkbox is an act; the change the browser raises from it is not
    await page.click('#check');
    const [checked] = await state();
    expect(checked.filter(([type]) => type === 'click' || type === 'change')).toEqual([['click', 'check', true], ['change', 'check', false]]);
    // A move with a button down is a drag, the act's; a hover is not
    const target = await page.locator('#target').boundingBox();
    await page.mouse.move(target.x + 10, target.y + 10);
    await page.mouse.move(target.x + 20, target.y + 20);
    const [hover] = await state();
    expect(hover.length > 0 && hover.every(([type, , act]) => type !== 'pointermove' || !act)).toBe(true);
    await page.mouse.down();
    await page.mouse.move(target.x + 30, target.y + 30);
    const [drag] = await state();
    expect(drag).toContainEqual(['pointermove', 'target', true]);
    await page.mouse.up();
    await state();
    // A focus the page's own script moves is trusted too, so focus begins no act
    await page.evaluate(() => document.getElementById('other').focus());
    const [focused] = await state();
    expect(focused).toEqual([['focus', 'other', false]]);
    // Within the act, a focus a command with lineage moves is the act's, and one its other effects move is not
    for (const effect of [true, false]) {
      await page.evaluate(effect => window.raise(effect), effect);
      await page.click('#target');
      const [raised] = await state();
      expect(raised.filter(([type]) => type === 'focus')).toEqual([['focus', 'other', effect]]);
    }
    // A wheel is one act, ended once; the end of one whose runner a reload replaced meanwhile is dropped
    const box = await page.locator('#target').boundingBox();
    await page.mouse.move(box.x + 5, box.y + 5);
    await state();
    // (Playwright's wheel does not wait for the page to hear it)
    const wheel = async (bump) => {
      await page.evaluate(bump => {
        window.wheeled = new Promise(done => addEventListener('wheel', () => { if (bump) host.incarnation++; done(); }, { once: true }));
      }, bump);
      await page.mouse.wheel(0, 10);
      await page.evaluate(() => window.wheeled);
      return ended();
    };
    const wheeled = await ended();
    expect(await wheel(false)).toBe(wheeled + 1);
    expect(await wheel(true)).toBe(wheeled + 1);
    // A page that does not mark acts runs every handler bare and ends none
    await page.evaluate(() => { window.host.marking = false; });
    const unmarked = await ended();
    await page.click('#target');
    const [bare, after] = await state();
    expect(bare.filter(([type]) => type === 'click').every(([, , act]) => !act)).toBe(true);
    expect(after).toBe(unmarked);
  } finally {
    await page.close();
  }
});
