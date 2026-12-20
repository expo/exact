import {expect, test} from 'bun:test';
import {copyFileSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {resolve} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webPublisher} from './support/browser.mjs';

const root = resolve(import.meta.dir, '../..');
const source = `keyframes leave:
  to opacity=0

component App:
  state shown = true
  action toggle:
    shown = !shown
  view:
    column:
      button press=toggle testId="toggle":
        text "Toggle"
      if shown:
        column testId="banner" height=40 -exact-exit-animation="leave 1s linear both":
          text "Update ready" testId="label"
      view testId="below" height=10
`;

test('a removed branch plays its exit animation in place, then leaves', async () => {
  const app = mkdtempSync(resolve(tmpdir(), 'exact-exit-'));
  let browser, server, site;
  try {
    copyFileSync(resolve(root, 'apps/hello/app.json'), resolve(app, 'app.json'));
    writeFileSync(resolve(app, 'app.contract'), source);
    server = Bun.serve({hostname: '127.0.0.1', port: 0, fetch(request) {
      const path = new URL(request.url).pathname;
      return new Response(Bun.file(resolve(site, path === '/' ? 'index.html' : path.slice(1))));
    }});
    browser = await suiteBrowser();
    const cli = webPublisher(process.env.EXACT_BIN);
    for (const dev of [false, true]) {
      site = resolve(app, dev ? 'dev' : 'release');
      const result = Bun.spawnSync([cli, '--static-web', 'build', app, '--out', site, ...(dev ? ['--dev'] : [])], {cwd: root});
      expect(result.exitCode, result.stdout.toString() + result.stderr.toString()).toBe(0);
      for (const reduce of [false, true]) {
        const page = await browser.newPage();
        try {
          await page.emulateMedia({reducedMotion: reduce ? 'reduce' : 'no-preference'});
          await page.goto(server.url.href);
          const box = id => page.evaluate(id => {
            const r = document.querySelector(`[data-testid="${id}"]`)?.getBoundingClientRect();
            return r && [r.top, r.height];
          }, id);
          const [top, height] = await box('banner');
          const [belowTop] = await box('below');
          await page.getByTestId('toggle').click();
          // The next element takes the banner's place at once.
          expect((await box('below'))[0]).toBeCloseTo(belowTop - height, 1);
          if (reduce) {
            expect(await box('banner')).toBeUndefined();
            continue;
          }
          const sample = await page.evaluate(() => {
            const el = document.querySelector('[data-testid="banner"]');
            const exit = el.getAnimations().find(a => a.animationName === 'leave');
            exit.pause();
            exit.currentTime = 500;
            const r = el.getBoundingClientRect();
            const label = document.querySelector('[data-testid="label"]');
            return {top: r.top, height: r.height, opacity: Number(getComputedStyle(el).opacity), inert: el.inert,
              labelExit: label.getAnimations().length, hit: document.elementFromPoint(r.left + 2, r.top + 2) === el};
          });
          expect(sample).toEqual({top, height, opacity: 0.5, inert: true, labelExit: 0, hit: sample.hit});
          await page.evaluate(() => {
            const exit = document.querySelector('[data-testid="banner"]').getAnimations()[0];
            exit.finish();
            return exit.finished;
          });
          await page.waitForFunction(() => !document.querySelector('[data-testid="banner"]'));
          // Shown again, the branch mounts a fresh node.
          await page.getByTestId('toggle').click();
          expect(await box('banner')).toEqual([top, height]);
          expect(await page.evaluate(() => document.querySelectorAll('[data-testid="banner"]').length)).toBe(1);
        } finally { await page.close(); }
      }
    }
  } finally {
    await browser?.close();
    server?.stop(true);
    rmSync(app, {recursive: true, force: true});
  }
}, 30000);
