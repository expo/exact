// What a person does to a field before the page is ready, and what the inspector says of that field.
import {afterAll, beforeAll, expect, test} from 'bun:test';
import {observedBrowser} from './observed-browser.mjs';
import {publications, site} from './sites.mjs';

const app = (state, view) => `source read() -> number[]:
  url "https://rows.example/list/1"
component App:
${state}  resource items = read() as shape number[] else empty()
  view:
    main:
${view}`;
const draft = `      input aria-label="Draft" testId="draft" bind=draft
      if !pending(items):
        text "Ready"
`;
const pages = {
  draft: app('  state draft = ""\n', draft),
  persisted: app('  state show = true persist\n  state draft = ""\n', draft.replace('if ', 'if show && ')),
  focus: app('', `      input aria-label="First" disabled=pending(items) autofocus=true
      input aria-label="Second"
`),
};

let browser, published;
beforeAll(async () => {
  published = publications(pages);
  browser = await observedBrowser(process.env.EXACT_ADOPTION_BROWSER);
}, 120_000);
afterAll(async () => {
  await browser?.close();
  published?.close();
});

async function visit(kind, moment, check) {
  const server = site(published.dirs.get(kind), moment), page = await browser.newPage();
  try { await check(page, server); }
  finally {
    server.close();
    await page.close();
  }
}

test('a branch that a saved state and a read decide keeps an early draft', () =>
  visit('persisted/release', 'script', async (page, server) => {
    const loaded = page.goto(server.url), field = page.getByLabel('Draft');
    await field.fill('written');
    server.release();
    await loaded;
    await page.getByText('Ready').waitFor();
    expect(await field.inputValue()).toBe('written');
  }));

for (const moved of [false, true]) test(moved ? 'a field that an answer enables leaves the focus where the reader put it' :
  'a field that an answer enables takes the focus once', () => visit('focus/release', 'reply', async (page, server) => {
  await page.goto(server.url);
  const first = page.getByLabel('First'), second = page.getByLabel('Second');
  const focused = () => page.evaluate(() => document.activeElement.ariaLabel);
  if (moved) {
    // A browser applies autofocus itself when it draws the page, which a reader sees first.
    await page.evaluate(() => new Promise(done => requestAnimationFrame(() => setTimeout(done))));
    await second.focus();
  }
  server.release();
  await page.waitForFunction(() => !document.querySelector('[aria-label=First]').disabled);
  expect(await focused()).toBe(moved ? 'Second' : 'First');
  if (moved) return;
  // Only the first time that the field becomes enabled counts.
  await first.evaluate(async field => {
    field.blur();
    field.disabled = true;
    await Promise.resolve();
    field.disabled = false;
    await Promise.resolve();
  });
  expect(await focused()).toBeNull();
}));

for (const kind of ['draft', 'persisted']) test(`the inspector finds a field of a cold page (${kind})`, () =>
  visit(kind + '/development', null, async (page, server) => {
    await page.addInitScript(() => { globalThis.exactSessionCold = true; });
    await page.goto(server.url);
    expect(server.counts().resources).toBe(0);
    const found = await page.evaluate(() => document.body.sessionHost.inspect('draft').site.source.start);
    expect(found).toBeGreaterThan(0);
  }));
