import {afterAll, beforeAll, describe, expect, test} from 'bun:test';
import {mkdtempSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {inBrowser, publishLiteral} from './route-loading/literal-browser.mjs';
import {webPublisher} from './support/browser.mjs';

// `-exact-confirm-leave` (LLP 1212.001, "Departure from an editor") in a browser.
const STACK = `routes nav:
  home "/" Home
  note "/notes/:id: uint" Editor
  about "/about" About

component App:
  state moves = 0
  state near = "Rail about"
  state far = "Rail note"
  action follow(url: string):
    moves = moves + 1
    nav = push(nav, url)
  action jump(url: string):
    nav = go(nav, url)
  view:
    main navigationKey=\`\${top(nav).id}\` navigate=follow:
      text \`\${moves}\` testId="moves"
      column:
        button near press=jump("/about")
      column:
        button far press=jump("/notes/7")
      outlet

component Home:
  view:
    column:
      h1 "Home"
      link "One" href="/notes/1"
      link "To about" href="/about"

component About:
  action back:
    nav = back(nav)
  view:
    column:
      h1 "About"
      link "Two" href="/notes/2"
      button "Return" press=back

component Editor(id: number):
  state draft = ""
  state presses = 0
  state waiting = false
  action leave:
    presses = presses + 1
    nav = back(nav)
  action swap:
    nav = go(nav, "/about")
  action replace:
    nav = open(nav, "/about")
  action restart:
    nav = reset(nav, "/about")
  action wait:
    waiting = true
  task later mount:
    every(200, depart)
  action depart:
    if waiting:
      nav = go(nav, "/about")
  view:
    column -exact-confirm-leave=(draft != ""):
      h1 \`Note \${id}\`
      input bind=draft aria-label="Title"
      text \`\${presses}\` testId="presses"
      button "Leave" press=leave
      button "Swap" press=swap
      button "Replace" press=replace
      button "Restart" press=restart
      button "Wait" press=wait
      link "About" href="/about"
`;

const SPLIT = `routes nav:
  tab list "/" split Sidebar width=240 minWidth=600:
    note "/notes/:id: uint" Editor
  tab other "/other" Other

component App:
  action pick(name: string):
    nav = select(nav, name)
  action follow(url: string):
    nav = open(nav, url)
  view:
    main navigationKey=\`\${top(nav).id}\` navigate=follow width="100%" height="100%" display="flex" flex-direction="column":
      column flex=1 min-height=0 position="relative":
        outlet
      row role="tablist":
        button "Notes" role="tab" aria-controls="panel-list" aria-selected=(nav.tab == "list") press=pick("list")
        button "Other" role="tab" aria-controls="panel-other" aria-selected=(nav.tab == "other") press=pick("other")

component Other:
  view:
    h1 "Elsewhere"

component Sidebar:
  action pick(id: number):
    nav = open(nav, path("note", id))
  view:
    column:
      button "A" press=pick(1)
      button "B" press=pick(2)
      link "C" href="/notes/3"

component Editor(id: number):
  state draft = ""
  view:
    column -exact-confirm-leave=(draft != ""):
      h1 \`Note \${id}\`
      input bind=draft aria-label="Title"
`;

const SHEET = STACK.replace('" Editor', '" modal Editor');
const PLAIN = STACK.replace(' -exact-confirm-leave=(draft != "")', '');

const heading = (page, name) => page.getByRole('heading', {name, exact: true}).waitFor();
const press = (page, name) => page.getByRole('button', {name, exact: true}).click();
const follow = (page, name) => page.getByRole('link', {name, exact: true}).click();
const title = page => page.getByLabel('Title');
const question = page => page.getByRole('alertdialog', {name: 'Discard unsaved changes?'});
const asked = page => question(page).waitFor();
// The words of the question look like those of the page or of the mount.
const looks = async (page, root) => {
  const look = node => { const s = getComputedStyle(node); return [s.fontFamily, s.fontSize, s.colorScheme]; };
  expect(await question(page).evaluate(look)).toEqual(await root.evaluate(look));
};
const answer = async (page, name) => {
  await press(page, name);
  await question(page).waitFor({state: 'detached'});
};
const path = page => page.evaluate(() => location.pathname);
// The entries of the app and the position among them, which a move that was held must not change.
const entries = page => page.evaluate(() =>
  [navigation.entries().filter(e => e.sameDocument).map(e => new URL(e.url).pathname),
    navigation.currentEntry.index - navigation.entries().findIndex(e => e.sameDocument)]);
const travel = (page, by) => page.evaluate(by => { history.go(by); }, by);
const draftIn = async (page, text = 'Draft') => {
  await title(page).fill(text);
  await page.locator('[data-exact-leave]').waitFor({state: 'attached'});
};
const kept = async (page, url, before) => {
  expect(await path(page)).toBe(url);
  expect(await title(page).inputValue()).toBe('Draft');
  expect(await entries(page)).toEqual(before);
};

let dir, sites = {};
beforeAll(() => {
  dir = mkdtempSync(join(tmpdir(), 'exact-confirm-leave-'));
  const cli = webPublisher(process.env.EXACT_WEB_PUBLISHER);
  for (const [name, source] of Object.entries({stack: STACK, split: SPLIT, sheet: SHEET}))
    sites[name] = [false, true].map(dev => publishLiteral(dir, name + (dev ? '-dev' : ''), source, cli, dev));
  sites.plain = [publishLiteral(dir, 'plain', PLAIN, cli)];
  for (const history of ['memory', 'document', 'hash']) {
    const out = sites[history] = join(dir, 'stack', history);
    const embed = Bun.spawnSync([cli, '--static-web', 'build', join(dir, 'stack'), '--out', out, '--embed', '--history', history]);
    expect(embed.exitCode, embed.stdout.toString()).toBe(0);
  }
}, 300000);
afterAll(() => { if (dir) rmSync(dir, {recursive: true, force: true}); });

// Home, About, then a note with a draft: two entries behind it.
const editor = async ({page, open}) => {
  await open('/');
  await follow(page, 'To about');
  await heading(page, 'About');
  await follow(page, 'Two');
  await heading(page, 'Note 2');
  await draftIn(page);
  return entries(page);
};

for (const engine of ['chromium', 'firefox', 'webkit']) describe(engine, () => {
  let browser;
  beforeAll(async () => { browser = await suiteBrowser(engine); });
  afterAll(() => browser?.close());

  const check = (name, app, run, options) => test(name, async () => {
    for (const site of sites[app]) await inBrowser(browser, site, 'precommit', async given => {
      given.page.setDefaultTimeout(10000);
      await run(given);
      expect(given.errors).toEqual([]);
    }, options);
  }, 60000);

  for (const [name, button] of [['back', 'Leave'], ['go', 'Swap'], ['open', 'Replace']]) check(`${name} asks when it removes the page`, 'stack', async given => {
    const {page} = given, before = await editor(given);
    await press(page, button);
    await asked(page);
    await looks(page, page.locator('body'));
    await kept(page, '/notes/2', before);
    await answer(page, 'Keep Editing');
    await kept(page, '/notes/2', before);
    // The other writes of the action were undone with its move.
    expect(await page.getByTestId('presses').textContent()).toBe('0');
    await press(page, button);
    await asked(page);
    await page.keyboard.press('Escape');
    await question(page).waitFor({state: 'detached'});
    await kept(page, '/notes/2', before);
    await press(page, button);
    await asked(page);
    await answer(page, 'Discard');
    await heading(page, 'About');
    expect(await path(page)).toBe('/about');
    expect(await page.getByTestId('moves').textContent()).toBe('2');
  });

  check('a button that shares its code with its neighbour asks', 'stack', async given => {
    for (const {out, routes: [{document}]} of sites.stack)
      expect(await Bun.file(join(out, document)).text()).toContain('shapeSites');
    const {page} = given, before = await editor(given);
    await press(page, 'Rail about');
    await asked(page);
    await kept(page, '/notes/2', before);
    await answer(page, 'Discard');
    await heading(page, 'About');
  });

  check('an empty draft leaves without a question', 'stack', async given => {
    const {page} = given;
    await editor(given);
    await title(page).fill('');
    await page.locator('[data-exact-leave]').waitFor({state: 'detached'});
    await press(page, 'Leave');
    await heading(page, 'About');
    expect(await question(page).count()).toBe(0);
  });

  check('a reset and a timer move without a question', 'stack', async given => {
    const {page} = given;
    for (const button of ['Restart', 'Wait']) {
      await editor(given);
      await press(page, button);
      await heading(page, 'About');
      expect(await question(page).count()).toBe(0);
    }
  });

  for (const by of [-1, -2]) check(`the browser's own move by ${by} asks`, 'stack', async given => {
    const {page} = given, before = await editor(given);
    await travel(page, by);
    await asked(page);
    await kept(page, '/notes/2', before);
    await answer(page, 'Keep Editing');
    await kept(page, '/notes/2', before);
    await travel(page, by);
    await asked(page);
    await answer(page, 'Discard');
    await heading(page, by === -1 ? 'About' : 'Home');
    expect(await entries(page)).toEqual([before[0], before[1] + by]);
    // The entry ahead is still there, and opens a new visit.
    await travel(page, -by);
    await heading(page, 'Note 2');
    expect(await title(page).inputValue()).toBe('');
    expect(await entries(page)).toEqual(before);
  });

  check('a second Back does not leave under the question', 'stack', async given => {
    const {page} = given, before = await editor(given);
    await page.evaluate(() => { history.back(); history.back(); });
    await asked(page);
    await kept(page, '/notes/2', before);
    await travel(page, -1);
    await page.waitForFunction(() => location.pathname === '/notes/2' && document.querySelector('dialog[open]'));
    await kept(page, '/notes/2', before);
    expect(await question(page).count()).toBe(1);
    await answer(page, 'Discard');
    await page.waitForFunction(() => location.pathname !== '/notes/2');
  });

  check('Forward asks when it replaces the page beside the list', 'split', async given => {
    const {page} = given;
    await page.setViewportSize({width: 900, height: 600});
    await given.open('/notes/1');
    await press(page, 'B');
    await heading(page, 'Note 2');
    await travel(page, -1);
    await heading(page, 'Note 1');
    await draftIn(page);
    const before = await entries(page);
    expect(before).toEqual([['/notes/1', '/notes/2'], 0]);
    for (const choice of ['Keep Editing', 'Discard']) {
      await travel(page, 1);
      await asked(page);
      await kept(page, '/notes/1', before);
      await answer(page, choice);
    }
    await heading(page, 'Note 2');
    expect(await entries(page)).toEqual([before[0], 1]);
  });

  check('a page on top keeps the draft, and Forward opens it again', 'stack', async given => {
    const {page} = given;
    await given.open('/');
    await follow(page, 'One');
    await heading(page, 'Note 1');
    await follow(page, 'About');
    await heading(page, 'About');
    await travel(page, -1);
    await heading(page, 'Note 1');
    await draftIn(page);
    const before = await entries(page);
    expect(before[0]).toEqual(['/', '/notes/1', '/about']);
    await travel(page, 1);
    await heading(page, 'About');
    await travel(page, -1);
    await heading(page, 'Note 1');
    await kept(page, '/notes/1', before);
  });

  check('a draft discarded under another page stays gone after a reload', 'stack', async given => {
    const {page} = given;
    await given.open('/');
    await follow(page, 'One');
    await heading(page, 'Note 1');
    await draftIn(page);
    await follow(page, 'About');
    await heading(page, 'About');
    await travel(page, -2);
    await asked(page);
    await answer(page, 'Discard');
    await heading(page, 'Home');
    await page.reload();
    await travel(page, 1);
    await heading(page, 'Note 1');
    expect(await title(page).inputValue()).toBe('');
    // The new draft of the same entry is kept.
    await draftIn(page);
    page.once('dialog', dialog => dialog.accept());
    await page.reload();
    await heading(page, 'Note 1');
    expect(await title(page).inputValue()).toBe('Draft');
  });

  check('Back asks each time without the Navigation API', 'stack', async given => {
    const {page} = given;
    await given.open('/about');
    // A link loads a document in such a browser. This press does not.
    await press(page, 'Rail note');
    for (let i = 0; i < 2; i++) {
      await heading(page, 'Note 7');
      expect(await title(page).inputValue()).toBe('');
      await draftIn(page);
      for (const choice of ['Keep Editing', 'Discard']) {
        await travel(page, -1);
        await asked(page);
        expect(await path(page)).toBe('/notes/7');
        expect(await title(page).inputValue()).toBe('Draft');
        await answer(page, choice);
      }
      await heading(page, 'About');
      await page.waitForFunction(() => location.pathname === '/about');
      await travel(page, 1);
    }
  }, {init: () => Object.defineProperty(self, 'navigation', {value: undefined})});

  check('the browser asks before a document with a draft unloads', 'stack', async given => {
    const {page} = given;
    const unloads = () => page.evaluate(() =>
      !dispatchEvent(new Event('beforeunload', {cancelable: true})));
    await given.open('/notes/1');
    expect(await unloads()).toBe(false);
    await draftIn(page);
    expect(await unloads()).toBe(true);
    await title(page).fill('');
    await page.locator('[data-exact-leave]').waitFor({state: 'detached'});
    expect(await unloads()).toBe(false);
    await title(page).pressSequentially('Draft');
    const dialogs = [];
    page.once('dialog', async dialog => {
      dialogs.push(dialog.type());
      await dialog.accept();
    });
    await page.reload();
    expect(dialogs).toEqual(['beforeunload']);
    await heading(page, 'Note 1');
    expect(await question(page).count()).toBe(0);
  });

  check('Escape closes the question before the sheet under it', 'sheet', async given => {
    const {page} = given;
    await given.open('/');
    await follow(page, 'One');
    await draftIn(page);
    const before = await entries(page);
    for (let i = 0; i < 2; i++) {
      await page.keyboard.press('Escape');
      await asked(page);
      await page.keyboard.press('Escape');
      await question(page).waitFor({state: 'detached'});
      await kept(page, '/notes/1', before);
    }
    await page.keyboard.press('Escape');
    await asked(page);
    await answer(page, 'Discard');
    await page.getByRole('dialog').waitFor({state: 'detached'});
    expect(await path(page)).toBe('/');
  });

  check('only replacing the page beside the list asks', 'split', async given => {
    const {page} = given;
    await page.setViewportSize({width: 900, height: 600});
    await given.open('/notes/1');
    await draftIn(page);
    await press(page, 'A');
    expect(await question(page).count()).toBe(0);
    await page.getByRole('tab', {name: 'Other'}).click();
    await heading(page, 'Elsewhere');
    expect(await question(page).count()).toBe(0);
    await page.getByRole('tab', {name: 'Notes'}).click();
    await heading(page, 'Note 1');
    expect(await title(page).inputValue()).toBe('Draft');
    await press(page, 'B');
    await asked(page);
    expect(await path(page)).toBe('/notes/1');
    await answer(page, 'Keep Editing');
    expect(await title(page).inputValue()).toBe('Draft');
    const before = await entries(page);
    await follow(page, 'C');
    await asked(page);
    await kept(page, '/notes/1', before);
    await answer(page, 'Discard');
    await heading(page, 'Note 3');
    expect(await path(page)).toBe('/notes/3');
    expect(await title(page).inputValue()).toBe('');
  });
});

test('an embedded app asks, and takes its question with it', async () => {
  const browser = await suiteBrowser('chromium');
  try {
    for (const history of ['memory', 'document', 'hash']) {
      const server = Bun.serve({hostname: '127.0.0.1', port: 0, async fetch(request) {
        const {pathname} = new URL(request.url), file = Bun.file(join(sites[history], pathname));
        return pathname === '/' ? new Response('<main></main>', {headers: {'content-type': 'text/html'}})
          : await file.exists() ? new Response(file) : new Response(null, {status: 404});
      }});
      try {
        const page = await browser.newPage();
        page.setDefaultTimeout(10000);
        for (const shadow of [false, true]) {
          await page.goto(server.url.href);
          await page.evaluate(async shadow => {
            self.app = (await import('/index.js')).mount(document.querySelector('main'), {shadow});
          }, shadow);
          await follow(page, 'One');
          await draftIn(page);
          await page.evaluate(() => app.navigate('/'));
          await asked(page);
          // The style of an alert applies outside the element that the app draws in.
          expect(await question(page).evaluate(node => getComputedStyle(node).width)).toBe('320px');
          await looks(page, page.locator('[data-exact-app]').first());
          expect(await page.evaluate(() => app.url)).toBe('/notes/1');
          // Clearing the draft and discarding it each take the `beforeunload` listener off.
          const unloads = () => page.evaluate(() =>
            !dispatchEvent(new Event('beforeunload', {cancelable: true})));
          await answer(page, 'Keep Editing');
          expect(await unloads()).toBe(true);
          await title(page).fill('');
          await page.locator('[data-exact-leave]').waitFor({state: 'detached'});
          expect(await unloads()).toBe(false);
          await draftIn(page);
          await page.evaluate(() => app.navigate('/'));
          await asked(page);
          await answer(page, 'Discard');
          await heading(page, 'Home');
          expect(await unloads()).toBe(false);
          await follow(page, 'One');
          await draftIn(page);
          await page.evaluate(() => app.navigate('/'));
          await asked(page);
          await page.evaluate(() => app.destroy());
          await question(page).waitFor({state: 'detached'});
          expect(await unloads()).toBe(false);
        }
        await page.close();
      } finally {
        server.stop(true);
      }
    }
  } finally {
    await browser.close();
  }
}, 60000);

describe('the back-forward cache', () => {
  let browser;
  beforeAll(async () => {
    browser = await suiteBrowser('chromium', {needs: ['bfcache'], ignoreDefaultArgs: ['--disable-back-forward-cache']});
  });
  afterAll(() => browser?.close());

  test('a page restored from it still asks', async () => {
    for (const site of sites.stack) await inBrowser(browser, site, 'precommit', async ({page, open, errors}) => {
      page.setDefaultTimeout(10000);
      await open('/');
      await follow(page, 'One');
      await heading(page, 'Note 1');
      await draftIn(page);
      await page.evaluate(() => {
        self.sameDocument = true;
        addEventListener('pageshow', event => { self.restored = event.persisted; });
      });
      page.once('dialog', dialog => dialog.accept());
      await page.goto('about:blank');
      // A page from the cache has no `load` event.
      await page.goBack({waitUntil: 'commit'});
      await page.waitForFunction(() => self.restored !== undefined);
      expect(await page.evaluate(() => [self.sameDocument, self.restored])).toEqual([true, true]);
      await travel(page, -1);
      await asked(page);
      expect(await path(page)).toBe('/notes/1');
      await answer(page, 'Discard');
      await heading(page, 'Home');
      expect(errors).toEqual([]);
    });
  }, 60000);
});

test('an app without the attribute publishes nothing for it', async () => {
  const {out, routes} = sites.plain[0];
  for (const {document} of routes) {
    const html = await Bun.file(join(out, document)).text();
    expect(html).not.toMatch(/leaveCheck|Keep Editing|exact-leav|beforeunload/);
  }
});
