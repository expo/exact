// A client shell of 44 routes whose guards read a kept session, or wait for one from a server. The
// document asks for a view that no guard can refuse beside the runtime. Any other view waits until
// the session has asked its guard, so the module of a refused view is never requested. A press on
// an allowed page still counts once if it comes early, and a view that fails to load is tried again.
import assert from 'node:assert/strict';
import {beforeAll, test} from 'bun:test';
import {mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {policyOf, withPublicationHost} from './publication-host.mjs';
import {suiteBrowser} from '../../../tools/browser/launch.mjs';

const names = ['home', 'verify', ...Array.from({length: 42}, (_, i) => 'page' + (i + 2))];
const view = name => `      if top(nav).name == "${name}":
        h1 "${name}" testId="title"
${Array.from({length: 24}, (_, row) => `        text "Screen ${name} row ${row}"`).join('\n')}
`;
const source = (test, read = '') => `type Who = { id: string }
source whoami() -> Who:
  url "https://routes.example/who/me"
routes nav:
  home "/" render=client
  verify "/verify" ?next: string = "" render=client
${names.slice(2).map(name => `  ${name} "/${name}" render=client\n    when ${test} else redirect verify\n`).join('')}component App:
  state session = "" persist
  state count = 0
${read}  action enter:
    session = "in"
    nav = push(nav, "/page3")
  action add:
    count = count + 1
  action visit(url: string):
    nav = push(nav, url)
  view:
    main navigationKey=top(nav).id.toString() navigate=visit:
      button count.toString() press=add testId="add"
      button "Enter" press=enter testId="enter"
      link href="/page2" testId="open":
        text "Open"
${names.map(view).join('')}`;

// `publish` writes the app at a directory beside `work()` and returns where and its regions.
export function guardedShellTests(engines, work, publish) {
  let sites;
  beforeAll(() => {
    const site = (name, text) => {
      const app = join(work(), name + '-app');
      mkdirSync(app);
      writeFileSync(join(app, 'app.contract'), text);
      writeFileSync(join(app, 'app.json'), JSON.stringify({
        app: {id: 'test.' + name, name: 'Guarded'}, web_routes: {client_shell: true},
      }));
      return publish(name, app);
    };
    sites = {
      kept: site('kept', source('session == "in"')),
      asked: site('asked', source('who.id == "me"', '  resource who = whoami() as shape Who else empty()\n')),
    };
  });

  for (const [engine, options] of Object.entries(engines)) {
    // Runs `check` on a page that records the modules it requests by the screens they hold.
    const run = (title, site, check) => test(`${engine} ${title}`, async () => {
      const {out, regions} = sites[site], browser = await suiteBrowser(engine, options);
      const shown = new Map(names.map(name => [regions.templates[name], name]));
      const context = await browser.newContext();
      try {
        await withPublicationHost(out, async origin => {
          const open = async () => {
            const page = await context.newPage(), asked = [], errors = [];
            page.on('pageerror', error => errors.push(error.message));
            page.on('request', request => {
              const {pathname} = new URL(request.url());
              if (pathname.startsWith('/regions/')) asked.push(shown.get(pathname) ?? 'runtime');
            });
            const at = async (name, path = '/' + name) => {
              await page.getByTestId('title').filter({hasText: new RegExp(`^${name}$`)}).waitFor();
              const url = new URL(page.url());
              assert.equal(url.pathname + url.search, path);
            };
            return {page, asked, errors, at, module: name => '**' + regions.templates[name]};
          };
          await check({...await open(), open, origin, out});
        });
      } finally {
        await context.close();
      }
    }, 60000);

    run('fetches the runtime and one view for a page without a guard', 'kept', async ({page, asked, errors, at, origin, out}) => {
      await page.goto(origin + 'verify');
      await at('verify');
      assert.deepEqual(asked.sort(), ['runtime', 'verify']);
      const runtime = sites.kept.regions.continuation;
      for (const file of ['index.html', runtime.slice(1)])
        assert.doesNotMatch(readFileSync(join(out, file), 'utf8'), /Screen (?!home)/, file);
      // A page that the guard allows brings its own view alone.
      asked.length = 0;
      await page.getByTestId('enter').click();
      await at('page3');
      assert.deepEqual(asked, ['page3']);
      await page.reload();
      await at('page3');
      assert.deepEqual(asked, ['page3', 'runtime', 'page3']);
      assert.deepEqual(errors, []);
    });

    run('never requests the view that a guard refuses', 'kept', async ({page, asked, errors, at, origin}) => {
      await page.goto(origin + 'page2#part');
      await at('verify', '/verify?next=%2Fpage2%23part');
      assert.deepEqual(asked, ['runtime', 'verify']);
      await page.goto(origin);
      await at('home', '/');
      asked.length = 0;
      await page.getByTestId('open').click();
      await at('verify', '/verify?next=%2Fpage2');
      assert.deepEqual(asked, ['verify']);
      assert.deepEqual(errors, []);
    });

    run('seeded: a document that asks by its address alone fetches the refused view', 'kept', async ({page, asked, at, origin}) => {
      await page.route('**/page2', async route => {
        const response = await route.fetch(), original = await response.text();
        const body = original.replace(/if\(\[[^\]]*\]\.includes\(d\.row\.name\)\)return\[\];/, '');
        assert.notEqual(body, original);
        await route.fulfill({response, body, headers: {...response.headers(), 'content-security-policy': policyOf(body)}});
      });
      await page.goto(origin + 'page2');
      await at('verify', '/verify?next=%2Fpage2');
      assert.ok(asked.includes('page2'));
    });

    run('keeps presses and tries a failed view again', 'kept', async ({page, asked, at, origin, module}) => {
      await page.goto(origin);
      await page.getByTestId('enter').click();
      await at('page3');
      let tries = 0;
      const held = Promise.withResolvers(), again = Promise.withResolvers();
      await page.route(module('page2'), async route => {
        if (!tries++) return route.abort();
        again.resolve();
        await held.promise;
        await route.fallback();
      });
      asked.length = 0;
      await page.goto(origin + 'page2', {waitUntil: 'commit'});
      await again.promise;
      // The document keeps its first markup, and its script holds the presses.
      assert.equal(await page.getByTestId('title').textContent(), 'home');
      await page.getByTestId('add').click();
      await page.getByTestId('add').click();
      held.resolve();
      await at('page2');
      assert.equal(await page.getByTestId('add').textContent(), '2');
      assert.deepEqual(asked, ['runtime', 'page2', 'page2']);
    });

    run('opens the page that a sign-in elsewhere allows while a view loads', 'kept', async ({page, open, at, origin, module}) => {
      const held = Promise.withResolvers(), asked = Promise.withResolvers();
      await page.route(module('verify'), async route => {
        asked.resolve();
        await held.promise;
        await route.fallback();
      });
      await page.goto(origin + 'page2', {waitUntil: 'commit'});
      await asked.promise;
      const other = await open();
      await other.page.goto(origin);
      await other.at('home', '/');
      await other.page.getByTestId('enter').click();
      await other.at('page3');
      await page.waitForFunction(() => Object.values(localStorage).some(value => value.includes('in')));
      held.resolve();
      await at('page2');
    });

    run('fetches no view while a guard waits for its answer', 'asked', async ({page, asked, errors, at, origin}) => {
      for (const [id, name, path] of [['other', 'verify', '/verify?next=%2Fpage2'], ['me', 'page2', '/page2']]) {
        const answer = Promise.withResolvers(), waits = Promise.withResolvers();
        await page.unrouteAll();
        await page.route('https://routes.example/**', async route => {
          waits.resolve();
          await answer.promise;
          await route.fulfill({json: {id}, headers: {'access-control-allow-origin': '*'}});
        });
        asked.length = 0;
        await page.goto(origin + 'page2');
        await waits.promise;
        await page.getByTestId('title').waitFor({state: 'detached'});
        assert.deepEqual(asked, ['runtime']);
        answer.resolve();
        await at(name, path);
        assert.deepEqual(asked, ['runtime', name]);
      }
      assert.deepEqual(errors, []);
    });
  }
}
