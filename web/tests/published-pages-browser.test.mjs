import {afterAll, beforeAll, expect, test} from 'bun:test';
import {copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {importMap, policyOf} from './route-loading/publication-host.mjs';
import {webPublisher} from './support/browser.mjs';

const root = resolve(import.meta.dir, '../..');
let browser, dir;

beforeAll(async () => {
  dir = mkdtempSync(join(tmpdir(), 'exact-published-pages-'));
  browser = await suiteBrowser();
});
afterAll(async () => {
  await browser?.close();
  if (dir) rmSync(dir, {recursive: true, force: true});
});

function publish(name, source, dev, flags = []) {
  const app = join(dir, name), out = join(app, dev ? 'development' : 'release');
  mkdirSync(app, {recursive: true});
  copyFileSync(join(root, 'apps/hello/app.json'), join(app, 'app.json'));
  writeFileSync(join(app, 'app.contract'), source);
  const build = Bun.spawnSync([webPublisher(process.env.EXACT_WEB_PUBLISHER), '--static-web', 'build', app,
    '--out', out, '--json', ...(dev ? ['--dev'] : []), ...flags], {cwd: root});
  expect(build.exitCode, build.stdout.toString() + build.stderr.toString()).toBe(0);
  return {site: out, regions: JSON.parse(build.stdout.toString()).result.regions};
}

// A null path lets the check mount the published HTML itself.
function published(title, name, source, path, check, {flags, shell} = {}) {
  test(title, async () => {
    for (const dev of [false, true]) {
      const {site} = publish(name, source, dev, flags);
      const server = path && Bun.serve({hostname: '127.0.0.1', port: 0, async fetch(request) {
        const {pathname} = new URL(request.url);
        const document = shell && pathname === path ? shell : join(pathname, 'index.html');
        const file = Bun.file(join(site, /\.\w+$/.test(pathname) ? pathname : document));
        return await file.exists() ? new Response(file) : new Response(null, {status: 404});
      }});
      const context = await browser.newContext(), page = await context.newPage(), errors = [];
      page.setDefaultTimeout(5000);
      page.on('pageerror', error => errors.push(error.message));
      try {
        if (path) await page.goto(new URL(path, server.url).href);
        await check(page, dev ? 'development' : 'release',
          path ? undefined : await Bun.file(join(site, 'index.html')).text());
        expect(errors).toEqual([]);
      } finally {
        await context.close();
        server?.stop(true);
      }
    }
  }, 120000);
}

const text = (page, id) => page.getByTestId(id).textContent();
const press = (page, name) => page.getByRole('button', {name, exact: true}).click();
const heading = (page, name) => page.getByRole('heading', {name, exact: true}).waitFor();
const rows = page => page.getByTestId('row').allTextContents();

// A release gives a route its own file only when that saves enough.
const prose = Array.from({length: 45}, (_, i) =>
  `        text "Paragraph ${i}, long enough for a route to get a file of its own."`).join('\n');
const sections = (shared, second) => `
component App:
  state count = 0
  action next:
    count = count + 1
  action follow(url: string):
    nav = go(nav, url)
  view:
    column navigationKey=\`\${top(nav).id}\` navigate=follow:
${shared}
      if top(nav).name == "home":
        h1 "Home"
        link "Second" href="/second"
        button "Next" press=next
        text \`\${count}\` testId="count"
${prose}
      if top(nav).name == "second":
        h1 "Second"
        link "Home" href="/"
        button "Next" press=next
${second}
${prose}
`;
const requested = `routes nav:
  home "/"
  second "/second" render=request
  notfound render=build
`;
const depth = '      text `Depth ${depth(nav)}`';
const repeated = `        for i in range(3) key=i:
          text \`\${count}\` testId="row"`;

const boxed = `        column:\n${repeated.replaceAll(/^/gm, '  ')}`;
const tabbed = routes => routes.replace('home', 'tab home').replace('second', 'tab second');
const doubled = source => source.replace('  action next', '  derive double = count * 2\n  action next');
const mark = `component Mark(words: string):
  view:
    text words testId="row"
`;
for (const [what, name, source, before, after] of [
  ['a loop', 'request-loop', requested + sections(depth, boxed), ['0', '0', '0'], ['1', '1', '1']],
  ['tabs', 'request-tabs', doubled(tabbed(requested) + sections(depth, '        text `${double}` testId="row"')),
    ['0'], ['2']],
  ['a component', 'request-component', requested + sections(depth,
    '        Mark(words="still")\n        Mark(words=`${count}`)') + mark, ['still', '0'], ['still', '1']],
]) published(`a link shows its page on a site with a request-rendered route, a depth and ${what}`,
  name, source, '/',
  async page => {
    await page.getByRole('link', {name: 'Second'}).click();
    await heading(page, 'Second');
    expect(await rows(page)).toEqual(before);
    await page.getByRole('button', {name: 'Next'}).click();
    expect(await rows(page)).toEqual(after);
    await page.getByRole('link', {name: 'Home'}).click();
    await heading(page, 'Home');
    expect(new URL(page.url()).pathname).toBe('/');
  });

published('typed text stays in its component when the one before it goes',
  'typed-components', tabbed(requested).replace(' render=request', '') + sections('', `${boxed}
        if count == 0:
          Entry()
        Entry()`) + `component Entry():
  view:
    column:
      input aria-label="Entry"
`, '/second',
  async page => {
    const fields = page.getByRole('textbox');
    await fields.nth(0).fill('first');
    await fields.nth(1).fill('second');
    await page.getByRole('button', {name: 'Next'}).click();
    expect(await rows(page)).toEqual(['1', '1', '1']);
    expect(await fields.evaluateAll(nodes => nodes.map(node => node.value))).toEqual(['second']);
  });

// The compiler inlines a component with one use.
const still = `component Still():
  view:
    text "beside" testId="row"
`;
published('a loop over fixed values keeps the components beside its text',
  'tab-loop', tabbed(requested).replace(' render=request', '') + sections(`      column:
        for i in range(3) key=i:
          text \`\${count}\` testId="row"
          Still()
          Still()`, '') + still, '/',
  async page => {
    await page.getByRole('button', {name: 'Next'}).click();
    await page.getByTestId('count').filter({hasText: '1'}).waitFor();
    expect(await rows(page)).toEqual(Array(3).fill(['1', 'beside', 'beside']).flat());
  });

published('loops on a site with tabs keep one selected row and the components after them',
  'tab-selection', tabbed(requested).replace(' render=request', '') + sections(`      column:
        for i in range(size) key=i:
          text (count == i ? "Selected" : "Other") testId="choice"
      column:
        for i in range(size) key=i:
          text (count == i ? "Selected" : "Other")
        Still()
        Still()`, '').replace('  action next', '  state size = 5\n  action next') + still, '/',
  async page => {
    const selected = async () => (await page.getByTestId('choice').allTextContents())
      .flatMap((text, i) => text === 'Selected' ? [i] : []);
    expect(await rows(page)).toEqual(['beside', 'beside']);
    for (const [i, name] of ['Second', 'Home', null].entries()) {
      await page.getByRole('button', {name: 'Next'}).click();
      expect(await selected()).toEqual([i + 1]);
      if (!name) break;
      await page.getByRole('link', {name}).click();
      await heading(page, name);
    }
  });

published('a press stays on the page that a link from a request-rendered route opened',
  'request-return', requested + sections('', repeated), '/second',
  async page => {
    await page.getByRole('link', {name: 'Home'}).click();
    await heading(page, 'Home');
    const entries = await page.evaluate(() => history.length);
    await page.getByRole('button', {name: 'Next'}).click();
    await page.waitForFunction(() => document.querySelector('[data-testid=count]')?.textContent === '1');
    expect(new URL(page.url()).pathname).toBe('/');
    expect(await page.evaluate(() => history.length)).toBe(entries);
  });

published('scroll document lets the window scroll the page under its header',
  'page-scroll', `routes nav:
  home "/" render=build
  detail "/detail" render=build
  box "/box" render=build
  notfound render=build

component App:
  state place = 300
  action follow(url: string):
    nav = go(nav, url)
  action further:
    place = 700
  action nudge:
    scrollBy("home", 0, 50)
  view:
    view height="100%" navigationKey=\`\${top(nav).id}\` navigate=follow:
      for e in stack(nav) key=e.id:
        if e.name == "home":
          column navigationKey=\`\${e.id}\` position="absolute" inset=0:
            header appearance="none" height=60 testId="bar":
              link "Detail" href="/detail"
              link "Box" href="/box"
            scroll document id="home" flex=1 min-height=0:
              button "Nudge" press=nudge
              for i in range(100) key=i:
                text \`Home \${i}\` height=20
        if e.name == "detail":
          column navigationKey=\`\${e.id}\` position="absolute" inset=0:
            scroll document scrollTop=place flex=1 min-height=0 testId="detail":
              button "Further" press=further
              for i in range(100) key=i:
                text \`Detail \${i}\` height=20
        if e.name == "box":
          column navigationKey=\`\${e.id}\` position="absolute" inset=0:
            scroll flex=1 min-height=0 testId="box":
              for i in range(100) key=i:
                text \`Box \${i}\` height=20
`, '/',
  async page => {
    const at = y => page.waitForFunction(y => Math.abs(scrollY - y) < 1, y);
    const bar = () => page.getByTestId('bar').evaluate(node => node.getBoundingClientRect().top);
    const open = name => page.getByRole('link', {name}).click();
    // The key scrolls in steps, which would go on after the next move.
    const still = page.evaluate(() =>
      new Promise(done => addEventListener('scrollend', () => done(scrollY), {once: true})));
    await page.keyboard.press('PageDown');
    expect(await still).toBeGreaterThan(300);
    expect(await bar()).toBe(0);
    await page.getByRole('button', {name: 'Nudge'}).evaluate(node => node.scrollIntoView());
    await at(0);
    await page.getByRole('button', {name: 'Nudge'}).click();
    await at(50);
    await page.evaluate(() => scrollTo(0, 500));
    await page.getByRole('link', {name: 'Box'}).evaluate(node => node.focus());
    await page.evaluate(() => new Promise(requestAnimationFrame));
    expect(await page.evaluate(() => scrollY)).toBe(500);
    await open('Detail');
    await at(300);
    // The page behind takes no space in the document.
    expect(await page.getByTestId('detail').evaluate(node => node.getBoundingClientRect().top)).toBe(-300);
    // The session places a new visit in the next frame.
    await page.evaluate(() => new Promise(requestAnimationFrame));
    await page.getByRole('button', {name: 'Further'}).evaluate(node => node.click());
    await at(700);
    await page.evaluate(() => scrollTo(0, 900));
    await page.goBack();
    await at(500);
    await page.goForward();
    await at(900);
    await page.goBack();
    await open('Box');
    await at(0);
    expect(await page.evaluate(() => document.documentElement.scrollHeight - innerHeight)).toBe(0);
    expect(await page.getByTestId('box').evaluate(node => node.scrollHeight > node.clientHeight)).toBe(true);
  });

// The lines are written out, since a page with enough of them starts another way in release.
const lines = pad => Array.from({length: 60}, (_, i) => `${pad}text "Line ${i}" height=20`).join('\n');
published('scroll document opens at its offset and measures a header that comes later',
  'page-offset', `component App:
  state shown = false
  action show:
    shown = true
  view:
    column height="100%":
      if shown:
        header appearance="none" height=60 testId="bar":
          text "Bar"
      scroll document scrollTop=300 flex=1 min-height=0 position="relative" z-index=2 background-color="#ffffff":
        if !shown:
          row height=60:
            text "Bar"
        button "Show" press=show
        column role="tabpanel" height=1200 overflow="hidden" testId="details":
          text "Details"
${lines('        ')}
`, '/',
  async page => {
    await page.waitForFunction(() => scrollY === 300);
    expect(await page.getByTestId('details').evaluate(node => node.offsetHeight)).toBe(1200);
    // The page keeps its height when the bar moves out of the scroller.
    await page.getByRole('button', {name: 'Show'}).evaluate(node => node.click());
    await page.waitForFunction(() =>
      getComputedStyle(document.documentElement).scrollPaddingTop === '60px');
    expect(await page.getByTestId('bar').evaluate(node =>
      node.contains(document.elementFromPoint(9, 9)))).toBe(true);
  });

published('scroll document measures its header when it replaces a box of its own size',
  'page-switch', `component App:
  state shown = false
  action show:
    shown = true
  view:
    column:
      header appearance="none" height=60:
        button "Show" press=show
      if shown:
        scroll document height=400:
          column height=2000:
            text "Page"
      else:
        column height=2000:
          text "Box"
`, '/',
  async page => {
    await page.getByRole('button', {name: 'Show'}).click();
    await page.waitForFunction(() =>
      getComputedStyle(document.documentElement).scrollPaddingTop === '60px');
  });

published('scroll document in a hidden tab leaves the shown page alone',
  'page-tabs', `component App:
  state tab = "one"
  state place = 0
  action other:
    tab = tab == "one" ? "two" : "one"
  action move:
    place = place + 200
  action nudge:
    scrollBy("one", 0, 50)
  view:
    column height="100%":
      for name in ["one", "two"] key=name:
        column role="tabpanel" flex=1 min-height=0 display=(tab == name ? "flex" : "none"):
          header appearance="none" height=(name == "one" ? 40 : 80):
            button "Other" press=other
            button "Nudge" press=nudge
          scroll document id=name flex=1 min-height=0 scrollTop=(name == "one" ? place : 0):
            button "Move" press=move
            for i in range(100) key=i:
              text \`Line \${i}\` height=20
`, '/',
  async page => {
    const press = name => page.getByRole('button', {name}).evaluate(node => node.click());
    const bar = height => page.waitForFunction(height =>
      getComputedStyle(document.documentElement).scrollPaddingTop === height, height);
    await bar('40px');
    await press('Move');
    await page.waitForFunction(() => scrollY === 200);
    await press('Other');
    await bar('80px');
    await page.evaluate(() => scrollTo(0, 500));
    await press('Move');
    await press('Nudge');
    await page.evaluate(() => new Promise(requestAnimationFrame));
    expect(await page.evaluate(() => scrollY)).toBe(500);
    await press('Other');
    await press('Nudge');
    await page.waitForFunction(() => scrollY === 550);
  });

published('scroll document stands still under a dialog and leaves a reload and a part to the browser',
  'page-dialog', `component App:
  state answers = 0
  action ask:
    showModal("ask")
  action answer:
    close("ask")
    answers = answers + 1
  view:
    column height="100%":
      header appearance="none" height=60:
        button "Ask" press=ask
        text \`\${answers}\` testId="answers"
      scroll document scrollTop=300 flex=1 min-height=0:
        column height=2000:
          text "Page"
        text "Part" id="part" height=20
        column height=1000:
          text "More"
      dialog id="ask" aria-label="Sure?" position="absolute" inset=0 margin="auto" width=300 height=200:
        button "Yes" press=answer
`, '/',
  async page => {
    const home = page.url();
    await page.waitForFunction(() => scrollY === 300);
    await page.evaluate(() => scrollTo(0, 500));
    await page.addInitScript(() => {
      const {get, set} = Object.getOwnPropertyDescriptor(Element.prototype, 'scrollTop');
      Object.defineProperty(Element.prototype, 'scrollTop',
        {get, set(value) { window.wrote = value; set.call(this, value); }});
    });
    await page.reload();
    await page.waitForFunction(() => scrollY === 500);
    expect(await page.evaluate(() => window.wrote)).toBeUndefined();
    await page.goto('about:blank');
    await page.goto(`${home}#part`);
    await page.waitForFunction(() => document.getElementById('part').getBoundingClientRect().top === 60);
    expect(await page.evaluate(() => window.wrote)).toBeUndefined();
    await page.evaluate(() => scrollTo(0, 500));
    await page.getByRole('button', {name: 'Ask'}).click();
    await page.getByRole('button', {name: 'Yes'}).waitFor();
    await page.mouse.move(400, 500);
    await page.mouse.wheel(0, 300);
    await page.keyboard.press('PageDown');
    // A scroll that starts shows within two frames.
    await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
    expect(await page.evaluate(() => scrollY)).toBe(500);
    await page.getByRole('button', {name: 'Yes'}).click();
    await page.waitForFunction(() => document.querySelector('[data-testid=answers]').textContent === '1');
    expect(await page.evaluate(() => scrollY)).toBe(500);
    await page.mouse.wheel(0, 100);
    await page.waitForFunction(() => scrollY > 500);
  });

for (const [place, before, top] of [
  ['at the root', '', 0],
  ['in a plain box', `    view height="100%":
      header height=40:
        text "Top"
`, 40],
]) {
  const indent = before && '  ';
  published(`a short page that the window scrolls fills it ${place}`, `page-short-${top}`, `component App:
  view:
${before}${indent}    scroll document height="100%" display="flex" flex-direction="column" justify-content="center":
${indent}      text "Empty" testId="empty" height=20
`, '/',
  async page => {
    const middle = await page.evaluate(() => document.querySelector('[data-testid=empty]').getBoundingClientRect().top + 10);
    expect(middle).toBe(await page.evaluate(top => (innerHeight + top) / 2, top));
    expect(await page.evaluate(() => document.documentElement.scrollHeight - innerHeight)).toBe(0);
  });
}

published('scroll document in a modal visit is a box that the app can still move',
  'page-modal', `routes nav:
  home "/" render=build
  sheet "/sheet" render=build
  notfound render=build

component App:
  state place = 0
  state shown = false
  action follow(url: string):
    nav = go(nav, url)
  action leave:
    nav = back(nav)
  action show:
    shown = true
  action further:
    place = 300
  action nudge:
    scrollBy("sheet", 0, 50)
  view:
    view height="100%" navigationKey=\`\${top(nav).id}\` navigate=follow:
      for e in stack(nav) key=e.id:
        if e.name == "home":
          column navigationKey=\`\${e.id}\` position="absolute" inset=0:
            if shown:
              header appearance="none" height=60:
                text "Bar"
            scroll document flex=1 min-height=0:
              button "Show" press=show
              link "Sheet" href="/sheet"
${lines('              ')}
        if e.name == "sheet":
          column navigationKey=\`\${e.id}\` navigationPresentation="modal" position="absolute" inset=0:
            scroll document id="sheet" testId="sheet" scrollTop=place flex=1 min-height=0:
              button "Nudge" press=nudge
              button "Further" press=further
              button "Leave" press=leave
${lines('              ')}
`, '/',
  async page => {
    const press = name => page.getByRole('button', {name}).evaluate(node => node.click());
    const sheet = y => page.waitForFunction(y =>
      document.querySelector('[data-testid=sheet]').scrollTop === y, y);
    await press('Show');
    await page.waitForFunction(() =>
      getComputedStyle(document.documentElement).scrollPaddingTop === '60px');
    await page.evaluate(() => scrollTo(0, 400));
    await page.getByRole('link', {name: 'Sheet'}).evaluate(node => node.click());
    await sheet(0);
    // The session places a new visit in the next frame.
    await page.evaluate(() => new Promise(requestAnimationFrame));
    await press('Nudge');
    await sheet(50);
    await press('Further');
    await sheet(300);
    await press('Leave');
    await page.waitForFunction(() => scrollY === 400);
  });

published('keyed rows that read the address appear once',
  'address-rows', `routes nav:
  home "/" render=build
  item "/item/:id" render=build pages=["p1", "p2"]
component App:
  view:
    column:
      for i in [1, 2, 3] key=i:
        text top(nav).url testId="row" opacity=(top(nav).fragment == "dim" ? 0.5 : 1)
        Mark(words=top(nav).fragment)
        Mark(words="still")
      box overflow="hidden" height=20 scrollTop=10:
        text "A box that opens scrolled" height=80
component Mark(words: string):
  view:
    text words testId="mark"
`, '/item/p1',
  async (page, mode) => {
    const opacity = () => page.getByTestId('row')
      .evaluateAll(nodes => nodes.map(node => getComputedStyle(node).opacity));
    expect(await rows(page)).toEqual(['/item/p1', '/item/p1', '/item/p1']);
    if (mode === 'development') return; // Its session does not follow a new fragment.
    await page.evaluate(() => new Promise(done => {
      addEventListener('hashchange', done, {once: true});
      location.hash = 'dim';
    }));
    expect(await opacity()).toEqual(['0.5', '0.5', '0.5']);
    expect(await rows(page)).toEqual(['/item/p1', '/item/p1', '/item/p1']);
    expect(await page.getByTestId('mark').allTextContents())
      .toEqual(['dim', 'still', 'dim', 'still', 'dim', 'still']);
  });

published('components keep their place beside and inside a pointer condition',
  'pointer-places', `type Device = { pointer: string }
component App:
  resource device = exactViewport() as shape Device
  state count = 0
  action next:
    count = count + 1
  view:
    column:
      button "Next" press=next
      text "one" testId="row"
      text "two" testId="row"
      Mark(words="three")
      if device.pointer == "coarse":
        text "Tap"
      else:
        column:
          Mark(words="four")
          text "five" testId="row"
      Mark(words=\`six \${count}\`)
      Frame():
        text "ten" testId="row"
      Frame():
        text "eleven" testId="row"
component Frame:
  slot
  resource device = exactViewport() as shape Device
  view:
    column:
      if device.pointer == "coarse":
        text "Tap"
      else:
        column:
          text "seven" testId="row"
          text "eight" testId="row"
          text "nine" testId="row"
          children
` + mark, '/',
  async page => {
    const shown = count => ['one', 'two', 'three', 'four', 'five', `six ${count}`,
      'seven', 'eight', 'nine', 'ten', 'seven', 'eight', 'nine', 'eleven'];
    expect(await rows(page)).toEqual(shown(0));
    await page.getByRole('button', {name: 'Next'}).click();
    expect(await rows(page)).toEqual(shown(1));
  });

published('a measured list is the only box, and the app places it', 'manual-list', `routes nav:
  home "/" render=build
  detail "/detail" render=build
  notfound render=build

component App:
  state seen = 0
  action follow(url: string):
    nav = go(nav, url)
  action see:
    seen = seen + 1
  view:
    column navigationKey=\`\${top(nav).id}\` navigate=follow:
      if top(nav).name == "home":
        h1 "Home"
        link "Detail" href="/detail"
        button \`Seen \${seen}\` press=see
        list virtualized=true height=200 estimated-item-height=30 scroll-restoration="manual" testId="own":
          for i in range(500) key=i:
            text \`Card \${i}\`
      if top(nav).name == "detail":
        h1 "Detail"
`, '/',
  async page => {
    const place = () => page.getByTestId('own').evaluate(node => node.scrollTop);
    await page.getByTestId('own').evaluate(node => { node.scrollTop = 3000; });
    await page.getByText('Card 0', {exact: true}).waitFor({state: 'detached'});
    await page.getByRole('link', {name: 'Detail'}).click();
    await heading(page, 'Detail');
    await page.goBack();
    await page.getByText('Card 0', {exact: true}).waitFor();
    expect(await place()).toBe(0);
  });

published('a wheel on a box that the app places leaves a waiting feed its place', 'manual-late', `routes nav:
  home "/" render=build
  detail "/detail" render=build
  notfound render=build

component App:
  state ready = false
  action follow(url: string):
    nav = go(nav, url)
  action fill:
    ready = true
  view:
    column height="100%" navigationKey=\`\${top(nav).id}\` navigate=follow:
      if top(nav).name == "home":
        row overflow-x="auto" width=300 height=60 flex-shrink=0 scroll-restoration="manual" testId="own":
          for i in range(30) key=i:
            text \`Card \${i}\` width=100 flex-shrink=0
        button "Fill" press=fill
        scroll flex=1 min-height=0 testId="feed":
          if ready:
            for i in range(100) key=i:
              text \`Line \${i}\` height=20
      if top(nav).name == "detail":
        link "Home" href="/"
`, '/',
  async page => {
    const own = page.getByTestId('own'), feed = page.getByTestId('feed');
    const fill = () => page.getByRole('button', {name: 'Fill'}).evaluate(node => node.click());
    await fill();
    await page.getByText('Line 99', {exact: true}).waitFor({state: 'attached'});
    await feed.evaluate(node => { node.scrollTop = 400; });
    await page.reload();
    await own.hover();
    await page.mouse.wheel(150, 0);
    await page.waitForFunction(() => document.querySelector('[data-testid=own]').scrollLeft === 150);
    await fill();
    await page.waitForFunction(() => document.querySelector('[data-testid=feed]').scrollTop === 400);
    expect(await own.evaluate(node => node.scrollLeft)).toBe(150);
  });

// Three windows of one app. A window whose guard refuses a tab resets itself and tells the others
// with a message; a window that hears of it sends none, or they would go on for ever.
for (const [what, name, types, declarations, signOut] of [
  ['with a tab that is always refused', 'reset-refused', '', '  derive allowed = "no" == "yes"\n', ''],
  ['with a session on a server', 'reset-session', `type Session = {
  signedIn: bool,
}
source getSession() -> Session:
  url "https://session.invalid/now"
source endSession() -> Session:
  method "POST"
  url "https://session.invalid/out"
`, `  resource session = getSession() as shape Session else empty()
  mutation ended as shape Session
    refreshes session
  derive allowed = session.signedIn
`, '    send ended = endSession()\n'],
]) published(`a sign-out in one window of an app ${what} ends in the others`, name, `${types}routes nav:
  tab home "/" render=request
  tab account "/account" render=request
    when allowed else redirect login
  login "/login" render=request
component App:
${declarations}  action follow(url: string):
    nav = go(nav, url)
  action out:
${signOut}    nav = reset(nav, "/login")
  view:
    column navigationKey=\`\${top(nav).id}\` navigate=follow:
      h1 top(nav).name
      text \`Allowed \${allowed}\`
      button "Sign out" press=out
`, '/', async page => {
  const context = page.context(), url = new URL('/', page.url()).href;
  let signedIn = true;
  await context.route('https://session.invalid/**', route => {
    signedIn &&= !route.request().url().endsWith('/out');
    return route.fulfill({json: {signedIn}, headers: {'access-control-allow-origin': '*'}});
  });
  await context.addInitScript(() => {
    const {postMessage} = BroadcastChannel.prototype;
    window.sent = window.heard = 0;
    window.rounds = new BroadcastChannel('rounds');
    window.rounds.onmessage = () => { window.heard++; };
    BroadcastChannel.prototype.postMessage = function (...message) {
      if (this !== window.rounds) window.sent++;
      return postMessage.apply(this, message);
    };
  });
  const windows = [], opens = types ? 'home' : 'login';
  // What each window has sent since the last reading. A window hears a round after everything that
  // was sent before it, so the answers to that are out before the next round.
  const sent = async () => {
    for (let round = 0; round < 3; round++) {
      for (const window of windows) await window.evaluate(() => { window.rounds.postMessage(0); });
      for (const window of windows) await window.waitForFunction(count => window.heard >= count, windows.length - 1);
      for (const window of windows) await window.evaluate(() => { window.heard = 0; });
    }
    return Promise.all(windows.map(window => window.evaluate(() => {
      const count = window.sent;
      window.sent = 0;
      return count;
    })));
  };
  for (let i = 0; i < 3; i++) {
    const window = i ? await context.newPage() : page;
    windows.push(window);
    await window.goto(url);
    await heading(window, opens);
    await window.getByText(`Allowed ${!!types}`, {exact: true}).waitFor();
    expect((await sent()).slice(0, i)).toEqual(Array(i).fill(0));
  }
  await page.getByRole('button', {name: 'Sign out'}).click();
  await page.getByText('Allowed false', {exact: true}).waitFor();
  for (const window of windows) await heading(window, 'login');
  const [first, ...others] = await sent();
  expect(first).toBeGreaterThan(0);
  expect(others).toEqual([0, 0]);
});

published('Back puts a box where it was, unless the app places it',
  'manual-place', `routes nav:
  home "/" render=build
  detail "/detail" render=build
  notfound render=build

component App:
  state place = 100
  action follow(url: string):
    nav = go(nav, url)
  action first:
    place = 0
  view:
    column navigationKey=\`\${top(nav).id}\` navigate=follow:
      if top(nav).name == "home":
        h1 "Home"
        link "Detail" href="/detail"
        button "First card" press=first
        row overflow-x="auto" width=300 testId="kept":
          for i in range(20) key=i:
            text \`Card \${i}\` width=100 flex-shrink=0
        row overflow-x="auto" width=300 scrollLeft=place scroll-restoration="manual" testId="own":
          for i in range(20) key=i:
            text \`Card \${i}\` width=100 flex-shrink=0
      if top(nav).name == "detail":
        h1 "Detail"
        link "Home" href="/"
`, '/',
  async page => {
    const boxes = ['kept', 'own'].map(id => page.getByTestId(id));
    const places = () => Promise.all(boxes.map(box => box.evaluate(node => node.scrollLeft)));
    for (const box of boxes) await box.evaluate(node => { node.scrollLeft = 500; });
    await page.getByRole('link', {name: 'Detail'}).click();
    await heading(page, 'Detail');
    await page.goBack();
    await heading(page, 'Home');
    await page.waitForFunction(() =>
      document.querySelector('[data-testid=kept]').scrollLeft === 500);
    expect(await places()).toEqual([500, 100]);
    await page.getByRole('button', {name: 'First card'}).click();
    await page.waitForFunction(() =>
      document.querySelector('[data-testid=own]').scrollLeft === 0);
  });

const counter = `component Counter:
  state count = 0
  action add:
    count = count + 1
  view:
    column:
      button "Add" press=add
      text \`\${count}\` testId="count"
`;
test('two permanent counters ship without the binding graph', async () => {
  const {site} = publish('permanent', `component App:
  view:
    column:
      Counter()
      Counter()

${counter}`, false);
  const html = await Bun.file(join(site, 'index.html')).bytes();
  expect(Bun.CryptoHasher.hash('sha256', html, 'hex'))
    .toBe('d036b0a9c83c3ced1194dade3589188bb8990267719ed2d516d92d7ec8b16a9c');
});

published('a component that a condition removes starts afresh when it returns',
  'fresh-component', `component App:
  state shown = true
  action toggle:
    shown = !shown
  view:
    column:
      button "Toggle" press=toggle
      if shown:
        Counter()

${counter}`, '/',
  async page => {
    await press(page, 'Add');
    expect(await text(page, 'count')).toBe('1');
    await press(page, 'Toggle');
    await page.getByTestId('count').waitFor({state: 'detached'});
    await press(page, 'Toggle');
    expect(await text(page, 'count')).toBe('0');
  });

published('a text in a grouped list with a changing role follows its state',
  'grouped-text', `component App:
  state word = "a"
  state on = false
  action next:
    word = word + "b"
  action turn:
    on = !on
  view:
    column:
      for w in ["p", "q"] key=w:
        text word
      list listStyle="plain" role=(on ? "list" : "group"):
        section:
          text word testId="grouped"
          text "Other"
      button "Next" press=next
      button "Turn" press=turn
`, '/',
  async page => {
    await press(page, 'Next');
    expect(await text(page, 'grouped')).toBe('ab');
    await press(page, 'Turn');
    await press(page, 'Next');
    expect(await text(page, 'grouped')).toBe('abb');
  });

// The height cap lets a row paint beyond its box. The list styles every row in place.
published('text updates in a virtualized list that shows all its rows', 'styled-rows',
  `component App:
  state word = "a"
  action next:
    word = word + "b"
  view:
    column:
      list virtualized=true height=200:
        for k in ["p", "q"] key=k:
          text word max-height=64 testId="row"
      button "Next" press=next
`, '/', async page => {
    await press(page, 'Next');
    expect(await rows(page)).toEqual(['ab', 'ab']);
  });

function fragment(title, name, source, check, before) {
  published(title, name, source, null, async (page, mode, html) => {
    if (before) {
      const at = html.lastIndexOf('<script');
      expect(at).toBeGreaterThan(0);
      // Keep the activation script inert while the browser uses the published controls.
      html = html.slice(0, at) + '<template>' + html.slice(at) + '</template>';
    }
    const url = 'https://site.example/';
    await page.route(url + '**', route => {
      if (route.request().url().endsWith('/names')) return route.fulfill({json: ['One']});
      const content = route.request().url().endsWith('/shadow')
        ? `<template shadowrootmode="open">${html}</template>` : html;
      return route.fulfill({contentType: 'text/html',
        body: `<!doctype html><div id="mount">${content}</div>`});
    });
    for (const path of ['shadow', '']) {
      await page.goto(url + path);
      if (before) {
        await before(page);
        await page.locator('template').evaluate(t => t.replaceWith(t.content));
      }
      await check(page);
    }
  }, {flags: ['--fragment', 'mount']});
}

fragment('a fragment activates adjacent button columns beside a conditional counter',
  'columns', `component App:
  state shown = true
  state title = "Ready"
  action toggle:
    shown = !shown
  action choose(value: string):
    title = value
  view:
    column:
      column:
        button press=choose("North") testId="north":
          text title
      column:
        button press=choose("South") testId="south":
          text title
      button "Toggle" press=toggle
      if shown:
        Counter()

${counter}`, async page => {
    await page.getByTestId('north').click();
    expect(await text(page, 'south')).toBe('North');
    await page.getByTestId('south').click();
    expect(await text(page, 'north')).toBe('South');
  });

for (const [kind, field, target] of [
  ['input', 'input aria-label=name', 'input'],
  ['Markdown link', 'text "[Guide](https://example.com/)" markup="markdown"', 'a'],
]) {
  fragment(`a moved row keeps the focus on its ${kind} in a fragment`, 'moved-' + target,
    `component App:
  state flipped = false
  action swap(key: string):
    flipped = !flipped
  view:
    column:
      for name in (flipped ? ["b", "a", "c"] : ["a", "b", "c"]) key=name:
        ${field} testId=name keydown=swap
`, async page => {
      const row = page.getByTestId('b');
      const control = await (target === 'a' ? row.getByRole('link') : row).elementHandle();
      await control.focus();
      await page.keyboard.press('x');
      expect(await row.evaluate(node => node === node.parentElement.firstElementChild)).toBe(true);
      expect(await control.evaluate(node => node.getRootNode().activeElement === node)).toBe(true);
    });
}

fragment('a fragment records edits, presses and submits before activation in its own tree', 'record',
  `component App:
  state first = ""
  state second = ""
  state saved = ""
  action write(value: string):
    first = value
  action change(value: string):
    second = value
  action save:
    saved = saved + "save(" + first + second + ")"
  action send:
    saved = saved + "send(" + first + second + ")"
  view:
    column:
      input value=first input=write submit=send aria-label="One"
      input value=second input=change aria-label="Two"
      button "Save" press=save
      text saved testId="saved"
`, async page => {
    expect(await text(page, 'saved')).toBe('save(ab)send(cb)');
    await press(page, 'Save');
    expect(await text(page, 'saved')).toBe('save(ab)send(cb)save(cb)');
  }, async page => {
    const one = page.getByRole('textbox', {name: 'One'});
    await page.getByRole('textbox', {name: 'Two'}).fill('b');
    await one.fill('a');
    await press(page, 'Save');
    await one.fill('c');
    await one.press('Enter');
    expect(await text(page, 'saved')).toBe('');
  });

fragment('a fragment mounts the rows of a resource in its own tree', 'resource-rows',
  `source names() -> string[]:
  url "https://site.example/names"
component App:
  resource rows = names() as shape string[] else empty()
  view:
    column:
      for name in rows key=name:
        input aria-label=name
`, async page => {
    await page.getByRole('textbox', {name: 'One'}).waitFor();
  });

for (const [kind, routes] of [['tab', tabbed(requested)], ['page', requested]]) {
  published(`a ${kind} that opened the site keeps the label of its button`,
    'returning-' + kind, doubled(routes.replace(' render=request', '')
      + sections('', '        text `${double}` testId="row"')), '/',
    async page => {
      await page.getByRole('link', {name: 'Second'}).click();
      await heading(page, 'Second');
      await page.getByRole('link', {name: 'Home'}).click();
      await heading(page, 'Home');
      await page.getByRole('button', {name: 'Next', exact: true}).click();
      await page.getByRole('link', {name: 'Second'}).click();
      await heading(page, 'Second');
      expect(await rows(page)).toEqual(['2']);
    });
}

for (const [kind, panes] of [
  ['stack', `      for t in nav.tabs key=t.name:
        for entry in t.stack key=entry.id:
          column navigationKey=\`\${entry.id}\`:
            input aria-label=entry.name testId=entry.name`],
  ['fixed', `      column navigationKey="0":
        text \`Home \${count}\`
        input aria-label="Home" testId="home"`],
]) {
  published(`a covered tab keeps its field when the other tab loads with a ${kind} pane`,
    'covered-' + kind, doubled(tabbed(requested).replace(' render=request', '')
      + sections(panes, '        text `${double}` testId="row"')), '/',
    async page => {
      const field = page.getByTestId('home');
      await field.fill('typed draft');
      await page.getByRole('link', {name: 'Second'}).click();
      await heading(page, 'Second');
      await page.getByRole('link', {name: 'Home'}).click();
      await heading(page, 'Home');
      expect(await field.inputValue()).toBe('typed draft');
    });
}

const sharedEntry = input => requested.replace(' render=request', '') + sections(`      text top(nav).${input}
      Entry(label="One")
      Entry(label="Two")`, '') + `component Entry(label: string):
  view:
    column:
      text label
      input aria-label=label
`;
const keepDrafts = names => async page => {
  const fields = page.getByRole('textbox');
  await fields.nth(0).fill('first');
  await fields.nth(1).fill('second');
  for (const name of names) {
    await page.getByRole('link', {name}).click();
    await heading(page, name);
    expect(await fields.evaluateAll(nodes => nodes.map(node => node.value)))
      .toEqual(['first', 'second']);
  }
};
published('typed text in a component that two pages share stays after a link when a page shows its fragment',
  'shared-entry', sharedEntry('fragment'), '/', keepDrafts(['Second', 'Home']));
published('typed text in a component shared with a path parameter page stays after a link',
  'shared-path', sharedEntry('params.id').replace('"/second"', '"/second/:id"')
    .replace('href="/second"', 'href="/second/7"'),
  '/second/7', keepDrafts(['Home', 'Second']), {shell: 'routes/1.html'});

for (const data of [false, true]) {
  const routes = data ? `source names(id: string) -> string[]:
  url "https://site.example/names/{id}"
` + requested.replace(' render=request', '') : requested;
  test(`an automatic menu keeps the script policy of ${data ? 'data' : 'request'} regions`, async () => {
    const {site, regions} = publish('region-menu-' + data, routes + `component App:
${data ? '  resource items = names(top(nav).name)' : ''}
  state count = 0
  action next:
    count = count + 1
  action follow(url: string):
    nav = go(nav, url)
  view:
    column navigationKey=top(nav).id.toString() navigate=follow:
      button "Open" popovertarget="menu"
      column id="menu" role="menu" popover="auto" aria-label="Menu":
        button "Next" role="menuitem" press=next
      text count.toString()
      if top(nav).name == "home":
        link "Second" href="/second"
${data ? '      for item in items key=item:\n        text item' : ''}
`, false);
    expect(regions.data === true).toBe(data);
    expect(regions.policies['index.html']).toBeDefined();
    for (const [file, policy] of Object.entries(regions.policies)) {
      const html = await Bun.file(join(site, file)).text();
      expect(Object.keys(importMap(html).integrity).length).toBeGreaterThan(0);
      expect(policy).toBe(policyOf(html));
    }
  });
}

const opened = (page, id) => page.getByTestId(id)
  .evaluate(node => node.matches(':popover-open'));

for (const [kind, opener, action] of [
  ['popovertarget', 'popovertarget="more"', ''],
  ['showPopover', 'id="opener" press=reveal', '  action reveal:\n    showPopover("more", source="opener")'],
]) {
  published(`Tab leaves a menu opened during parsing with ${kind}`, 'early-' + kind,
    `component App:
  state count = 0
${action}
  action pick:
    count = count + 1
  view:
    column:
      button "Menu" popovertarget="menu"
      column id="more" popover="auto" role="menu" aria-label="More" testId="more":
        button "Three" role="menuitem" press=pick
      column id="menu" popover="auto" role="menu" aria-label="Menu" testId="menu":
        button "One" role="menuitem" press=pick
        button "More" role="menuitem" ${opener}
      button "After" press=pick
`, null,
    async (page, mode, html) => {
      const url = 'https://site.example/';
      await page.route(url, route => route.fulfill({contentType: 'text/html', body: ''}));
      await page.goto(url);
      const at = html.lastIndexOf('<script');
      expect(at).toBeGreaterThan(0);
      // Pause after activation, before the script that sets the menu tab stops.
      await page.evaluate(start => { document.open(); document.write(start); }, html.slice(0, at));
      await press(page, 'Menu');
      await page.getByRole('menuitem', {name: 'More'}).click();
      await page.evaluate(end => { document.write(end); document.close(); }, html.slice(at));
      // The inner menu precedes its opener in the document.
      await page.waitForFunction(() =>
        document.querySelector('[data-testid=more] [role=menuitem]').tabIndex === 0);
      await page.getByRole('menuitem', {name: 'More'}).focus();
      await page.keyboard.press('Tab');
      expect(await page.getByTestId('more').evaluate(n => n.contains(document.activeElement))).toBe(true);
      expect([await opened(page, 'menu'), await opened(page, 'more')]).toEqual([true, true]);
      await page.getByRole('menuitem', {name: 'One'}).focus();
      await page.keyboard.press('Shift+Tab');
      expect(await opened(page, 'menu')).toBe(false);
    });
}
