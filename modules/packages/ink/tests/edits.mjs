import {expect, test} from 'bun:test';
import {suiteBrowser} from '../../../../tools/browser/launch.mjs';

async function onPad(check) {
  const browser = await suiteBrowser();
  try {
    const page = await browser.newPage();
    await page.setContent('<div style="width:200px;height:100px"></div>');
    const source = await Bun.file(import.meta.dir + '/../web/ink.mjs').text();
    await page.addScriptTag({type: 'module', content: source + '\nwindow.Pad = roster["ink-canvas"].view;'});
    await page.evaluate(() => {
      window.log = [];
      window.pad = new Pad({
        element: document.querySelector('div'),
        props: {strokes: [], inkColor: '#+12345'},
        events: {emit: (name, drawing) => log.push([name, drawing.strokes?.map(s => s.color)])},
      });
    });
    await check(page);
  } finally {
    await browser.close();
  }
}

test('ink-canvas edits pending strokes and applies every changed version', () =>
  onPad(async page => {
    await page.mouse.click(50, 25);
    expect(await page.evaluate(() => {
      pad.setProps({strokes: [], inkColor: '#ff0000', recolorVersion: 1});
      const line = {points: [{x: 0, y: 0}], color: '#ffffff', width: 1, tool: 'pen'};
      pad.setProps({strokes: [line, line, {...line, points: []}], undoVersion: 1, recolorVersion: 2});
      pad.setProps({strokes: [], clearVersion: 1});
      pad.setProps({strokes: [], clearVersion: 2});
      return log;
    })).toEqual([
      ['strokeBegan', undefined], ['strokeEnded', ['#000000']],
      ['edited', ['#ff0000']], ['edited', ['#000000']],
      ['edited', []], ['edited', []],
    ]);
  }));

test('ink-canvas keeps a newer stroke and a live pointer through delayed echoes', () =>
  onPad(async page => {
    await page.mouse.click(50, 25);
    const first = await page.evaluate(() => pad.strokes);
    await page.mouse.click(80, 25);
    const second = await page.evaluate(() => pad.strokes);
    await page.mouse.down();
    await page.evaluate(strokes => pad.setProps({strokes}), first);
    await page.mouse.up();
    expect(await page.evaluate(strokes => {
      pad.setProps({strokes, undoVersion: 1});
      return log.slice(-2);
    }, second)).toEqual([
      ['strokeEnded', ['#000000', '#000000', '#000000']],
      ['edited', ['#000000', '#000000']],
    ]);
    await page.evaluate(strokes => pad.setProps({strokes, undoVersion: 1}), first);
    expect(await page.locator('polyline').count()).toBe(1);
  }));

test('ink-canvas requires pen input and saves the selected brush', () =>
  onPad(async page => {
    await page.evaluate(() => pad.setProps({
      strokes: [], drawingPolicy: 'pencilOnly', tool: 'marker', inkWidth: 7,
    }));
    await page.mouse.click(50, 25);
    expect(await page.evaluate(() => log)).toEqual([]);
    const cdp = await page.context().newCDPSession(page);
    for (const type of ['mousePressed', 'mouseReleased']) {
      await cdp.send('Input.dispatchMouseEvent', {
        type, x: 50, y: 25, button: 'left', pointerType: 'pen', clickCount: 1,
      });
    }
    await page.evaluate(() => pad.setProps({strokes: [], tool: 'pencil', inkWidth: -1}));
    await page.mouse.click(80, 25);
    expect(await page.evaluate(() => pad.strokes.map(s => [s.tool, s.width])))
      .toEqual([['marker', 7], ['pencil', 0.1]]);
  }));

test('ink-canvas discards a pointer with no samples when the guide collapses', () =>
  onPad(async page => {
    await page.evaluate(() => {
      document.addEventListener('pointerdown', () => { pad.pad.style.width = '0'; }, true);
    });
    await page.mouse.click(50, 25);
    expect(await page.locator('polyline').count()).toBe(0);
    expect(await page.evaluate(() => pad.strokes.length)).toBe(0);
  }));
