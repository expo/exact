import {expect, test} from 'bun:test';
import {copyFileSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {resolve} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webPublisher} from './support/browser.mjs';

const root = resolve(import.meta.dir, '../..');
const banner = `keyframes leave:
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
        column testId="banner" height=40 -exact-exit-animation="leave 60s linear both":
          text "Update ready" testId="label" -exact-exit-animation="leave 60s linear both"
      view testId="below" height=10
`;

const rows = `keyframes leave:
  to opacity=0

component App:
  state names = ["A", "B", "C"]
  action trim:
    names = names.filter(n => n == "C")
  view:
    column:
      button press=trim testId="trim":
        text "Trim"
      for name in names key=name:
        view testId=name height=40 scale=0.5 -exact-exit-animation="leave 60s linear both"
`;

const field = `keyframes leave:
  to opacity=0

component App:
  state shown = true
  state message = "editing"
  action hide:
    shown = false
  action left:
    message = "blurred"
  view:
    column:
      button press=hide retainFocus=true testId="hide":
        text "Hide"
      if shown:
        column testId="editor" -exact-exit-animation="leave 60s linear both":
          input blur=left testId="field" aria-label="Field"
      text message testId="message"
`;

async function checkRows(page) {
  const errors = [];
  page.on('pageerror', e => errors.push(e.message));
  const boxes = () => page.evaluate(() => [...document.querySelectorAll('[data-testid]:not(button)')]
    .map(n => {
      const {top, height} = n.getBoundingClientRect();
      return {id: n.dataset.testid, top, height, inert: n.inert};
    }).sort((a, b) => a.id.localeCompare(b.id)));
  const before = await boxes();
  expect(before.map(n => n.id)).toEqual(['A', 'B', 'C']);
  await page.getByTestId('trim').click();
  const [a, b, c] = before;
  const moved = {...c, top: a.top};
  expect(await boxes()).toEqual([{...a, inert: true}, {...b, inert: true}, moved]);
  await page.evaluate(() => {
    for (const a of document.getAnimations()) a.cancel();
  });
  await page.waitForFunction(() => !document.querySelector('[inert]'));
  expect(await boxes()).toEqual([moved]);
  expect(errors).toEqual([]);
}

async function checkField(page) {
  await page.getByTestId('field').focus();
  await page.getByTestId('hide').click();
  expect(await page.getByTestId('editor').count()).toBe(1);
  await page.waitForFunction(() => document.querySelector('[data-testid="message"]').textContent === 'blurred');
  await page.emulateMedia({reducedMotion: 'reduce'});
  await page.waitForFunction(() => !document.querySelector('[data-testid="editor"]'));
}

const feed = `keyframes leave:
  to opacity=0

source entries() -> string[]:
  url "https://feed.example/feed"

component App:
  resource feed = entries() as shape string[] else empty()
  action reload:
    refresh feed
  view:
    column:
      button press=reload testId="refresh":
        text "Refresh"
      for name in feed key=name:
        text name testId=name animation="leave 10s linear infinite" -exact-exit-animation="leave 60s linear both"
`;

async function checkFeed(page) {
  await page.getByTestId('news').waitFor();
  await page.getByTestId('refresh').click();
  await page.getByTestId('weather').waitFor();
  const news = page.locator('[data-testid="news"][inert]');
  expect(await news.count()).toBe(1);
  await news.evaluate(node => {
    for (const a of node.getAnimations()) {
      if (Number.isFinite(a.effect.getTiming().iterations)) a.finish();
    }
  });
  await news.waitFor({state: 'detached'});
}

async function checkBanner(page, reduce) {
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
    return;
  }
  const sample = await page.evaluate(() => {
    const el = document.querySelector('[data-testid="banner"]');
    const exit = el.getAnimations().find(a => a.animationName === 'leave');
    exit.pause();
    exit.currentTime = 30000;
    const r = el.getBoundingClientRect();
    const label = document.querySelector('[data-testid="label"]');
    return {top: r.top, height: r.height, opacity: Number(getComputedStyle(el).opacity), inert: el.inert,
      labelExit: label.getAnimations().length, hit: el.contains(document.elementFromPoint(r.left + 2, r.top + 2))};
  });
  expect(sample).toEqual({top, height, opacity: 0.5, inert: true, labelExit: 0, hit: false});
  // Mount the same key while its previous element is still leaving.
  await page.getByTestId('toggle').click();
  expect(await page.getByTestId('banner').count()).toBe(2);
  await page.evaluate(() => {
    const exit = document.querySelector('[data-testid="banner"][inert]').getAnimations()[0];
    exit.finish();
    return exit.finished;
  });
  await page.waitForFunction(() => !document.querySelector('[data-testid="banner"][inert]'));
  expect(await box('banner')).toEqual([top, height]);
  expect(await page.getByTestId('banner').count()).toBe(1);
}

test('exit animations retain removed branches and keyed rows until completion or cancellation', async () => {
  const app = mkdtempSync(resolve(tmpdir(), 'exact-exit-'));
  let browser, server, site;
  try {
    copyFileSync(resolve(root, 'apps/hello/app.json'), resolve(app, 'app.json'));
    server = Bun.serve({hostname: '127.0.0.1', port: 0, fetch(request) {
      const path = new URL(request.url).pathname;
      return new Response(Bun.file(resolve(site, path === '/' ? 'index.html' : path.slice(1))));
    }});
    browser = await suiteBrowser();
    const cli = webPublisher(process.env.EXACT_BIN);
    for (const [name, contract, check] of [
      ['feed', feed, checkFeed], ['rows', rows, checkRows],
      ['field', field, checkField], ['banner', banner, checkBanner],
    ]) {
      writeFileSync(resolve(app, 'app.contract'), contract);
      for (const dev of [false, true]) {
        site = resolve(app, name + (dev ? '-dev' : '-release'));
        const result = Bun.spawnSync([cli, '--static-web', 'build', app, '--out', site, ...(dev ? ['--dev'] : [])], {cwd: root});
        expect(result.exitCode, result.stdout.toString() + result.stderr.toString()).toBe(0);
        for (const reduce of check === checkBanner ? [false, true] : [false]) {
          const page = await browser.newPage();
          try {
            if (check === checkFeed) {
              const replies = [['news'], ['weather']];
              await page.route('https://feed.example/feed', route => route.fulfill({
                json: replies.shift(), headers: {'Access-Control-Allow-Origin': '*'},
              }));
            }
            await page.emulateMedia({reducedMotion: reduce ? 'reduce' : 'no-preference'});
            await page.goto(server.url.href);
            await check(page, reduce);
          } finally { await page.close(); }
        }
      }
    }
  } finally {
    await browser?.close();
    server?.stop(true);
    rmSync(app, {recursive: true, force: true});
  }
}, 30000);
