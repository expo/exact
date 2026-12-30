import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {inBrowser, publishLiteral} from './route-loading/literal-browser.mjs';
import {webPublisher} from './support/browser.mjs';

// The document shows about two elements for each of `rows`, from a loop with one `text` in the plan.
// The early press queue does not take `Fit` or the icon, whose actions read the viewport.
const app = (rows, load = '') => `routes nav:
  home "/" render=build
  notfound render=build
type Viewport = {width: number}
component App:
  resource viewport = exactViewport() as shape Viewport
${load}  state log = ""
  state draft = ""
  action add:
    log = log + "add "
  action fit:
    log = log + (current(viewport) ? "fit " : "none ")
  action key(name: string):
    log = log + "key:" + draft + " "
  action type(value: string):
    draft = value
  view:
    column:
      button "Add" press=add
      button "Fit" press=fit
      button aria-label="Icon" press=fit:
        image "symbol:star" width=24 height=24
      input aria-label="Draft" value=draft input=type keydown=key testId="draft"
      text log testId="log"
      text \`\${viewport.width}\` testId="width"
      for i in range(${rows}) key=i:
        row:
          text \`Line \${i}\`
`;

let dir, cli;
const sites = {};
beforeAll(() => {
  dir = mkdtempSync(join(tmpdir(), 'exact-paused-start-'));
  cli = webPublisher(process.env.EXACT_WEB_PUBLISHER);
  for (const [name, rows] of [['large', 300], ['small', 20]]) {
    sites[name] = publishLiteral(dir, name, app(rows), cli);
    expect(sites[name].ok, JSON.stringify(sites[name].findings)).toBe(true);
  }
}, 120000);
afterAll(() => { if (dir) rmSync(dir, {recursive: true, force: true}); });

const pauses = out => readFileSync(join(out, 'index.html'), 'utf8').includes('const pause=');

test('only a large document pauses in its start', () => {
  expect(pauses(sites.large.out)).toBe(true);
  expect(pauses(sites.small.out)).toBe(false);
});

test('a large document pauses in an app whose modules supply no view', () => {
  const source = join(dir, 'modules'), out = join(source, 'site');
  mkdirSync(source);
  writeFileSync(join(source, 'app.json'), JSON.stringify({name: 'Data', app: {id: 'dev.exact.data', name: 'Data'}}));
  writeFileSync(join(source, 'app.ts'), 'export async function load() { return "Loaded"; }');
  writeFileSync(join(source, 'app.contract'), app(300, '  resource label = load() as shape string\n')
    .replace('text log', 'text label\n      text log'));
  const built = Bun.spawnSync([cli, '--static-web', 'build', source, '--out', out]);
  expect(built.exitCode, built.stdout.toString() + built.stderr.toString()).toBe(0);
  expect(pauses(out)).toBe(true);
});

// Holds each pause until the test ends it.
const init = () => {
  self.held = [];
  Object.defineProperty(self, 'scheduler', {value: {postTask: run => new Promise(done => held.push(() => done(run())))}});
};
// The document holds another width until the app has read this one.
const viewport = {width: 777, height: 700};
const waiting = page => page.evaluate(() => held.length);
const resume = page => page.evaluate(() => held.shift()());
const text = (page, id) => page.getByTestId(id).textContent();

for (const engine of ['chromium', 'firefox', 'webkit']) {
  const visit = async (address, check) => inBrowser(await suiteBrowser(engine), sites.large, 'native', async context => {
    await context.page.setViewportSize(viewport);
    await context.open(address);
    await check(context.page);
    expect(context.errors).toEqual([]);
  }, {init});

  test(`${engine} a start takes the presses of each pause once and in order`, () => visit('/', async page => {
    await page.evaluate(() => {
      self.heard = 0;
      document.querySelector('button').closest('body>*').addEventListener('click', () => heard++, true);
    });
    for (const names of [['Fit', 'Add'], ['Icon']]) {
      expect(await waiting(page)).toBe(1);
      for (const name of names) await page.getByRole('button', {name}).click();
      expect(await text(page, 'log')).toBe('');
      expect(await text(page, 'width')).not.toBe('777');
      await resume(page);
    }
    expect(await waiting(page)).toBe(0);
    expect(await text(page, 'log')).toBe('fit add fit ');
    expect(await text(page, 'width')).toBe('777');
    expect(await page.evaluate(() => heard)).toBe(3);
    await page.getByRole('button', {name: 'Add'}).click();
    expect(await text(page, 'log')).toBe('fit add fit add ');
  }), 60000);

  for (const pause of [1, 2]) test(`${engine} a key ends pause ${pause} and comes after the press before it`, () => visit('/', async page => {
    if (pause === 2) await resume(page);
    expect(await waiting(page)).toBe(1);
    await page.getByRole('button', {name: 'Fit'}).click();
    await page.getByTestId('draft').focus();
    await page.keyboard.press('a');
    expect(await text(page, 'log')).toBe('fit key: ');
    await page.keyboard.press('b');
    expect(await text(page, 'log')).toBe('fit key: key:a ');
    await resume(page);
    expect(await waiting(page)).toBe(0);
    expect(await text(page, 'log')).toBe('fit key: key:a ');
    expect(await page.getByTestId('draft').inputValue()).toBe('ab');
  }), 60000);

  test(`${engine} a start does not pause at an address that the document does not show`, () => visit('/?q=1', async page => {
    expect(await waiting(page)).toBe(0);
    expect(await text(page, 'width')).toBe('777');
  }), 60000);
}
