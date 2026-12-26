// A client shell of 44 routes whose guards read a kept session, or wait for one from a server. The
// document asks for a view that no guard can refuse beside the runtime. Any other view waits until
// the session has asked its guard, so the module of a refused view is never requested. A press on
// an allowed page still counts once if it comes early, and a view that fails to load is tried again.
// In a shell with tabs a page brings the views that it draws: its own, those under it in a stack,
// and the first page of every tab where all tabs show at once. A page with a document of its own
// starts the same way. If its start differs, because it alone sends a request at once, the document
// names that start as one more module.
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

const tabs = ['home', 'find', 'cart', 'account'];
const screens = [...tabs, 'item', 'order', 'terms', 'about', 'verify'];
const shown = (test, pad) => screens.map(name => `${pad}if ${test} == "${name}":
${pad}  h1 "${name}" testId="title"
${Array.from({length: 24}, (_, row) => `${pad}  text "Screen ${name} row ${row}"`).join('\n')}
`).join('');
const stacks = role => `      for tab in nav.tabs key=tab.name:
        column${role} inert=(tab.name != nav.tab):
          for e in tab.stack key=e.id:
            column inert=(e.id != top(nav).id):
${shown('e.name', '              ')}`;
const tabbed = (view, guard = '') => `routes nav:
  tab home "/" render=client:
    item "/item" render=client
  tab find "/find" render=client
  tab cart "/cart" render=client
  tab account "/account" render=client:
${guard}    order "/account/order" render=client
  terms "/terms" render=client
  about "/about" render=client
  verify "/verify" ?next: string = "" render=client
component App:
  state session = "" persist
  state count = 0
  action enter:
    session = "in"
    nav = select(nav, "account")
  action add:
    count = count + 1
  action pick(name: string):
    nav = select(nav, name)
  action visit(url: string):
    nav = push(nav, url)
  view:
    main navigationKey=top(nav).id.toString() navigate=visit:
      button count.toString() press=add testId="add"
      button "Enter" press=enter testId="enter"
${tabs.map(name => `      button "${name}" press=pick("${name}") testId="tab-${name}"\n`).join('')}      link href="/account/order" testId="open":
        text "Open"
${view}`;

// `publish` writes the app at a directory beside `work()` and returns where and its regions.
export function clientShellTests(engines, work, publish) {
  let sites;
  beforeAll(() => {
    const site = (name, text, options = {}) => {
      const app = join(work(), name + '-app');
      mkdirSync(app);
      writeFileSync(join(app, 'app.contract'), text);
      writeFileSync(join(app, 'app.json'), JSON.stringify({
        app: {id: 'test.' + name, name: 'Guarded'}, web_routes: {client_shell: true}, ...options,
      }));
      return publish(name, app);
    };
    sites = {
      kept: site('kept', source('session == "in"')),
      top: site('top', tabbed(shown('top(nav).name', '      '))),
      panel: site('panel', tabbed(stacks(' role="tabpanel"'))),
      list: site('list', tabbed(stacks(''))),
      members: site('members', tabbed(stacks(' role="tabpanel"'), '    when session == "in" else redirect verify\n')),
      entries: site('entries', source('session == "in"'), {web_entries: ['/verify', '/page3']}),
      apart: site('apart', source('session == "in"',
        '  resource who = whoami() when top(nav).name == "page3" as shape Who else empty()\n'), {web_entries: ['/verify', '/page3']}),
      asked: site('asked', source('who.id == "me"', '  resource who = whoami() as shape Who else empty()\n')),
    };
  });

  for (const [engine, options] of Object.entries(engines)) {
    // Runs `check` on a page that records the modules it requests by the screens they hold.
    const run = (title, site, check) => test(`${engine} ${title}`, async () => {
      const {out, regions} = sites[site], browser = await suiteBrowser(engine, options);
      const holds = new Map(Object.entries(regions.templates).map(([name, url]) => [url, name]));
      const context = await browser.newContext();
      try {
        await withPublicationHost(out, async origin => {
          const open = async () => {
            const page = await context.newPage(), asked = [], errors = [];
            page.on('pageerror', error => errors.push(error.message));
            page.on('request', request => {
              const {pathname} = new URL(request.url());
              if (pathname.startsWith('/regions/')) asked.push(holds.get(pathname) ?? 'runtime');
            });
            const at = async (name, path = '/' + name) => {
              await page.locator('[data-testid=title]:not([inert] *)').filter({hasText: new RegExp(`^${name}$`)}).waitFor();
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

    for (const site of ['top', 'panel']) run(`fetches the view of a tab when it first shows it (${site})`, site, async ({page, asked, errors, at, origin}) => {
      await page.goto(origin + 'find');
      await at('find');
      assert.deepEqual(asked.sort(), ['find', 'runtime']);
      asked.length = 0;
      await page.getByTestId('add').click();
      for (const name of ['cart', 'find', 'cart']) {
        await page.getByTestId('tab-' + name).click();
        await at(name);
      }
      assert.deepEqual(asked, ['cart']);
      await page.goBack();
      await at('find');
      await page.getByTestId('open').click();
      await at('order', '/account/order');
      assert.equal(await page.getByTestId('add').textContent(), '1');
      assert.deepEqual(errors, []);
    });

    run('starts with every view that a list of all tabs draws', 'list', async ({page, asked, errors, at, origin}) => {
      await page.goto(origin + 'verify');
      await at('verify');
      assert.deepEqual(asked.sort(), ['runtime', 'verify', ...tabs].sort());
      await page.goto(origin + 'find');
      await at('find');
      await page.getByTestId('open').click();
      await at('order', '/account/order');
      await page.getByTestId('tab-home').click();
      await at('home', '/');
      // The other tab still has two pages after a reload.
      asked.length = 0;
      await page.reload();
      await at('home', '/');
      await page.locator('[data-testid=title]').filter({hasText: 'order'}).waitFor({state: 'attached'});
      assert.deepEqual(asked.sort(), ['order', 'runtime', ...tabs].sort());
      assert.deepEqual(errors, []);
    });

    run('asks the guard of a tab before the view of any page', 'members', async ({page, asked, errors, at, origin}) => {
      await page.goto(origin + 'find');
      await at('verify', '/verify?next=%2Ffind');
      // The page that the guard names opens above the first page.
      assert.deepEqual(asked.sort(), ['home', 'runtime', 'verify']);
      asked.length = 0;
      await page.getByTestId('enter').click();
      await at('account');
      assert.deepEqual(asked, ['account']);
      await page.reload();
      await at('account');
      assert.deepEqual(asked, ['account', 'runtime', 'account']);
      assert.deepEqual(errors, []);
    });

    for (const [site, first, second] of [['entries', [], []], ['apart', ['$start:0'], ['$start:1']]])
      run(`opens a page with a document of its own (${site})`, site, async ({page, asked, errors, at, origin}) => {
        const reads = [];
        await page.route('https://routes.example/**', route => {
          reads.push(route.request().url());
          return route.fulfill({json: {id: 'me'}, headers: {'access-control-allow-origin': '*'}});
        });
        const modules = async (names, act) => {
          asked.length = 0;
          await act();
          assert.deepEqual(asked.sort(), [...names].sort());
        };
        await modules([...first, 'runtime', 'verify'], async () => {
          await page.goto(origin + 'verify');
          assert.doesNotMatch(await (await fetch(origin + 'verify')).text(), /Screen (?!verify)/);
          await at('verify');
        });
        await modules([...second, 'runtime', 'verify'], async () => {
          await page.goto(origin + 'page3');
          await at('verify', '/verify?next=%2Fpage3');
        });
        reads.length = 0;
        await modules(['page3'], async () => {
          await page.getByTestId('enter').click();
          await at('page3');
        });
        await modules([...second, 'runtime', 'page3'], async () => {
          await page.goto(origin + 'page3');
          await at('page3');
        });
        await modules([...first, 'home', 'runtime'], async () => {
          await page.goto(origin);
          await at('home', '/');
        });
        await page.getByTestId('add').click();
        assert.equal(await page.getByTestId('add').textContent(), '1');
        assert.equal(reads.length, site === 'apart' ? 2 : 0);
        assert.deepEqual(errors, []);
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
