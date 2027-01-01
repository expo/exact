// Seven pages that count filtered rows, in one client document or one for each route. The counts
// share a factory, and a page's view brings the counts that only it reads. Each count is right when
// its page first shows, after the filter changes while the page is away, and on return. In the last
// app an action, another page and a derive of the first script read some of the counts.
import assert from 'node:assert/strict';
import {beforeAll, test} from 'bun:test';
import {mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {withPublicationHost} from './publication-host.mjs';
import {suiteBrowser} from '../../../tools/browser/launch.mjs';

const read = name => readFileSync(new URL('derived-counts/' + name, import.meta.url), 'utf8');
const pages = Array.from({length: 7}, (_, i) => i + 1);
const swap = (text, from, to) => {
  assert.equal(text.split(from).length, 2, from);
  return text.replace(from, () => to);
};
const plain = swap(read('app.contract'), '      button "Page 1" press=visit("/page1")\n',
  pages.map(i => `      button "Page ${i}" press=visit("/page${i}")\n`).join(''));
const twice = pages.flatMap(i => [`r${i}p1`, `r${i}p2`]);
const readers = [
  ['  action bump:', `${twice.map(id => `  derive twice_${id} = count_${id} * 2\n`).join('')}  state noted = 0
  action note:
    noted = count_r1p3
  action bump:`],
  ['        text "Home"', `        text \`Twice ${twice.map(id => `\${twice_${id}}`).join(' ')}\``],
  ['      button "Page 1"', '      button `Noted ${noted}` press=note\n      button "Page 1"'],
  ['          text `Page 3 panel 1:', '          text `Also ${count_r2p3}`\n          text `Page 3 panel 1:'],
].reduce((text, [from, to]) => swap(text, from, to), plain);

// `publish` writes the app at a directory beside `work()` and returns where and its regions.
export function derivedCountsTests(engines, work, publish) {
  const sites = {};
  beforeAll(() => {
    for (const [name, source] of Object.entries({plain, documents: plain, readers})) {
      const app = join(work(), `counts-${name}-app`);
      mkdirSync(app);
      writeFileSync(join(app, 'app.contract'), source);
      const config = JSON.parse(read('app.json'));
      config.web_routes.client_shell = name !== 'documents';
      writeFileSync(join(app, 'app.json'), JSON.stringify(config));
      sites[name] = publish('counts-' + name, app);
    }
  }, 60000);

  for (const [engine, options] of Object.entries(engines)) {
    const run = (title, site, check) => test(`${engine} ${title}`, async () => {
      const {out, regions} = sites[site], browser = await suiteBrowser(engine, options);
      const context = await browser.newContext();
      try {
        await withPublicationHost(out, async origin => {
          const page = await context.newPage(), errors = [], asked = [];
          page.on('pageerror', error => errors.push(error.message));
          page.on('request', request => asked.push(new URL(request.url()).pathname));
          const press = name => page.getByRole('button', {name, exact: true}).click();
          const open = async (i, count) => {
            await press('Page ' + i);
            await shows(i, count);
          };
          const shows = async (i, count) => {
            await page.getByText(`Page ${i} panel 1: `).waitFor();
            const lines = (await page.locator('main').innerText()).split('\n').filter(line => line.endsWith('matching'));
            assert.deepEqual(lines, [1, 2, 3].map(panel => `Page ${i} panel ${panel}: ${count} matching`));
          };
          await page.goto(origin);
          await page.getByRole('button', {name: 'Min 0'}).waitFor();
          await check({page, asked, press, open, shows, regions, origin});
          assert.deepEqual(errors, []);
        });
      } finally {
        await context.close();
      }
    }, 60000);

    for (const site of ['plain', 'documents']) run(`a view brings its counts, which follow a change made while it is away (${site})`, site, async ({page, asked, press, open, shows, regions, origin}) => {
      const fetched = () => pages.filter(i => asked.includes(regions.templates['page' + i]));
      await page.getByText('Home').waitFor();
      assert.deepEqual(fetched(), []);
      for (const i of pages) {
        await open(i, 3);
        assert.deepEqual(fetched(), pages.slice(0, i));
      }
      for (let min = 0; min < 3; min++) await press('Min ' + min);
      await shows(7, 2);
      for (const i of pages.slice(0, 6)) await open(i, 2);
      for (let min = 3; min < 6; min++) await press('Min ' + min);
      await page.goBack();
      await shows(5, 1);
      await page.goto(origin + 'page4');
      await shows(4, 3);
    });

    run('counts that the first script reads are there before their view', 'readers', async ({page, asked, press, open, regions}) => {
      await page.getByText('Twice' + ' 6'.repeat(14)).waitFor();
      await press('Noted 0');
      await page.getByRole('button', {name: 'Noted 3'}).waitFor();
      for (let min = 0; min < 3; min++) await press('Min ' + min);
      await page.getByText('Twice' + ' 4'.repeat(14)).waitFor();
      assert.ok(pages.every(i => !asked.includes(regions.templates['page' + i])));
      await open(3, 2);
      await page.getByText('Also 2').waitFor();
      assert.ok(!asked.includes(regions.templates.page2));
      for (const i of pages) await open(i, 2);
      await press('Noted 3');
      await page.getByRole('button', {name: 'Noted 2'}).waitFor();
    });
  }
}
