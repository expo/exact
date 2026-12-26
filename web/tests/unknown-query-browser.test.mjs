import {afterAll, beforeAll, describe, test, expect} from 'bun:test';
import {mkdtempSync, readFileSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {inBrowser, publishLiteral} from './route-loading/literal-browser.mjs';
import {webPublisher} from './support/browser.mjs';
import {prose} from './support/published-pages.mjs';

// A linker, two ads and a mail add these. One has an escape that does not decode, one no value.
const outside = ['_gl=1*abc', 'fbclid=x&utm_source=%ZZ&_ga&_contextual=1'];
const app = (route, reads, page = prose, home = 'home "/"') => `routes nav:
  ${home}
  ${route}
  notfound render=build
component App:
  action follow(url: string):
    nav = go(nav, url)
  view:
    column navigationKey=\`\${top(nav).id}\` navigate=follow:
      h1 \`Page \${top(nav).name}\`
      text \`Reads \${${reads}}\` testId="reads"
      link "Home" href="/"
${['home', 'a'].map(name => `      if top(nav).name == "${name}":\n${page}\n`).join('')}`;
const small = '        text "Small"';
const declared = 'a "/a" ?q: string = ""';
const query = 'searchParam(top(nav), "q")';

const pages = [
  ['a split page', {source: app('a "/a"', 'top(nav).url'), split: true, reads: '/a'}],
  // The router of these pages arrives with the first link.
  ['a page before its router', {source: app('a "/a"', 'top(nav).name'), split: true, deferred: true, reads: 'a'}],
  // Back to an address that the router spells anew drops its part, so the second has none.
  ...[['_context', '#part'], ['%5Fcontext', '']].map(([name, part]) => [`a page over a tab, ${name}`, {
    source: app('a "/a"', 'top(nav).name', prose, 'tab home "/"\n  tab away "/away"'),
    split: true, deferred: true, part, kept: `${name}=%2Faway`, reads: 'a'}]),
  ['a declared parameter', {source: app(declared, query), split: true, kept: 'q=hi', reads: 'hi'}],
  ['a declared parameter without a split', {source: app(declared, query, small), kept: 'q=hi', reads: 'hi'}],
  ['a page without a split', {source: app('a "/a"', 'top(nav).url', small), reads: '/a'}],
  // Its release document has no router, so the browser owns the address.
  ['a prerendered page', {source: app('a "/:slug" render=build pages=["a", "b"]', 'top(nav).name'), split: true,
    static: true, reads: 'a', document: path => path.startsWith('/a') ? 'a/index.html' : undefined}],
];

describe('An address with parameters that the app does not declare opens its page', () => {
  let dir;
  const sites = [];
  beforeAll(() => {
    dir = mkdtempSync(join(tmpdir(), 'exact-unknown-query-'));
    const cli = webPublisher(process.env.EXACT_WEB_PUBLISHER);
    for (const [i, [title, page]] of pages.entries()) for (const dev of [false, true]) {
      const site = publishLiteral(dir, `site-${i}-${dev}`, page.source, cli, dev);
      expect(site.ok, JSON.stringify(site.findings)).toBe(true);
      expect(!!site.regions, title).toBe(!dev && !!page.split);
      if (page.deferred && !dev) {
        const {document} = site.routes.find(row => row.pattern === '/a');
        expect(readFileSync(join(site.out, document), 'utf8'), title).not.toContain('routeURL');
      }
      const search = [outside[0], page.kept, outside[1]].filter(Boolean).join('&');
      const kept = dev || !page.static ? page.kept?.replace('%5F', '_') : search;
      const {part = '#part'} = page;
      sites.push({title: `${title}, ${dev ? 'development' : 'release'}`, site, ...page,
        opens: `/a?${search}${part}`, address: `/a${kept ? '?' + kept : ''}${part}`});
    }
  }, 120000);
  afterAll(() => { if (dir) rmSync(dir, {recursive: true, force: true}); });

  for (const engine of ['chromium', 'firefox', 'webkit']) test(engine, async () => {
    const browser = await suiteBrowser(engine);
    try {
      const results = await Promise.allSettled(sites.map(({title, site, opens, address, reads, document}) =>
        inBrowser(browser, site, 'precommit', async ({page, open, errors}) => {
          page.setDefaultTimeout(10000);
          const shows = (name, value) => page.waitForFunction(([name, value]) =>
            document.querySelector('h1')?.textContent === `Page ${name}` &&
            document.querySelector('[data-testid=reads]').textContent === `Reads ${value}`, [name, value])
            .catch(async () => { throw Error(`${title}: Page ${name} with ${value}, not ${await page.locator('body').innerText()}`); });
          const showsA = async () => {
            await shows('a', reads);
            // A page before its router shows the escape. The router writes the plain name.
            await page.waitForFunction(want => (location.pathname + location.search + location.hash).replace('%5F', '_') === want, address)
              .catch(async () => { throw Error(`${title}: ${page.url()}, not ${address}`); });
          };
          for (const reload of [false, true]) {
            await open(opens);
            await showsA();
            if (reload) { await page.reload(); await showsA(); }
            await page.getByRole('link', {name: 'Home'}).click();
            await page.getByRole('heading', {name: 'Page home'}).waitFor();
            if (reload) { await page.reload(); await page.getByRole('heading', {name: 'Page home'}).waitFor(); }
            await page.goBack();
            await showsA();
            await page.reload();
            await showsA();
          }
          expect(errors, title).toEqual([]);
        }, {document})));
      expect(results.filter(row => row.reason).map(row => row.reason.message)).toEqual([]);
    } finally {
      await browser.close();
    }
  }, 60000);
});
