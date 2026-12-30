import { expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { suiteBrowser } from '../../tools/browser/launch.mjs';
import { documentFor } from './routes-publication.mjs';
import { webPublisher } from './support/browser.mjs';

// Pages with a parameter share a document, where a guide stays under the next one with the same part.
const app = live => `routes nav:
  home "/" Home render=build
  guide ${live ? '"/guide/:id" Guide' : '"/guide" Guide render=build'}
component App:
  view:
    main navigationKey=\`\${top(nav).id}\`:
      outlet
component Home:
  view:
    column:
      link "Install" href="/guide${live ? '/a' : ''}#install" testId="go"
      box height=2000
      h2 "Elsewhere" id="install"
component Guide:
${live ? '  props:\n    id: string\n' : ''}  view:
    column:
      link "Down" href="#install" testId="down"
${live ? '      link `After ${id}` href="/guide/b#install" testId="next"\n' : ''}      box height=3000
      h2 "Install" id="install" testId="part"
      box height=3000
`;

for (const engine of ['chromium', 'webkit']) for (const live of [false, true]) {
  test(`a link reaches a part of a routed page ${live ? 'with' : 'without'} a script: ${engine}`, async () => {
    const work = mkdtempSync(join(tmpdir(), 'page-parts-')), out = join(work, 'site');
    const browser = await suiteBrowser(engine);
    try {
      mkdirSync(join(work, 'app'));
      writeFileSync(join(work, 'app/app.contract'), app(live));
      writeFileSync(join(work, 'app/app.json'), JSON.stringify({ app: { id: 'dev.exact.parts', name: 'Parts' } }));
      const build = Bun.spawnSync([webPublisher(process.env.EXACT_BIN), '--static-web', 'build', join(work, 'app'), '--out', out]);
      expect(build.exitCode, build.stdout.toString() + build.stderr).toBe(0);
      const page = await browser.newPage({ viewport: { width: 390, height: 700 } });
      page.setDefaultTimeout(5000);
      const table = live && await Bun.file(join(out, 'routes.json')).json();
      await page.route('**/*', async route => {
        const { pathname } = new URL(route.request().url());
        const file = live ? documentFor(table, pathname).document : join(pathname, 'index.html');
        await route.fulfill({ contentType: 'text/html', body: await Bun.file(join(out, file)).text() });
      });
      const at = 'https://parts.example', guide = at + (live ? '/guide/a' : '/guide');
      // The part is at the top of the window, and a script moves the focus to it.
      const arrives = () => page.waitForFunction(live => {
        const part = [...document.querySelectorAll('[data-testid=part]')].at(-1);
        return part && Math.abs(part.getBoundingClientRect().top) < 2 && (!live || document.activeElement === part);
      }, live);
      const scrolled = top => page.waitForFunction(top => Math.abs(scrollY - top) < 2, top);

      await page.goto(at + '/');
      await page.getByTestId('go').click();
      await arrives();
      await page.evaluate(() => scrollTo(0, 500));
      await scrolled(500);
      await page.goBack();
      await scrolled(0);
      await page.goForward();
      await scrolled(500);
      if (engine === 'chromium') {
        await page.reload();
        await scrolled(500);
      }

      await page.goto(guide);
      for (let click = 0; click < 2; click++) {
        await page.getByTestId('down').click();
        await arrives();
        await page.evaluate(() => scrollTo(0, 0));
        await scrolled(0);
      }

      if (live) {
        await page.getByTestId('next').click();
        await page.waitForFunction(() => document.querySelectorAll('[id^=install]').length === 2);
        await arrives();
      }

      await page.goto('about:blank');
      await page.goto(guide + '#install');
      await arrives();
    } finally {
      await browser.close();
      rmSync(work, { recursive: true, force: true });
    }
  }, 60000);
}
