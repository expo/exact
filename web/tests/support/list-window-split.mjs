import { expect, test } from 'bun:test';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { once, rejectionMessage } from './differential.mjs';

const names = (first, count) => JSON.stringify(Array.from({ length: count }, (_, i) => `${first}${i}`));
// A request route splits the release scripts. Navigation hands the lists to the shared script.
const routes = `routes nav:
  home "/" render=build
  item "/item/:id" render=request
`;
const source = `${routes}
component App:
  state changed = false
  state open = false
  state got = ""
  action change:
    changed = true
  action show:
    open = true
  action pick(value: string):
    got = \`\${got}\${value};\`
  view:
    column:
      link "Home" href="/" testId="home"
      link "Other" href="/item/other" testId="other"
      button "Change" press=change testId="change"
      button "Show" press=show testId="show"
      text got testId="got"
      list virtualized=true height=200 testId="shared":
        for name in (changed ? ${names('b', 1)} : ${names('a', 2)}) key=name:
          button name press=pick(name) testId="shared-row"
      list virtualized=true height=200 testId="long":
        for name in (changed ? ${names('r', 41)} : ${names('r', 40)}) key=name:
          text name height=40 testId="long-row"
      if top(nav).name == "item":
        text top(nav).params.id testId="id"
        list virtualized=true height=200 testId="late":
          for name in (open ? ["c", "d"] : []) key=name:
            column:
              text name testId="late-row"
              input aria-label=name testId=\`late-\${name}\`
`;

const fixed = `${routes}
component App:
  view:
    column:
      link "Other" href="/item/other" testId="other"
      list virtualized=true height=200 testId="long":
        for name in ${names('r', 40)} key=name:
          text name height=40 testId="long-row"
      if top(nav).name == "item":
        text top(nav).params.id testId="id"
`;

export function registerSplitLists({ cli, root, frames, browser }) {
  const visit = async (files, path, act, html = files) => {
    const page = await browser().newPage({ viewport: { width: 420, height: 800 } }), errors = [];
    page.on('pageerror', error => errors.push(error.message));
    try {
      await page.route('**/*', route => {
        const { pathname } = new URL(route.request().url());
        if (pathname.startsWith('/regions/')) return route.fulfill({ contentType: 'text/javascript', body: files(pathname.slice(1)) });
        return route.fulfill({ contentType: 'text/html', body: html(pathname === '/' ? 'index.html' : 'routes/1.html') });
      });
      await page.goto('https://window.example' + path);
      const rows = async list => {
        await frames(page);
        return page.getByTestId(list + '-row').allTextContents();
      };
      const scroll = top => page.getByTestId('long').evaluate((list, top) => { list.scrollTop = top; }, top);
      await act({ page, rows, scroll });
      expect(errors).toEqual([]);
    } finally { await page.close(); }
  };

  const journey = item => async ({ page, rows, scroll }) => {
    const whole = async (last, note) => {
      await scroll(0);
      expect((await rows('long')).slice(0, 5), note).toEqual(['r0', 'r1', 'r2', 'r3', 'r4']);
      await scroll(1e6);
      const end = await rows('long');
      expect(end.at(-1), note).toBe(last);
      expect(new Set(end).size, note + ': each row is mounted once').toBe(end.length);
      await scroll(0);
    };
    expect(await rows('shared'), 'the first script adopts the published rows').toEqual(['a0', 'a1']);
    await whole('r39', 'first script');
    await page.getByTestId('shared-row').first().click();
    expect(await page.getByTestId('got').textContent(), 'an adopted row answers a press').toBe('a0;');
    await page.getByTestId('change').click();
    expect(await rows('shared'), 'a change removes the published rows').toEqual(['b0']);
    if (item) {
      expect(await rows('late')).toEqual([]);
      await page.getByTestId('show').click();
      expect(await rows('late')).toEqual(['c', 'd']);
      await page.getByTestId('late-d').fill('typed');
    }
    await page.getByTestId('other').click();
    await page.getByTestId('id').filter({ hasText: 'other' }).waitFor();
    expect(await rows('shared'), 'the next script adopts the rows of the first').toEqual(['b0']);
    await page.getByTestId('shared-row').click();
    expect(await page.getByTestId('got').textContent()).toBe('a0;b0;');
    if (item) {
      expect(await rows('late'), 'the next script adopts a list published empty').toEqual(['c', 'd']);
      expect(await page.getByTestId('late-d').inputValue(), 'an adopted row keeps its text').toBe('typed');
    }
    await whole('r40', 'next script');
    await page.getByTestId('home').click();
    await page.getByTestId('id').waitFor({ state: 'detached' });
    expect(await rows('shared')).toEqual(['b0']);
  };

  const publish = async (contract, mode, check) => {
    const app = mkdtempSync(join(tmpdir(), 'list-window-split-')), out = join(app, 'site');
    try {
      writeFileSync(join(app, 'app.json'), JSON.stringify({ app: { id: 'com.example.lists', name: 'Lists' } }));
      writeFileSync(join(app, 'app.contract'), contract);
      const built = Bun.spawnSync([cli, '--static-web', 'build', app, '--out', out, '--json', ...(mode === 'development' ? ['--dev'] : [])], { cwd: root });
      expect(built.exitCode, built.stdout.toString() + built.stderr.toString()).toBe(0);
      if (mode === 'release') expect(JSON.parse(built.stdout.toString()).result.regions.continuation).toBeString();
      await check(file => readFileSync(join(out, file), 'utf8'));
    } finally { rmSync(app, { recursive: true, force: true }); }
  };

  test('release scripts of a split site scroll a list with fixed data', () =>
    publish(fixed, 'release', read => visit(read, '/', async ({ rows, scroll }) => {
      expect(await rows('long')).not.toContain('r39');
      await scroll(1e6);
      expect((await rows('long')).at(-1)).toBe('r39');
    })), 60000);

  for (const mode of ['release', 'development']) test(`${mode} scripts of a split site share each virtualized list`, () =>
    publish(source, mode, async read => {
      await visit(read, '/item/first', journey(true));
      await visit(read, '/', journey(false));
      if (mode === 'development') return;
      const listening = file => once(read(file), 'hidden=true;windowDropTree(r);', 'hidden=true;');
      expect(await rejectionMessage(visit(read, '/item/first', journey(true), listening)))
        .toMatch('next script: each row is mounted once');
    }), 60000);
}
