import {expect, test} from 'bun:test';
import {suiteBrowser} from '../../../../tools/browser/launch.mjs';

test('ink-canvas edits pending strokes and applies every changed version', async () => {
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
  } finally {
    await browser.close();
  }
});
