/** `orientationlock` in a page's real full screen, with a stand-in for the screen that turns. */
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { suiteBrowser } from '../../tools/browser/launch.mjs';
import { publishedPage, until } from './support/browser.mjs';

const engine = process.env.EXACT_WINDOW_BROWSER ?? 'chromium';
const source = `routes nav:
  home "/" Home
  detail "/detail" Detail
  sheet "/sheet" modal Sheet
  notfound Missing
component App:
  state lock = "landscape"
  state other = "none"
  state shown = true
  state wide = false
  action widen:
    wide = true
  action enter:
    requestFullscreen()
  action leave:
    exitFullscreen()
  action set(word: string):
    lock = word
  action also(word: string):
    other = word
  action toggle:
    shown = !shown
  action open(url: string):
    nav = push(nav, url)
  action close:
    nav = back(nav)
  provide:
    lock = lock
    other = other
    shown = shown
    close = close
  view:
    column:
      button "enter" press=enter
      button "leave" press=leave
      for word in ["portrait", "landscape-secondary", "natural", "current", "any", "none"] key=word:
        button word press=set(word)
        button \`also \${word}\` press=also(word)
      button "toggle" press=toggle
      button "detail" press=open("/detail")
      button "sheet" press=open("/sheet")
      button "back" press=close
      button "widen" press=widen
      main position="relative" height=300 width=(wide ? 800 : 400):
        outlet
component Home:
  inject:
    lock: string
    other: string
    shown: bool
  view:
    column:
      column display=(shown ? "flex" : "none"):
        text "Clip" orientationlock=lock
      text "Caption" orientationlock=other
component Detail:
  view:
    text "Detail page"
component Sheet:
  inject:
    close: action
  view:
    column orientationlock="portrait-primary":
      button "done" press=close
component Missing:
  props:
    url: string
  view:
    text url
`;
let work, browser, site = 0;
beforeAll(async () => {
  work = mkdtempSync(join(tmpdir(), 'orientation-lock-'));
  const split = source.replace('home "/" Home\n  detail', 'home "/" split Home width=280 minWidth=600:\n    detail');
  for (const [name, contract] of [['app', source], ['split', split]]) {
    mkdirSync(join(work, name));
    writeFileSync(join(work, name, 'app.contract'), contract);
    writeFileSync(join(work, name, 'app.json'), '{"app":{"name":"Turn","id":"org.example.turn"}}');
  }
  browser = await suiteBrowser(engine);
}, 120000);
afterAll(async () => {
  await browser?.close();
  if (work) rmSync(work, { recursive: true, force: true });
});

/** A phone held upright. It logs each request, and `refuse` names the error that a lock ends with. */
function phone() {
  const log = window.log = [];
  const screenOrientation = window.held = {
    type: 'portrait-primary', angle: 0,
    async lock(word) {
      log.push(word);
      if (window.refuse) throw new DOMException('no', window.refuse);
    },
    unlock() { log.push('unlock'); },
  };
  Object.defineProperty(Screen.prototype, 'orientation', { configurable: true, get: () => screenOrientation });
}

async function open(run, init = phone, app = 'app') {
  const page = await publishedPage(join(work, app), join(work, `site${site++}`), browser, { init });
  const errors = [], warnings = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => message.text().startsWith('orientationlock') && warnings.push(message.text()));
  const press = name => page.getByRole('button', { name, exact: true }).click();
  const full = async name => {
    await page.evaluate(() => {
      window.changed = new Promise(done => document.addEventListener('fullscreenchange', () => done(), { once: true }));
    });
    await press(name);
    await page.evaluate(() => window.changed);
  };
  const log = () => page.evaluate(() => new Promise(done => requestAnimationFrame(() => done(window.log.splice(0)))));
  try {
    await run({
      page, press, log, warnings,
      enter: () => full('enter'),
      leave: () => full('leave'),
    });
    expect(errors).toEqual([]);
  } finally {
    await page.close();
  }
}

// A browser gives full screen to one page at a time.
test.serial('a lock begins with full screen, follows the page and ends with full screen', () => open(async ({ page, press, log, warnings, enter, leave }) => {
  await press('portrait');
  expect(await log()).toEqual([]);
  await enter();
  expect(await log()).toEqual(['portrait']);
  for (const [name, asked] of [
    ['landscape-secondary', ['landscape-secondary']], ['also none', []], ['toggle', ['unlock']], ['toggle', ['landscape-secondary']],
    ['natural', ['portrait-primary']], ['any', ['unlock']], ['also portrait', ['portrait']], ['also none', ['unlock']],
  ]) {
    await press(name);
    expect(await log(), name).toEqual(asked);
  }
  // The direction at the start stays when the screen turns.
  await press('current');
  expect(await log()).toEqual(['portrait-primary']);
  await page.evaluate(() => { Object.assign(held, { type: 'landscape-primary', angle: 90 }); dispatchEvent(new Event('resize')); });
  expect(await log()).toEqual([]);
  await press('natural');
  expect(await log()).toEqual([]);
  await press('current');
  expect(await log()).toEqual(['landscape-primary']);
  await leave();
  expect(await log()).toEqual(['unlock']);
  await press('landscape-secondary');
  expect(await log()).toEqual([]);
  await enter();
  expect(await log()).toEqual(['landscape-secondary']);
  expect(warnings).toEqual([]);
}), 60000);

test.serial('a covered page lets go, a sheet and the page under it both count, and a conflict asks for nothing', () => open(async ({ press, log, warnings, enter, leave }) => {
  await press('portrait');
  await enter();
  expect(await log()).toEqual(['portrait']);
  await press('sheet');
  expect(await log()).toEqual(['portrait-primary']);
  await press('done');
  expect(await log()).toEqual(['portrait']);
  await press('detail');
  expect(await log()).toEqual(['unlock']);
  await press('back');
  expect(await log()).toEqual(['portrait']);
  await press('also landscape-secondary');
  expect(await log()).toEqual(['unlock']);
  const conflict = 'orientationlock: no orientation satisfies every request on this page, so none applies.';
  expect(warnings).toEqual([conflict]);
  await leave();
  await enter();
  expect(await log()).toEqual([]);
  expect(warnings).toEqual([conflict, conflict]);
  await press('also any');
  expect(await log()).toEqual(['portrait']);
}), 60000);

test.serial('a split list asks only while visible beside the detail', () => open(async ({ page, press, log, enter }) => {
  await enter();
  expect(await log()).toEqual(['landscape']);
  await press('detail');
  await page.getByText('Detail page').waitFor();
  await page.getByText('Clip').waitFor({ state: 'hidden' });
  expect(await log()).toEqual(['unlock']);
  await press('widen');
  await page.getByText('Clip').waitFor();
  expect(await log()).toEqual(['landscape']);
}, phone, 'split'), 60000);

test.serial('a refused or missing lock says so once, and a replaced one says nothing', async () => {
  await open(async ({ page, press, log, warnings, enter }) => {
    await page.evaluate(() => { refuse = 'NotSupportedError'; });
    await press('portrait');
    await enter();
    expect(await log()).toEqual(['portrait']);
    await until(() => warnings.length, 'warning');
    await press('also portrait');
    expect(await log()).toEqual([]);
    expect(warnings).toHaveLength(1);
    expect(warnings[0]).toStartWith('orientationlock: the browser did not turn the screen to portrait.');
    await page.evaluate(() => { refuse = 'AbortError'; });
    await press('also none');
    await press('natural');
    expect(await log()).toEqual(['portrait-primary']);
    expect(warnings).toHaveLength(1);
    await page.evaluate(() => { held.lock = () => Promise.reject(); });
    await press('portrait');
    await until(() => warnings.length === 2, 'warning for a rejection without a reason');
  });
  await open(async ({ page, warnings, enter, leave }) => {
    await enter();
    await until(() => warnings.length, 'warning');
    await leave();
    expect(warnings).toEqual(['orientationlock: this browser cannot turn the screen. Lay the page out for both orientations.']);
    expect(await page.evaluate(() => typeof screen.orientation)).toBe('undefined');
  }, () => Object.defineProperty(Screen.prototype, 'orientation', { configurable: true, value: undefined }));
}, 60000);
