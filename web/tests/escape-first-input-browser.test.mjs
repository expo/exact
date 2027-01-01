// Escape on a modal page that still waits for its script, for its session or for the page below.
import {afterAll, beforeAll, expect, setDefaultTimeout, test} from 'bun:test';
import {mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webPublisher} from './support/browser.mjs';

setDefaultTimeout(30_000);

const times = (count, line) => Array.from({length: count}, (_, i) => line(i)).join('');
const counters = count => times(count, i => `  state v${i} = 0
  action a${i}:
    v${i} = v${i} + ${i + 1}
`);
const buttons = (count, indent) =>
  times(count, i => `${indent}button \`Count ${i} is \${v${i}}\` press=a${i}\n`);

// Enough buttons that the page waits for the first input before it starts its script.
const sleeping = ({back = '', presentation = ' navigationPresentation="modal"', pages = 0, count = 70} = {}) => `routes nav:
  home "/" render=build:
    note "/note" render=build
${times(pages, i => `    page${i} "/page${i}" render=build\n`)}component App:
  state asked = 0
${counters(count)}  action open:
    nav = push(nav, "/note")
  action ask:
    asked = asked + 1
  view:
    main navigationKey=\`\${top(nav).id}\`${back}:
      if top(nav).name == "home":
        button "Open" press=open testId="home"
      else:
        column navigationKey=\`\${top(nav).id}\`${presentation}:
          button "Cancel" id="shut" press=ask
          text asked testId="asked"
${buttons(count, '          ')}`;

// A direct visit to /note runs a small script of its own and loads the routes with the first link.
const regions = `routes nav:
  home "/" render=build:
    note "/note" render=request
    last "/last" render=request
component App:
  state asked = 0
  action follow(url: string):
    nav = go(nav, url)
  action ask:
    asked = asked + 1
  view:
    main navigationKey=\`\${top(nav).id}\` navigate=follow:
      if top(nav).name == "home":
        link "Open" href="/note" testId="home"
      else:
        column navigationKey=\`\${top(nav).id}\` navigationPresentation=(asked >= 0 ? "modal" : ""):
          button "Ask" press=ask testId="ask"
          link "Next" href="/last" testId="next"
          text top(nav).name testId="page"
          text asked testId="asked"
`;

// Each page has a file of its own. With many buttons, the script of /note is a file too.
const split = (count, back = '') => `routes nav:
  home "/" render=build:
    note "/note" render=build
  last "/last" render=build
  notfound render=build
component App:
  state asked = 0
${counters(count)}  action follow(url: string):
    nav = go(nav, url)
  action ask:
    asked = asked + 1
  view:
    column navigationKey=\`\${top(nav).id}\` navigate=follow${back}:
      if top(nav).name == "home":
        column:
          link "Open" href="/note" testId="home"
${times(30, i => `          text "Paragraph ${i} of the first page, long enough that the app loads its pages apart"\n`)}
      if top(nav).name == "note":
        column navigationKey=\`\${top(nav).id}\` navigationPresentation="modal":
          column:
            button "Cancel" id="shut" press=ask
            link "Next" href="/last" testId="next"
            text asked testId="asked"
${buttons(count, '            ')}
      if top(nav).name == "last":
        column:
          text "Last" testId="last"
${times(30, i => `          text "Paragraph ${i} of the last page, long enough that the app loads its pages apart"\n`)}
      if top(nav).name == "notfound":
        text "404"
`;

const shut = ' navigationBack="shut"';
const apps = {
  asleep: sleeping(),
  'asleep-named': sleeping({back: shut}),
  'asleep-plain': sleeping({presentation: ''}),
  'asleep-shared': sleeping({back: shut, pages: 5, count: 200}),
  regions,
  split: split(3),
  'split-asleep': split(90),
  'split-asleep-named': split(90, shut),
};
const asleep = /function _boot|mp,api/;

let dir;
const browsers = {};
const html = name => readFileSync(join(dir, name, 'site/note/index.html'), 'utf8');
beforeAll(async () => {
  dir = mkdtempSync(join(tmpdir(), 'exact-escape-first-'));
  for (const [name, source] of Object.entries(apps)) {
    const at = join(dir, name), id = 'com.example.escape';
    mkdirSync(at);
    writeFileSync(join(at, 'app.contract'), source);
    writeFileSync(join(at, 'app.json'), JSON.stringify({name, id, app: {id, name}}));
    const build = Bun.spawnSync([webPublisher(process.env.EXACT_BIN), '--static-web', 'build', at, '--out', join(at, 'site')]);
    if (build.exitCode !== 0) throw new Error(build.stdout.toString() + build.stderr.toString());
  }
  for (const engine of ['chromium', 'firefox', 'webkit']) browsers[engine] = await suiteBrowser(engine);
}, 120_000);
afterAll(async () => {
  for (const browser of Object.values(browsers)) await browser.close();
  if (dir) rmSync(dir, {recursive: true, force: true});
});

/** Opens /note. While `held`, a request for a script waits; `failed` refuses it. */
async function open(engine, name, {held = false} = {}) {
  const site = join(dir, name, 'site'), page = await browsers[engine].newPage();
  page.setDefaultTimeout(5000);
  const waiting = [], scripts = {failed: false, asked: 0};
  await page.route('https://app.test/**', async route => {
    const file = new URL(route.request().url()).pathname, script = file.startsWith('/regions/');
    if (script) scripts.asked++;
    if (script && held) await new Promise(go => waiting.push(go));
    if (script && scripts.failed) return route.abort();
    return route.fulfill({path: join(site, /\.\w+$/.test(file) ? file : join(file, 'index.html'))});
  });
  await page.goto('https://app.test/note', {waitUntil: held ? 'commit' : 'load'});
  const node = id => page.locator(`[data-testid=${id}]`);
  await node('asked').waitFor();
  await page.evaluate(() => { window.opened = true; });
  return {
    page,
    node,
    scripts,
    hold: () => { held = true; },
    release: () => { held = false; waiting.splice(0).forEach(go => go()); },
    escape: () => page.keyboard.press('Escape'),
    /** The page below shows in the same document, at its own address. */
    async home() {
      await node('home').waitFor();
      expect(await page.evaluate(() => [location.pathname, window.opened])).toEqual(['/', true]);
    },
  };
}

test('only a page that shows a modal wakes for Escape', () => {
  for (const name of ['asleep', 'asleep-named', 'split-asleep', 'split-asleep-named']) {
    expect(html(name)).toMatch(asleep);
    expect(html(name)).toMatch(/Escape\$|hold\(e,2,r\)/);
  }
  expect(html('asleep-shared')).toContain('q.push([2,r,e])');
  expect(html('asleep-plain')).toMatch(asleep);
  expect(html('asleep-plain')).not.toMatch(/Escape\$|hold\(e,2,r\)/);
});

for (const engine of ['chromium', 'firefox', 'webkit']) {
  for (const name of ['asleep', 'split', 'split-asleep', 'regions']) {
    test.concurrent(`${engine}: the first Escape goes back, ${name}`, async () => {
      const at = await open(engine, name);
      await at.escape();
      await at.home();
      await at.page.close();
    });
  }

  for (const name of ['asleep-named', 'split-asleep-named']) {
    test.concurrent(`${engine}: the first Escape presses the control, ${name}`, async () => {
      const at = await open(engine, name);
      await at.escape();
      await at.page.waitForFunction(() => document.querySelector('[data-testid=asked]').textContent === '1');
      expect(new URL(at.page.url()).pathname).toBe('/note');
      await at.page.close();
    });
  }

  test.concurrent(`${engine}: an Escape before the shared script arrives presses the control`, async () => {
    const at = await open(engine, 'asleep-shared', {held: true});
    await at.escape();
    at.release();
    await at.page.waitForFunction(() => document.querySelector('[data-testid=asked]').textContent === '1');
    await at.page.close();
  });

  test.concurrent(`${engine}: a region keeps an Escape until its routes load`, async () => {
    const at = await open(engine, 'regions', {held: true});
    await at.page.waitForLoadState('domcontentloaded');
    await at.node('ask').click();
    // A second Escape for the same page does not go back twice.
    await at.escape();
    await at.escape();
    expect(await at.node('asked').textContent()).toBe('1');
    at.release();
    await at.home();
    await at.page.close();
  });

  test.concurrent(`${engine}: an Escape whose files fail leaves the page, and the next one goes back`, async () => {
    const at = await open(engine, 'regions');
    await at.node('ask').click();
    at.scripts.failed = true;
    const failed = at.page.waitForEvent('requestfailed');
    await at.escape();
    await failed;
    await at.page.waitForFunction(() => !navigation.transition);
    expect(await at.node('asked').textContent()).toBe('1');
    at.scripts.failed = false;
    // The failed load can still be settling, so press until the page below shows.
    for (let i = 0; i < 20 && !await at.node('home').isVisible(); i++) {
      await at.escape();
      await at.node('home').waitFor({timeout: 250}).catch(() => {});
    }
    await at.home();
    await at.page.close();
  });

  for (const name of ['regions', 'split', 'split-asleep']) {
    test.concurrent(`${engine}: Escape after Back opens the page below, ${name}`, async () => {
      const at = await open(engine, name);
      await at.node('next').click();
      await at.page.waitForFunction(() => navigation.currentEntry.getState()?.router?.stack.at(-1)[1] === 'last');
      await at.page.goBack();
      await at.page.waitForFunction(() => navigation.currentEntry.getState()?.router?.stack.at(-1)[1] === 'note');
      await at.node('asked').waitFor();
      await at.escape();
      await at.home();
      await at.page.close();
    });

    test.concurrent(`${engine}: a link goes before an Escape that still loads, ${name}`, async () => {
      const at = await open(engine, name);
      at.hold();
      const asked = at.scripts.asked;
      await at.escape();
      for (let i = 0; i < 100 && at.scripts.asked === asked; i++) await Bun.sleep(50);
      await at.node('next').click({noWaitAfter: true});
      at.release();
      await at.page.waitForURL('https://app.test/last');
      await at.page.waitForFunction(() => document.querySelector('[data-testid=last],[data-testid=page]')?.textContent.toLowerCase() === 'last');
      await at.page.close();
    });
  }
}
