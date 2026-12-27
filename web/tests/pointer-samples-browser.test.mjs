import {expect, test} from 'bun:test';
import {resolve} from 'node:path';
import {publishedPage, withBrowserApp} from './support/browser.mjs';

test('a pointer batch keeps the corner once, then lift and cancellation separate strokes', async () => {
  await withBrowserApp('strokes', async (site, browser) => {
    const app = resolve(import.meta.dir, '../../apple/tool/tests/gestures/strokes');
    const page = await publishedPage(app, site, browser);
    const pad = page.getByTestId('pad');
    // Keep the browser's capture and release. Supply the pen history that an automated mouse lacks.
    await pad.evaluate(node => {
      const box = node.getBoundingClientRect();
      let first = true;
      node.addEventListener('pointermove', e => {
        if (!e.buttons) return;
        const x = box.left + node.clientLeft + 20, y = box.top + node.clientTop;
        const history = first ? [
          {clientX: x, clientY: y + 10, timeStamp: 9},
          {clientX: x, clientY: y + 70, timeStamp: 10},
          {clientX: x, clientY: y + 70, timeStamp: 10.5},
          {clientX: e.clientX, clientY: e.clientY, timeStamp: 11},
        ] : [];
        first = false;
        Object.defineProperty(e, 'getCoalescedEvents', {value: () => history});
      }, true);
    });
    const {x: left, y: top} = await pad.boundingBox();
    const x = left + 6, y = top + 6;
    const points = async () => (await page.getByTestId('points').textContent())
      .split('/').map(row => row.split(',').map(Number));
    await page.mouse.move(x + 20, y + 10);
    await page.mouse.down();
    await page.mouse.move(x + 90, y + 70);
    await page.mouse.up();
    const first = await points();
    expect(first.map(([x,y]) => [x,y])).toEqual([[20,10],[20,70],[90,70]]);
    expect(first.slice(1,3).map(p => p[2])).toEqual([10,11]);
    await page.mouse.move(x + 95, y + 10);
    await page.mouse.down();
    await page.mouse.move(x + 110, y + 10);
    await page.mouse.up();
    expect((await points()).map(p => p[0])).toEqual([95,110]);
    await page.mouse.down();
    await page.mouse.move(x + 110, y + 80);
    expect(await page.getByTestId('status').textContent()).toBe('2 saved, 2 pending');
    await pad.evaluate(node => node.dispatchEvent(new PointerEvent('pointercancel',
      {bubbles: true, isPrimary: true, pointerId: 1})));
    await page.mouse.up();
    expect(await page.getByTestId('status').textContent()).toBe('2 saved, 0 pending');
  });
}, 30000);
