import { afterAll, beforeAll, expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { suiteBrowser } from '../../tools/browser/launch.mjs';
import { tool } from '../../tools/browser/paths.mjs';

const root = resolve(import.meta.dir, '../..');
const cli = process.env.EXACT_LIST_MAXIMUM_CLI ?? tool(root, 'exact', ['-p', 'exact-cli', '--bin', 'exact']);
// The scroller travels 300px. The bar's range ends halfway, so it reaches full size at 150px.
const source = `keyframes grow:
  from scale=0.5
  to scale=1

component App:
  view:
    column timeline-scope="--feed":
      scroll height=100 width=100 scroll-timeline-name="--feed" testId="scroller":
        view height=400
      view animation="grow 1s linear both" animation-timeline="--feed" animation-range="0% 50%" width=100 height=10 testId="bar"
`;

let browser, work;
beforeAll(async () => {
  browser = await suiteBrowser('chromium');
  work = mkdtempSync(join(tmpdir(), 'exact-scroll-timeline-'));
});
afterAll(async () => {
  await browser?.close();
  rmSync(work, { recursive: true, force: true });
});

for (const dev of [false, true]) {
  test(`a published animation follows a named scroll timeline in Chrome (dev=${dev})`, async () => {
    const app = join(work, `timeline-${dev}`), out = join(app, 'out');
    mkdirSync(app);
    writeFileSync(join(app, 'app.json'), '{"name":"Timeline","app":{"id":"dev.exact.timeline","name":"Timeline"}}');
    writeFileSync(join(app, 'app.contract'), source);
    const result = Bun.spawnSync([cli, '--static-web', 'build', app, '--out', out, '--json', ...(dev ? ['--dev'] : [])], { cwd: root });
    expect(result.exitCode, result.stdout.toString() + result.stderr.toString()).toBe(0);
    const html = readFileSync(join(out, 'index.html'), 'utf8');
    const server = Bun.serve({ hostname: '127.0.0.1', port: 0, fetch: () => new Response(html, { headers: { 'content-type': 'text/html' } }) });
    const page = await browser.newPage();
    try {
      await page.goto(server.url.href);
      const scroller = page.getByTestId('scroller'), bar = page.getByTestId('bar');
      await bar.waitFor();
      const readings = [];
      for (const top of [0, 75, 150, 300, 30]) {
        await scroller.evaluate((node, y) => { node.scrollTop = y; }, top);
        await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
        readings.push([top, await bar.evaluate(node => node.getBoundingClientRect().width)]);
      }
      console.info(JSON.stringify({ dev, readings }));
      for (const [top, width] of readings) {
        expect(width, `bar width at scrollTop ${top}`).toBeCloseTo(100 * (0.5 + 0.5 * Math.min(top / 150, 1)), 1);
      }
    } finally {
      await page.context().close();
      server.stop(true);
    }
  });
}
