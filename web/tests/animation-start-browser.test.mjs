import {expect, setDefaultTimeout, test} from 'bun:test';
import {copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {publishedPage} from './support/browser.mjs';

setDefaultTimeout(60_000);
// A note crosses the playhead, where its offset is zero, half way through its animation.
const app = `type Note = { atMs: number }
keyframes pass:
  from translate="200px 0px"
  to translate="-200px 0px"
component App:
  state start: number? = none
  state shown = true
  state moving = true
  state notes = [Note(atMs=1000), Note(atMs=60000)]
  action play:
    start = some(performanceNow())
  action seek:
    start = some(performanceNow() - 59000)
  action toggle:
    shown = !shown
  action hold:
    moving = !moving
  view:
    column width=400:
      button "Play" testId="play" press=play
      button "Seek" testId="seek" press=seek
      button "Toggle" testId="toggle" press=toggle
      button "Hold" testId="hold" press=hold
      text (start ?? 0).toString() testId="start"
      if shown:
        for note in notes key=note.atMs:
          box testId=\`note-\${note.atMs}\` width=20 height=20 animation="pass 2s linear both" animation-play-state=(moving ? "running" : "paused") -exact-animation-start-time=(start == none ? none : some((start ?? 0) + note.atMs - 1000))
        box testId="brief" width=20 height=20 animation="pass 2s linear" -exact-animation-start-time=start
      box testId="fixed" width=20 height=20 animation="pass 1000s linear both" -exact-animation-start-time=-500000
`;

for (const engine of ['chromium', 'firefox', 'webkit']) for (const mode of ['release', 'development']) {
  test(`${engine}/${mode}: a note crosses the playhead at its time of the session clock`, async () => {
    const folder = mkdtempSync(join(tmpdir(), 'exact-animation-start-'));
    let browser;
    try {
      const source = join(folder, 'app');
      mkdirSync(source);
      copyFileSync(new URL('../../apps/hello/app.json', import.meta.url), join(source, 'app.json'));
      writeFileSync(join(source, 'app.contract'), app);
      browser = await suiteBrowser(engine);
      const page = await publishedPage(source, join(folder, 'site'), browser, {flags: mode === 'development' ? ['--dev'] : []});
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      // How far the note is from its place at the time of the frame, in milliseconds.
      const drift = atMs => page.evaluate(atMs => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => {
        const start = Number(document.querySelector('[data-testid=start]').textContent);
        const x = parseFloat(getComputedStyle(document.querySelector(`[data-testid=note-${atMs}]`)).translate);
        done({x, late: start + atMs - x * 5 - document.timeline.currentTime, clock: performance.now() - document.timeline.currentTime});
      }))), atMs);
      const onTime = async atMs => {
        const {x, late, clock} = await drift(atMs);
        expect(Math.abs(x), `the note at ${atMs} is under way`).toBeLessThan(200);
        expect(Math.abs(late), `the note at ${atMs} is ${late} ms late`).toBeLessThan(50);
        expect(Math.abs(clock)).toBeLessThan(50);
      };
      const press = id => page.getByTestId(id).click();
      const started = old => page.waitForFunction(old => document.querySelector('[data-testid=start]').textContent !== old, old);

      const {x} = await page.getByTestId('fixed').evaluate(el => ({x: parseFloat(getComputedStyle(el).translate)}));
      expect(Math.abs(x), 'a literal start').toBeLessThan(15);

      await press('play');
      await started('0');
      await onTime(1000);
      expect((await drift(60000)).x, 'the later note waits').toBe(200);

      // The browser moves the note, so the session writes nothing.
      const writes = await page.evaluate(() => new Promise(done => {
        let count = 0, frames = 0;
        const observer = new MutationObserver(records => count += records.length);
        observer.observe(document, {subtree: true, childList: true, attributes: true, characterData: true});
        const frame = () => ++frames < 20 ? requestAnimationFrame(frame) : done(count);
        requestAnimationFrame(frame);
      }));
      expect(writes).toBe(0);

      const first = await page.getByTestId('start').textContent();
      await page.getByTestId('brief').evaluate(el => Promise.all(el.getAnimations().map(animation => animation.finished)));
      await press('seek');
      await started(first);
      await onTime(60000);
      await press('toggle');
      await page.getByTestId('note-60000').waitFor({state: 'detached'});
      await press('toggle');
      await page.getByTestId('note-60000').waitFor();
      await onTime(60000);

      // A new take starts every animation again, also one that ended without a fill.
      const second = await page.getByTestId('start').textContent();
      await press('play');
      await started(second);
      await onTime(1000);
      expect(await page.getByTestId('brief').evaluate(el => getComputedStyle(el).translate)).not.toBe('none');

      // A paused note stays, and meets the clock again when it goes on.
      await press('hold');
      await page.waitForFunction(() => document.querySelector('[data-testid=note-1000]').getAnimations()[0].playState === 'paused');
      const held = (await drift(1000)).x;
      expect((await drift(1000)).x).toBe(held);
      await press('hold');
      await page.waitForFunction(() => document.querySelector('[data-testid=note-1000]').getAnimations()[0].playState === 'running');
      await onTime(1000);
      expect(errors).toEqual([]);
    } finally {
      await browser?.close();
      rmSync(folder, {recursive: true, force: true});
    }
  });
}
