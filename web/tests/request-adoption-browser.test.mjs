// A page rendered for a request, which the browser takes over with its answers (LLP 1153.004 §8).
import assert from 'node:assert/strict';
import {afterAll, beforeAll, test} from 'bun:test';
import {mkdtempSync, readFileSync, realpathSync, rmSync} from 'node:fs';
import {createServer} from 'node:http';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';

const root = resolve(import.meta.dir, '../..'), same = html => html;
const TEXT = 'a</script><!--<script>\u2028b & "c" \\ d', LONG = 'long '.repeat(110000);
let work, api, site, asked = [], name = 'Lamp 7', kind = 'component', served = 'answered', edit = same;
const listen = async handler => {
  const server = createServer(handler);
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  return {server, origin: 'http://127.0.0.1:' + server.address().port};
};

beforeAll(async () => {
  work = realpathSync(mkdtempSync(join(tmpdir(), 'exact-request-adoption-')));
  api = await listen((request, response) => {
    asked.push(request.url);
    const [, , what, id] = request.url.split('/');
    const value = {product: {name: id > 2 ? name : id, price: 40}, stock: {left: 3}, access: {open: true}}[what];
    response.writeHead(200, {'content-type': 'application/json', 'access-control-allow-origin': '*'}).end(JSON.stringify(value));
  });
  const env = {...process.env, EXACT_REQUEST_ADOPTION_OUT: work, EXACT_REQUEST_ADOPTION_ORIGIN: api.origin};
  const build = Bun.spawnSync(['cargo', 'test', '--locked', '-q', '-p', 'exact-static-web', '--test', 'request_adoption'], {cwd: root, env, stdout: 'pipe', stderr: 'pipe'});
  assert.equal(build.exitCode, 0, build.stdout.toString() + build.stderr.toString());
  site = await listen(({url}, response) => {
    const {pathname} = new URL(url, 'http://site');
    if (pathname.startsWith('/regions/')) return void response.writeHead(200, {'content-type': 'text/javascript'}).end(edit(readFileSync(join(work, kind, pathname), 'utf8')));
    const file = pathname === '/' ? kind + '/index.html' : pathname.startsWith('/products/') && kind + '-' + served + '.html';
    if (!file) return void response.writeHead(404).end();
    response.writeHead(200, {'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store'}).end(edit(readFileSync(join(work, file), 'utf8')));
  });
}, 600000);
afterAll(() => {
  api?.server.close();
  site?.server.close();
  if (work) rmSync(work, {recursive: true, force: true});
});

async function visit(check, {session = 'component', page: document = 'answered', seed = same, address = '/products/7'} = {}) {
  const context = await (await suiteBrowser('chromium')).newContext();
  [kind, served, edit, asked, name] = [session, document, seed, [], 'Lamp 7'];
  try {
    const page = await context.newPage(), errors = [];
    page.on('pageerror', error => errors.push(String(error)));
    // The parser has made the heading, and no script of the page has run.
    await page.addInitScript(() => new MutationObserver((_, observer) => {
      const heading = document.querySelector('h1');
      if (heading) { observer.disconnect(); window.first = {heading, text: heading.textContent}; }
    }).observe(document, {childList: true, subtree: true}));
    const reads = (id, text) => page.waitForFunction(([id, text]) =>
      document.querySelector(`[data-testid="${id}"]`)?.textContent === text, [id, text], {timeout: 5000});
    await page.goto(site.origin + address, {waitUntil: 'networkidle'});
    await check(page, reads);
    assert.deepEqual(errors, []);
  } finally {
    await context.close();
  }
}

async function opens(page, reads) {
  assert.deepEqual(asked, [], 'the browser asks for nothing it was sent');
  await reads('name', 'Lamp 7');
  await reads('left', '3 left');
  assert.equal(await page.evaluate(() => window.first.text), 'Lamp 7', 'the document shows the answer');
  assert.ok(await page.evaluate(() => window.first.heading === document.querySelector('h1')), 'the page keeps its nodes');
  await page.locator('[data-testid="save"]').click();
  await reads('save', 'Saved');
  assert.equal(await page.locator('[data-exact-answers]').count(), 0);
  assert.deepEqual(asked, []);
  assert.ok(await page.evaluate(() => window.first.heading === document.querySelector('h1')), 'the page keeps its nodes');
}

const again = ['/api/product/7', '/api/stock/7'];
for (const [session, asks] of Object.entries({component: again, root: again, lazy: again, guarded: ['/api/product/1', '/api/product/2', ...again]})) {
  test(session + ': a press works on the page that arrived, and a link leads away and back', () => visit(async (page, reads) => {
    await opens(page, reads);
    await page.locator('[data-testid="back"]').click();
    await page.waitForFunction(() => location.pathname === '/');
    name = 'Lamp 8';
    await page.locator('[data-testid="open"]').click();
    await reads('name', 'Lamp 8');
    await reads('left', '3 left');
    assert.deepEqual(asked.toSorted(), asks, 'a later visit asks for itself');
  }, {session}), 30000);
}

test('a guard, a keyed family and `current` start from the answers', () => visit(async (page, reads) => {
  await opens(page, reads);
  await reads('more-2', '2');
  await reads('current', 'current');
}, {session: 'guarded'}), 30000);

test('a refresh asks once, for its own resource', () => visit(async (page, reads) => {
  name = 'Lamp 7b';
  await page.locator('[data-testid="again"]').click();
  await reads('name', 'Lamp 7b');
  assert.deepEqual(asked, ['/api/product/7']);
}), 30000);

test('an answer arrives unchanged', () => visit(async page => {
  assert.deepEqual(asked, []);
  assert.equal(await page.locator('h1').evaluate(node => node.textContent), TEXT);
}, {page: 'text'}), 30000);

for (const session of ['component', 'lazy']) test('the browser asks for an answer that is too long to send twice: ' + session, () => {
  return visit(async (page, reads) => {
    await reads('left', '3 left');
    assert.deepEqual(asked, ['/api/product/7']);
    assert.equal(await page.evaluate(() => window.first.text), '');
    await reads('name', 'Lamp 7');
  }, {page: 'long', session});
}, 30000);

test('a failed answer stays failed until a refresh', () => visit(async (page, reads) => {
  assert.deepEqual(asked, []);
  await reads('left', 'Ask in the shop');
  await page.locator('[data-testid="save"]').click();
  await reads('save', 'Saved');
  await reads('left', 'Ask in the shop');
  assert.deepEqual(asked, []);
}, {page: 'failed'}), 30000);

const stale = html => html.replace(/ data-exact-plan="\w+"/, ' data-exact-plan="0"');
for (const [what, seed, address, session] of [
  ['another plan', stale],
  ['another plan in a lazy script', stale, undefined, 'lazy'],
  ['another address', same, '/products/8'],
  ['another address in a lazy script', same, '/products/8', 'lazy'],
]) {
  test('a page with the answers of ' + what + ' starts as a client page', () => visit(async (page, reads) => {
    name = 'Lamp 9';
    await page.reload({waitUntil: 'networkidle'});
    await reads('name', 'Lamp 9');
    assert.deepEqual(asked.length, 4);
    await page.locator('[data-testid="save"]').click();
    await reads('save', 'Saved');
  }, {seed, address, session}), 30000);
}

const patched = (from, to) => html => {
  assert.ok(html.includes(from), 'the seed finds its text');
  return html.replace(from, to);
};
for (const [what, seed, why] of [
  ['the answers left out', html => html.replace(/<script type="application\/json" data-exact-answers[^]*?<\/script>/, ''), /asks for nothing/],
  ['a view mounted anew', patched('readAnswers();', 'readAnswers();r.replaceChildren(...[...r.children].map(n=>n.cloneNode(true)));'), /keeps its nodes/],
]) {
  test('the seed "' + what + '" is refused', () => visit(async (page, reads) => {
    await assert.rejects(opens(page, reads), why);
    if (why.source.includes('nothing')) assert.equal(asked.length, 2);
  }, {seed}), 30000);
}
