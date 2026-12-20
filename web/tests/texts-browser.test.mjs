import {test, expect} from 'bun:test';
import {cpSync, existsSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {resolve} from 'node:path';
import {cdpBrowser} from '../../tools/browser/launch.mjs';
import {fixtureReady, webPublisher} from './support/browser.mjs';

const exact = webPublisher(process.env.EXACT_WEB_PUBLISHER);
const fixture = resolve(import.meta.dir, '../../apps/web-fixture/texts');
const stored = "localStorage.getItem('exact:locale:dev.exact.web.texts')";

async function publication(source, check) {
  const dir = mkdtempSync(resolve(tmpdir(), 'exact-texts-'));
  let browser, server;
  try {
    const app = resolve(dir, 'app'), site = resolve(dir, 'site');
    cpSync(fixture, app, {recursive:true});
    if (source) writeFileSync(resolve(app, 'app.contract'), source);
    const build = Bun.spawnSync([exact, '--static-web', 'build', app, '--out', site, '--json']);
    expect(build.exitCode, build.stdout.toString() + build.stderr.toString()).toBe(0);
    expect(existsSync(resolve(site, 'exact-texts/en.json'))).toBe(false);
    const requests = [];
    server = Bun.serve({hostname:'127.0.0.1', port:0, fetch(req) {
      const path = new URL(req.url).pathname;
      if (path === '/' || path === '/settings') return new Response(Bun.file(site + path + '/index.html'));
      requests.push(path);
      return new Response(Bun.file(site + path));
    }});
    browser = await cdpBrowser();
    async function open(locale, path = '/') {
      requests.length = 0;
      const {sessionId} = await browser.page('about:blank');
      const send = (method, params = {}) => browser.cdp.send(method, params, sessionId);
      async function evaluate(expression) {
        const r = await send('Runtime.evaluate', {expression, returnByValue:true, awaitPromise:true});
        if (r.exceptionDetails) throw Error(JSON.stringify(r.exceptionDetails));
        return r.result.value;
      }
      const press = id => evaluate(`document.querySelector('[data-testid="${id}"]').click()`);
      await send('Emulation.setLocaleOverride', {locale});
      await send('Network.setUserAgentOverride', {userAgent:'Exact test', acceptLanguage:locale});
      await send('Page.enable');
      async function load(route = path) {
        await evaluate('window.departing = true');
        await send('Page.navigate', {url:new URL(route, server.url).href});
        await fixtureReady({evaluate}, locale,
          `!window.departing && document.readyState==='complete' && navigator.language===${JSON.stringify(locale)}`);
      }
      await load();
      return {evaluate, press, load};
    }
    await check(open, requests);
  } finally {
    server?.stop(true);
    await browser?.close();
    rmSync(dir, {recursive:true, force:true});
  }
}

test('a page fetches only the matching table and falls back per key across a press', async () => {
  await publication(null, async (open, requests) => {
    const read = "[...document.querySelectorAll('[data-testid]')].map(n=>n.textContent)";
    for (const [locale, before, after, asset] of [
      ['en-US', ['1 items','Add'], ['2 items','Add'], null],
      ['de-DE', ['1 Dinge','Mehr'], ['2 Dinge','Mehr'], '/exact-texts/de.json'],
      ['de-AT', ['1 Sachen','Add'], ['2 Sachen','Add'], '/exact-texts/de-AT.json'],
    ]) {
      const {evaluate, press} = await open(locale);
      await fixtureReady({evaluate}, locale, `${read}[0]===${JSON.stringify(before[0])}`);
      expect(await evaluate(read), locale).toEqual(before);
      await press('run');
      expect(await evaluate(read), locale).toEqual(after);
      expect(requests, locale).toEqual(asset ? [asset] : []);
    }
  });
}, 120000);

test('setLocale changes the texts and resolved locale together and reset follows the browser', async () => {
  await publication(`component App:
  resource clock = exactTime()
  state count = 1
  state invalid = "bad_tag"
  action german:
    setLocale("de-DE")
  action system:
    setLocale("")
  action refused:
    setLocale("de-AT")
    setLocale(invalid)
  view:
    column:
      text t("count", n=count.toString()) testId="label"
      button press=german testId="german":
        text t("add")
      text clock.resolvedLocale testId="resolved"
      button "System" press=system testId="system"
      button "Refused" press=refused testId="refused"
`, async (open, requests) => {
    const {evaluate, press, load} = await open('en-US');
    const read = "['label','german','resolved'].map(id=>document.querySelector('[data-testid='+id+']').textContent)";
    const english = ['1 items','Add','en'], german = ['1 Dinge','Mehr','de'];
    async function shows(label, expected) {
      await fixtureReady({evaluate}, label, `${read}[0]===${JSON.stringify(expected[0])}`);
      expect(await evaluate(read), label).toEqual(expected);
      expect(await evaluate('document.documentElement.lang'), label).toBe(expected[2]);
    }
    await shows('first load', english);
    await press('refused');
    expect(await evaluate('localStorage.length')).toBe(0);
    await evaluate("const picker = document.querySelector('[data-testid=german]'); picker.click(); picker.click()");
    await shows('German', german);
    expect(requests).toEqual(['/exact-texts/de.json']);
    expect(await evaluate(stored)).toBe('de-DE');
    await load();
    await shows('reloaded', german);
    await press('system');
    await shows('system', english);
    expect(await evaluate(stored)).toBeNull();
    await load();
    await shows('reloaded on the system locale', english);
    const austrian = await open('de-AT');
    await fixtureReady(austrian, 'Austrian table', `${read}[0]==='1 Sachen'`);
    await austrian.press('german');
    await fixtureReady(austrian, 'German override', `${read}[0]==='1 Dinge'`);
    await austrian.evaluate("dispatchEvent(new Event('languagechange'))");
    expect(await austrian.evaluate(read)).toEqual(german);
    await austrian.press('system');
    expect(await austrian.evaluate(read)).toEqual(['1 Sachen','Add','de-AT']);
  });
}, 120000);

test('a language picker without translated labels saves the app preference without fetching texts', async () => {
  await publication(`component App:
  action change:
    setLocale("de")
  view:
    button "Switch" press=change testId="switch"
`, async (open, requests) => {
    const {evaluate, press} = await open('en-US');
    await press('switch');
    expect(await evaluate(stored)).toBe('de');
    expect(requests).toEqual([]);
  });
}, 120000);

test('a picker on the settings route changes the language on the home route', async () => {
  await publication(`routes nav:
  home "/" render=build
  settings "/settings" render=build
component App:
  action change:
    setLocale("de")
  view:
    column:
      text t("add") testId="label"
      if top(nav).name == "settings":
        button "Switch" press=change testId="switch"
`, async open => {
    const page = await open('en-US', '/settings');
    await page.press('switch');
    expect(await page.evaluate(stored)).toBe('de');
    const german = "document.querySelector('[data-testid=label]')?.textContent==='Mehr'";
    await fixtureReady(page, 'settings', german);
    await page.load('/');
    await fixtureReady(page, 'home', german);
    expect(await page.evaluate("document.querySelector('[data-testid=switch]')===null")).toBe(true);
  });
}, 120000);
