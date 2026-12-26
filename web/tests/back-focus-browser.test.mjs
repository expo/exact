import {afterAll, beforeAll, describe, test, expect} from 'bun:test';
import {mkdtempSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {inBrowser, publishLiteral} from './route-loading/literal-browser.mjs';
import {prose} from './support/published-pages.mjs';
import {webPublisher} from './support/browser.mjs';

describe('Back returns to the control and the place that a document left', () => {
  let dir, sites, stateful;
  beforeAll(() => {
    dir = mkdtempSync(join(tmpdir(), 'exact-back-focus-'));
    const cli = webPublisher(process.env.EXACT_WEB_PUBLISHER);
    // A password keeps the keys of ordinary rows out of the browser's history.
    sites = [false, true].map(secret => publishLiteral(dir, secret ? 'secret' : 'open', `routes nav:
  home "/":
    a "/a"
    b "/b"
  notfound render=build
component App:
  state added = false
  action add:
    added = true
  action follow(url: string):
    nav = go(nav, url)
  view:
    column navigationKey=\`\${top(nav).id}\` navigate=follow:
      if added:
        link "Cart" href="/"
      for visit in stack(nav) key=visit.id:
        column navigationKey=\`\${visit.id}\`:
          h1 \`Page \${visit.name}\`
          link \`Home from \${visit.name}\` href="/"
          link \`B from \${visit.name}\` href="/b"
          link \`A from \${visit.name}\` href="/a"
          scroll height=100 testId=\`box-\${visit.name}\`:
            text "Box" height=1000
${['home', 'a', 'b'].map(name => `      if top(nav).name == "${name}":\n${prose}\n`).join('')}
      button "Add" press=add
${secret ? `      input type="password" autocomplete="new-password" aria-label="Secret"
      for name in ["confidential"] key=name:
        link name href="/"` : ''}
`, cli));
    // Each visit owns a count. Such an app shares its script between documents instead.
    stateful = publishLiteral(dir, 'stateful', `routes nav:
  home "/"
  a "/a"
${Array.from({length: 8}, (_, i) => `  r${i} "/r${i}"`).join('\n')}
component App:
  state draft = ""
  action edit(value: string):
    draft = value
    nav = go(nav, "/r0")
  action follow(url: string):
    nav = go(nav, url)
  view:
    main navigationKey=\`\${top(nav).id}\` navigate=follow:
      input value=draft input=edit aria-label="Draft"
      for visit in stack(nav) key=visit.id:
        Page(name=visit.name)
component Page:
  props:
    name: string
  state count = 0
  action add:
    count = count + 1
  view:
    column:
      h1 \`Page \${name}\`
      button \`Count \${name} \${count}\` press=add
      link \`Home from \${name}\` href="/"
`, cli);
    for (const site of [...sites, stateful]) expect(site.ok, JSON.stringify(site.findings)).toBe(true);
    for (const site of sites) expect(site.regions.single_session).toBe(true);
    expect(stateful.regions.data).toBe(true);
  }, 120000);
  afterAll(() => { if (dir) rmSync(dir, {recursive: true, force: true}); });

  for (const engine of ['chromium', 'firefox', 'webkit']) test(engine, async () => {
    const browser = await suiteBrowser(engine);
    // Every visit in the stack is drawn, and the last one is on top.
    const shown = (page, name) => page.waitForFunction(heading =>
      [...document.querySelectorAll('h1')].at(-1)?.textContent === heading, `Page ${name}`);
    const follow = async (page, link, name) => {
      await page.getByRole('link', {name: link}).focus();
      await page.getByRole('link', {name: link}).press('Enter');
      await shown(page, name);
    };
    const focused = (page, text) => page.waitForFunction(text => document.activeElement.textContent === text, text);
    const reloadAndBack = async page => { await page.reload(); await page.goBack(); };
    const scroll = page => page.getByTestId('box-a').evaluate(node => { node.scrollTop = 333; });
    const placed = page => page.waitForFunction(() => document.querySelector('[data-testid=box-a]')?.scrollTop === 333);
    const visit = (site, run) => inBrowser(browser, site, 'precommit', async ({page, open, errors}) => {
      await open('/a');
      await run(page);
      expect(errors).toEqual([]);
    });
    try {
      for (const site of sites) {
        await visit(site, async page => {
          await scroll(page);
          await follow(page, 'Home from a', 'home');
          await reloadAndBack(page);
          await focused(page, 'Home from a');
          await placed(page);
          // The page leaves again before its router loads. That place is newer than the first.
          await page.reload();
          await scroll(page);
          await follow(page, 'B from a', 'b');
          await reloadAndBack(page);
          await focused(page, 'B from a');
          await placed(page);
          // Now the loaded router leaves, by Forward. The place that the entry of B still holds is older.
          await page.getByRole('link', {name: 'Home from a'}).focus();
          await page.goForward();
          await shown(page, 'b');
          await reloadAndBack(page);
          await focused(page, 'Home from a');
        });
        await visit(site, async page => {
          const key = () => page.getByRole('link', {name: 'Home from a'}).evaluate(node => node.parentElement.dataset.k);
          await page.getByRole('button', {name: 'Add'}).click();
          const first = await key();
          await follow(page, 'Home from a', 'home');
          await follow(page, 'B from home', 'b');
          // Back over Home makes a new visit. The link in it takes the focus.
          await page.evaluate(() => history.go(-2));
          await focused(page, 'Home from a');
          expect(await key()).not.toBe(first);
          // The reload removes a link that needs the state. The heading takes the focus.
          await follow(page, 'Cart', 'home');
          await reloadAndBack(page);
          await focused(page, 'Page a');
        });
        await visit(site, async page => {
          // Two entries end up with a capture of the last A. The first one in the history is older.
          await follow(page, 'B from a', 'b');
          await follow(page, 'A from b', 'a');
          await page.reload();
          await follow(page, 'B from a', 'b');
          await page.evaluate(() => history.go(-2));
          await focused(page, 'A from b');
          await page.evaluate(() => history.go(2));
          await shown(page, 'b');
          await page.goto('about:blank');
          await page.evaluate(() => history.go(-2));
          await shown(page, 'a');
          await follow(page, 'Home from a', 'home');
          await reloadAndBack(page);
          await focused(page, 'Home from a');
        });
      }
      await visit(sites[0], async page => {
        // The entry belongs to another publication, whose captures this one drops.
        await page.evaluate(() => navigation.updateCurrentEntry({state: {scope: 'other', at: 1, left: {}, mine: 1}}));
        await page.reload();
        await page.getByRole('button', {name: 'Add'}).click();
        await page.getByRole('link', {name: 'Cart'}).waitFor();
        const state = await page.evaluate(() => navigation.currentEntry.getState());
        expect(state.scope).not.toBe('other');
        expect([state.mine, state.at, state.left]).toEqual([1, undefined, undefined]);
      });
      // A reload can bring the next publication, whose elements the saved places do not describe.
      // It rewrites its own entry, and the one between still holds the places of A.
      const served = {...sites[0]};
      await visit(served, async page => {
        await scroll(page);
        await follow(page, 'Home from a', 'home');
        await follow(page, 'B from home', 'b');
        served.out = sites[1].out;
        await page.reload();
        await page.evaluate(() => history.go(-2));
        await shown(page, 'a');
        await focused(page, 'Page a');
        expect(await page.getByTestId('box-a').evaluate(node => node.scrollTop)).toBe(0);
      });
      await visit(sites[1], async page => {
        await follow(page, 'confidential', 'home');
        expect(await page.evaluate(() => navigation.currentEntry.getState().left.focus)).toEqual([]);
        expect(await page.evaluate(() => JSON.stringify(navigation.entries().map(entry => entry.getState())))).not.toContain('confidential');
        await page.goBack();
        await focused(page, 'confidential');
      });
      await visit(stateful, async page => {
        await page.getByRole('button', {name: 'Count a 0'}).click();
        await page.getByRole('button', {name: 'Count a 1'}).waitFor();
        await follow(page, 'Home from a', 'home');
        await page.goBack();
        await focused(page, 'Home from a');
        await page.getByRole('button', {name: 'Count a 1'}).waitFor();
        await page.goForward();
        await shown(page, 'home');
        // Back comes before the scripts of the reloaded page, which Firefox's load event awaits.
        const scripts = Promise.withResolvers();
        await page.route('**/regions/*', route => scripts.promise.then(() => route.continue()));
        await page.reload({waitUntil: 'domcontentloaded'});
        await page.goBack({waitUntil: 'commit'});
        scripts.resolve();
        await page.getByRole('button', {name: 'Count a 1'}).waitFor();
        await focused(page, 'Home from a');
        // An edit before the scripts run keeps the focus, and its navigation adds an entry.
        await page.goForward();
        await shown(page, 'home');
        const held = Promise.withResolvers();
        await page.unroute('**/regions/*');
        await page.route('**/regions/*', route => held.promise.then(() => route.continue()));
        await page.reload({waitUntil: 'domcontentloaded'});
        await page.goBack({waitUntil: 'commit'});
        await page.getByRole('textbox', {name: 'Draft'}).fill('x');
        held.resolve();
        await shown(page, 'r0');
        expect(await page.evaluate(() => document.activeElement.getAttribute('aria-label'))).toBe('Draft');
        expect(await page.evaluate(() => navigation.entries().map(entry => new URL(entry.url).pathname))).toEqual(['/a', '/r0']);
      });
    } finally { await browser.close(); }
  }, 60000);
});
