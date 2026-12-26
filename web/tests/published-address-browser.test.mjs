import {expect, test} from 'bun:test';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {prose, publishedPages} from './support/published-pages.mjs';

const {publish, published} = publishedPages();

// Each page is built once for its path, and its address chooses another arm of an `if`.
const arms = declared => `routes nav:
  home "/"
  notfound render=build
component App:
${declared}
  derive section = searchParam(top(nav), "page")
  action next:
    nav = go(nav, "/?page=second")
  view:
    column testId="page":
      if section == "third":
        text "Third"
      elif section == "second":
        row:
          text "Second"
          button "Two" press=next
        text "Sample"
        button "Second action" press=next
      else:
        column:
          row:
            text word
          text "More"
        row:
          button "One" press=next
        text "Footer"
`;
const second = 'Second Two Sample Second action';
const first = 'First More One Footer';
for (const [what, slug, source] of [
  ['the time', 'address-time', arms('  resource time = exactTime()\n  derive word = time.utcOffset < 9999 ? "First" : ""')],
  ['the window', 'address-window', `type Window = {width: number}\n` + arms('  resource window = exactViewport() as shape Window\n  derive word = window.width >= 0 ? "First" : ""')],
]) published(`a page with ${what} opens, reloads and returns as its address says`, slug, source, '/', async page => {
  const shows = text => page.waitForFunction(text => {
    const words = [], walk = document.createTreeWalker(document.querySelector('[data-testid=page]'), NodeFilter.SHOW_TEXT);
    while (walk.nextNode()) words.push(walk.currentNode.data);
    return words.join(' ') === text;
  }, text, {timeout: 5000}).catch(async () => {
    expect(await page.getByTestId('page').innerText()).toBe(text);
  });
  await shows(first);
  await page.goto(new URL('/?page=second', page.url()).href);
  await shows(second);
  await page.reload();
  await shows(second);
  await page.goto(new URL('/?page=third', page.url()).href);
  await shows('Third');
  await page.goBack();
  await shows(second);
  await page.goBack();
  await shows(first);
  await page.goForward();
  await shows(second);
  await page.getByRole('button', {name: 'Second action'}).click();
  expect(new URL(page.url()).search).toBe('?page=second');
});

published('a reloaded page shows the arm that its earlier visits choose', 'address-depth', `routes nav:
  home "/" render=build
  item "/item" render=build
component App:
  resource time = exactTime()
  derive word = time.utcOffset < 9999 ? "Item" : ""
  action open:
    nav = push(nav, "/item?from=home")
  view:
    column testId="page":
      if top(nav).name == "home":
        button "Open" press=open
      elif depth(nav) > 1 && searchParam(top(nav), "from") == "home":
        text "Under home"
        button "More" press=open
      else:
        button "Open" press=open
        text word
`, '/', async page => {
  await page.getByRole('button', {name: 'Open'}).click();
  await page.waitForURL('**/item?from=home');
  await page.getByText('Under home', {exact: true}).waitFor();
  await page.reload();
  await page.getByText('Under home', {exact: true}).waitFor();
  expect(await page.getByTestId('page').innerText()).toBe('Under home\nMore');
});

published("a component's own action opens a route", 'address-relay', `routes nav:
  home "/"
  second "/second"
component App:
  action show:
    nav = go(nav, "/second")
  action follow(url: string):
    nav = go(nav, url)
  view:
    column navigationKey=\`\${top(nav).id}\` navigate=follow:
      if top(nav).name == "home":
        link "Second" href="/second"
        Opener(go=show)
${prose}
      if top(nav).name == "second":
        h1 "Second"
        Opener(go=show)
${prose}
component Opener(go: action()):
  action open:
    go()
  view:
    button "Open" press=open
`, '/', async page => {
  await page.getByRole('button', {name: 'Open'}).click();
  await page.getByRole('heading', {name: 'Second'}).waitFor();
  expect(new URL(page.url()).pathname).toBe('/second');
});

// An app without state gets a smaller script than one with state, and both must treat an address alike.
for (const [kind, name, root, state, button] of [
  ['without state', 'embed-address', 'home', '', ''],
  ['with state', 'embed-address-state', 'tab home', '  state count = 0\n  action add:\n    count = count + 1\n', '      button "Add" press=add\n'],
]) for (const engine of ['chromium', 'firefox']) test(`${engine}: an embedded app ${kind} opens and follows its own address`, async () => {
  const source = `routes nav:
  ${root} "/":
    wide "/wide"
      ?q: string = ""
    item "/item/:id"
component App:
${state}  view:
    column:
      text [top(nav).name, top(nav).url, searchParam(top(nav), "q"), fragment(top(nav)), depth(nav) > 1 ? "deep" : "flat"].join("|") testId="at"
${button}`;
  const home = 'home|/|||flat', wide = 'wide|/wide?q=2|2|own|deep', item = 'item|/item/9|||deep';
  const browser = await suiteBrowser(engine), sites = {};
  for (const [history, around, initialUrl, first, next] of [
    ['memory', '/around?q=1#part', undefined, home, '/around?q=1#part'],
    ['memory', '/', '/wide?q=2#own', wide, '/'],
    ['memory', '/around', '/item/9', item, '/around'],
    ['memory', '/wide?q=2', '/missing', 'UnknownRoute /missing'],
    ['hash', '/around?q=1#part', '/wide?q=2#own', wide, '/around?q=1#/item/9'],
    ['hash', '/around#/wide?q=2#own', '/', wide, '/around#/item/9'],
    ['document', '/wide?q=2#own', '/', wide, '/item/9'],
  ]) {
    const {site} = sites[history] ??= publish(name, source, '--embed', '--history', history);
    const server = Bun.serve({hostname: '127.0.0.1', port: 0, fetch: request => {
      const {pathname} = new URL(request.url);
      return pathname === '/index.js' ? new Response(Bun.file(join(site, 'index.js')))
        : new Response('<!doctype html><div id="host"></div>', {headers: {'content-type': 'text/html'}});
    }});
    const page = await browser.newPage(), what = `${history} ${around} ${initialUrl}`;
    const shows = text => page.waitForFunction(text => document.querySelector('#host').shadowRoot
      .querySelector('[data-testid=at]').textContent === text, text, {timeout: 5000}).catch(async () => {
      expect(await page.getByTestId('at').textContent(), what).toBe(text);
    });
    const address = () => page.url().slice(server.url.origin.length);
    try {
      await page.goto(new URL(around, server.url).href);
      const refused = await page.evaluate(async initialUrl => {
        const {mount} = await import('/index.js'), host = document.querySelector('#host');
        window.view = mount(host, {initialUrl});
        const text = host.shadowRoot.textContent;
        return text.includes('"reason"') && JSON.parse(text.slice(text.indexOf('{"reason"')));
      }, initialUrl);
      if (!next) {
        expect(`${refused.reason} ${refused.detail}`, what).toBe(first);
        continue;
      }
      expect(refused, what).toBe(false);
      await shows(first);
      expect(address(), what).toBe(around);
      expect(await page.evaluate(() => view.url), what).toBe(first.split('|')[1]);
      await page.evaluate(() => view.navigate('/item/9'));
      await shows(item);
      expect(address(), what).toBe(next);
      expect(await page.evaluate(() => view.url), what).toBe('/item/9');
      if (history === 'hash') {
        const type = hash => page.evaluate(hash => new Promise(done => {
          addEventListener('hashchange', () => done(), {once: true});
          location.hash = hash;
        }), hash);
        await type('#/missing');
        await shows(item);
        await type('#/wide?q=2#own');
        await shows(wide);
      }
      // The router of an app with state decides itself which visits add to the history.
      if (history === 'document' && !state) {
        await page.goBack();
        await shows(first);
        expect(address(), what).toBe(around);
      }
    } finally {
      await page.close();
      server.stop(true);
    }
  }
}, 120000);

// An element that is drawn again loses what a person scrolled or selected before the script ran.
published('a page opened as it was built keeps every element', 'address-kept', `routes nav:
  home "/"
  other "/other" render=request
  notfound render=build
component App:
  state total = 0
  action count:
    total = total + 1
  action follow(url: string):
    nav = go(nav, url)
  task timer when true:
    after(300, count)
  view:
    column testId="page" navigationKey=\`\${top(nav).id}\` navigate=follow:
      if top(nav).name == "home":
        link "Other" href="/other"
        Card()
        text fragment(top(nav))
${prose}
      if top(nav).name == "other":
        Card()
        text \`Count \${total} \${searchParam(top(nav), "q")}\`
${prose}
component Card:
  view:
    column height=40 overflow-y="auto":
      text "Card" height=80
`, '/', async page => {
  await page.addInitScript(() => {
    const parsed = new MutationObserver(records => {
      const nodes = records.flatMap(({addedNodes}) => [...addedNodes]);
      for (const node of nodes) node.built = true;
      // The parser has reached the script after the view, which has not run yet.
      if (nodes.some(node => node.localName === 'script' && node.previousElementSibling?.matches('[data-testid=page]'))) parsed.disconnect();
    });
    parsed.observe(document, {childList: true, subtree: true});
  });
  await page.reload();
  await page.getByText('Card', {exact: true}).waitFor();
  expect(await page.getByTestId('page').evaluate(view =>
    [...view.querySelectorAll('*')].filter(node => !node.built).map(node => node.textContent))).toEqual([]);
});
