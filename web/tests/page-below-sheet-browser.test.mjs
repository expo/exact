// What a browser shows below a modal, and which columns a split keeps under one.
import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webPublisher} from './support/browser.mjs';

const app = (rows, {home = '', note = ''} = {}) => `routes nav:
${rows}
    next "/next" Next

component App:
  state count = 0
  state mode = ""
  provide:
    count = count
    mode = mode
    more = more
    ask = ask
    both = both
    next = next
    leave = leave
  action more:
    count = count + 1
  action ask(value: string):
    mode = value
    count = count + 1
  action both:
    count = count + 1
    nav = push(nav, "/note")
  action next:
    nav = push(nav, "/next")
  action leave:
    nav = back(nav)
  view:
    main navigationKey=\`\${top(nav).id}\` width="100%" height="100%":
      outlet

component Home:
  inject:
    count: number
    both: action
  view:
    column${home} position="absolute" inset=0 testId="home":
      text \`Home \${count}\` testId="below"
      button "Both" press=both testId="both"

component Note:
  inject:
    count: number
    mode: string
    more: action
    ask: action(string)
    next: action
    leave: action
  state draft = ""
  action edit(value: string):
    draft = value
  view:
    column${note} position="absolute" inset=0 testId="note":
      text \`Note \${count} \${mode}\` testId="above"
      input value=draft input=edit aria-label="Draft" testId="draft"
      button "More" press=more testId="more"
      button "Ask" press=ask("modal") testId="ask"
      button "Next" press=next testId="next"
      button "Close" press=leave testId="leave"

component Next:
  inject:
    leave: action
  view:
    column position="absolute" inset=0 testId="next-page":
      text "Next"
      button "Done" press=leave testId="done"
`;

let dir, browser;
beforeAll(async () => {
  dir = mkdtempSync(join(tmpdir(), 'exact-below-sheet-'));
  browser = await suiteBrowser();
});
afterAll(async () => {
  await browser?.close();
  if (dir) rmSync(dir, {recursive: true, force: true});
});

async function open(name, source, {width = 900, flags = [], path = '/'} = {}) {
  const at = join(dir, name), site = join(at, 'site');
  mkdirSync(at);
  writeFileSync(join(at, 'app.contract'), source);
  const id = 'com.example.below';
  writeFileSync(join(at, 'app.json'), JSON.stringify({name, id, app: {id, name}}));
  const build = Bun.spawnSync([webPublisher(process.env.EXACT_BIN), '--static-web', 'build', at, '--out', site, ...flags]);
  if (build.exitCode !== 0) throw new Error(build.stdout.toString() + build.stderr.toString());
  const page = await browser.newPage();
  page.setDefaultTimeout(5000);
  const errors = [];
  page.on('pageerror', error => errors.push(String(error)));
  await page.setViewportSize({width, height: 700});
  await page.route('https://app.test/**', route => {
    const file = new URL(route.request().url()).pathname;
    return route.fulfill({path: join(site, /\.\w+$/.test(file) ? file : join(file, 'index.html'))});
  });
  await page.goto('https://app.test' + path);
  const node = id => page.locator(`[data-testid=${id}]`);
  return {
    page,
    node,
    press: id => node(id).click(),
    text: id => node(id).textContent(),
    /** Two frames, in which the page has heard of a new width. */
    settled: () => page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(done))))),
    /** The element that draws a page, its horizontal edges, and whether it shows and takes input. */
    drawn: id => node(id).evaluate(node => {
      const {left, right} = node.getBoundingClientRect();
      const shows = node.checkVisibility({visibilityProperty: true}) && getComputedStyle(node).clipPath === 'none';
      return [node.localName, left, right, shows ? 'shown' : 'hidden', node.closest('[inert]') ? 'inert' : 'live'].join(' ');
    }),
    async close() {
      expect(errors).toEqual([]);
      await page.close();
    },
  };
}

const home = '  home "/" Home:\n';
const split = '  home "/" split Home width=320:\n';
const list = {home: ' navigationSplit=320'};

for (const flags of [[], ['--dev']]) {
  const form = flags.length ? 'development' : 'release';
  const asks = value => ({note: ` navigationPresentation=${value}`});

  for (const [name, rows, pages, width] of [
    ['a sheet', `${home}    note "/note" modal Note`],
    ['a page that asks for a modal', `${home}    note "/note" Note`, asks('"modal"')],
    ['a page that computes a modal', `${home}    note "/note" Note`, asks('(count > 0 ? "modal" : "")')],
    ['a sheet in a split', `${split}    note "/note" modal Note`],
    ['a page that asks for a modal in a split', `${split}    note "/note" Note`, asks('"modal"')],
    ['a sheet over a list with a width', `${home}    note "/note" modal Note`, list, 1000],
    ['a sheet over a list in a narrow window', `${home}    note "/note" modal Note`, list, 700],
  ]) test(`the page below ${name} stays up to date, ${form}`, async () => {
    const at = await open(`${name}-${form}`, app(rows, pages), {flags, width});
    // The turn that opens the modal changes the page below it too.
    await at.press('both');
    expect(await at.text('below')).toBe('Home 1');
    await at.press('more');
    expect(await at.text('above')).toBe('Note 2 ');
    expect(await at.text('below')).toBe('Home 2');
    expect(await at.drawn('home')).toEndWith(' shown inert');
    await at.close();
  }, 60000);

  test(`the page below shows its state when an open page becomes a modal, ${form}`, async () => {
    const at = await open(`becomes-${form}`, app(`${home}    note "/note" Note`, asks('mode')), {flags});
    await at.press('both');
    expect(await at.drawn('home')).toEndWith(' hidden inert');
    await at.press('ask');
    expect(await at.drawn('home')).toEndWith(' shown inert');
    expect(await at.text('below')).toBe('Home 2');
    await at.close();
  }, 60000);

  for (const [name, rows, wide] of [
    ['a stack', `${home}    note "/note" modal-on-compact Note`, ['div 0 700 shown live', 'div 0 700 hidden inert']],
    ['a split', `${split}    note "/note" modal-on-compact Note`, ['div 320 700 shown live', 'div 0 320 shown live']],
  ]) test(`a compact modal in ${name} is a sheet below 600 pixels, ${form}`, async () => {
    const at = await open(`compact-${name}-${form}`, app(rows), {flags, width: 599});
    await at.press('both');
    const read = async () => [await at.drawn('note'), await at.drawn('home')];
    const sheet = ['dialog 0 599 shown live', 'div 0 599 shown inert'];
    expect(await read()).toEqual(sheet);
    expect(await at.page.getByRole('dialog').count()).toBe(1);
    await at.press('more');
    expect(await at.text('below')).toBe('Home 2');
    await at.node('draft').fill('kept');
    // The page changes with the width, and keeps its state.
    for (const [width, expected] of [[700, wide], [599, sheet]]) {
      await at.page.setViewportSize({width, height: 700});
      await at.settled();
      expect(await read()).toEqual(expected);
      expect(await at.node('draft').inputValue()).toBe('kept');
      expect(await at.node('draft').evaluate(node => node === document.activeElement)).toBe(true);
    }
    await at.page.keyboard.press('Escape');
    await at.settled();
    expect(await at.node('note').count()).toBe(0);
    expect(await at.drawn('home')).toBe('div 0 599 shown live');
    await at.close();
  }, 60000);

  for (const [name, value] of [['asks', '"push"'], ['computes', '(count >= 0 ? "push" : "")']])
    for (const [shape, rows, pages] of [['split', split, {}], ['list', home, list]])
      test(`a modal route whose page ${name} push takes the detail column of a ${shape}, ${form}`, async () => {
        const source = app(`${rows}    note "/note" modal Note`, {...pages, ...asks(value)});
        const at = await open(`push-${name}-${shape}-${form}`, source, {flags, width: 1000});
        await at.press('both');
        expect(await at.drawn('note')).toBe('div 320 1000 shown live');
        expect(await at.drawn('home')).toBe('div 0 320 shown live');
        await at.press('more');
        expect(await at.text('below')).toBe('Home 2');
        await at.close();
      }, 60000);

  for (const [name, pages] of [['a route', list], ['a computed list', {home: ' navigationSplit=(count > 99 ? "0" : "320")'}], ['a page', {...list, ...asks('"fullscreen"')}]])
    test(`a full screen that ${name} opens covers the list, ${form}`, async () => {
      const rows = `${home}    note "/note" ${name === 'a page' ? '' : 'fullscreen '}Note`;
      const at = await open(`full-${name}-${form}`, app(rows, pages), {flags, width: 1000});
      await at.press('both');
      expect(await at.drawn('note')).toBe('div 0 1000 shown live');
      expect(await at.drawn('home')).toEndWith(' hidden inert');
      // What it opens stays over the list too.
      await at.press('next');
      expect(await at.drawn('next-page')).toBe('div 0 1000 shown live');
      await at.press('done');
      await at.press('leave');
      expect(await at.text('below')).toBe('Home 1');
      expect(await at.drawn('home')).toEndWith(' shown live');
      await at.close();
    }, 60000);

  test(`a full screen covers the list before and after its scripts run, ${form}`, async () => {
    const source = app(`${home}    note "/note" fullscreen Note render=build`, list);
    const at = await open(`full-cold-${form}`, source.replace('Home:\n', 'Home render=build:\n'), {flags, width: 1000, path: '/note'});
    expect(await at.drawn('note')).toBe('div 0 1000 shown live');
    expect(await at.drawn('home')).toEndWith(' hidden inert');
    await at.close();
  }, 60000);
}
