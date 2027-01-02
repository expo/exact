// `exact dev web` takes a save into the open page (LLP 1243.001 D7): the document stays, and so do
// the state, the focus, the selection and the scroll position. A save that the page cannot take
// reloads it, and the terminal says why.
import assert from 'node:assert/strict';
import {afterAll, beforeAll, test} from 'bun:test';
import {spawn} from 'node:child_process';
import {mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webPublisher} from './support/browser.mjs';

const exact = webPublisher(process.env.EXACT_BIN);
const engines = ['chromium', 'firefox', 'webkit'];
let work;
beforeAll(() => { work = mkdtempSync(join(tmpdir(), 'exact-dev-page-')); });
afterAll(() => rmSync(work, {recursive: true, force: true}));

const swap = (text, from, to) => {
  assert.equal(text.split(from).length, 2, from);
  return text.replace(from, () => to);
};

// Serves `files`, opens the page and runs `check` with it. `save` edits one file.
async function dev(engine, files, check, {path = '/', manifest = {}, flags = [], init} = {}) {
  const app = mkdtempSync(join(work, 'app-'));
  const write = (name, text) => {
    mkdirSync(dirname(join(app, name)), {recursive: true});
    writeFileSync(join(app, name), files[name] = text);
  };
  files = {'app.json': JSON.stringify({app: {name: 'Page', id: 'test.dev.page'}, ...manifest}), ...files};
  for (const [name, text] of Object.entries(files)) write(name, text);
  const server = spawn(exact, ['dev', 'web', '--port', '0', '--no-interactive', ...flags], {cwd: app, stdio: ['ignore', 'pipe', 'pipe']});
  let log = '';
  const browser = await suiteBrowser(engine);
  const context = await browser.newContext();
  try {
    const origin = await new Promise((done, failed) => {
      const read = chunk => {
        log += chunk;
        const url = log.match(/http:\/\/127\.0\.0\.1:\d+/)?.[0];
        if (url) done(url);
      };
      server.stdout.on('data', read);
      server.stderr.on('data', read);
      server.on('exit', () => failed(Error(log)));
    });
    if (init) await context.addInitScript(init);
    const page = await context.newPage();
    page.setDefaultTimeout(8_000);
    const seen = {loads: 0, errors: []};
    page.on('pageerror', error => seen.errors.push(error.message));
    page.on('request', request => { if (request.isNavigationRequest() && request.frame() === page.mainFrame()) seen.loads++; });
    await page.goto(origin + path);
    const began = await page.evaluate(() => performance.timeOrigin);
    await check({
      page, seen, log: () => log,
      save: (name, ...edits) => write(name, edits.reduce((text, [from, to]) => swap(text, from, to), files[name])),
      text: value => page.getByText(value, {exact: true}).first().waitFor(),
      async stays() {
        assert.equal(await page.evaluate(() => performance.timeOrigin), began, log);
        assert.equal(seen.loads, 1);
        assert.deepEqual(seen.errors, []);
      },
    });
  } finally {
    await context.close();
    await new Promise(done => { server.on('exit', done); server.kill('SIGTERM'); });
  }
}

const counter = {
  'app.json': JSON.stringify({app: {name: 'Counter', id: 'dev.example.counter'}, modules: ['app-sources']}),
  'app.contract': `component App:
  state count = 0
  resource label = title() as shape string
  action add:
    count = count + 1
  view:
    column:
      button \`Count \${count}\` press=add
      text "Before"
      text label
`,
  'app.ts': 'export async function title(): Promise<string> { return "One" }\n',
};

for (const engine of engines) test(`${engine} keeps the count through an edit of the view and of app.ts`, () =>
  dev(engine, counter, async ({page, save, text, stays}) => {
    await text('One');
    await page.getByText('Count 0').click();
    await text('Count 1');
    save('app.contract', ['"Before"', '"After"']);
    await text('After');
    await text('Count 1');
    await text('One');
    await stays();
    await page.getByText('Count 1').click();
    await text('Count 2');
    save('app.ts', ['"One"', '"Two"']);
    await text('Two');
    await text('Count 2');
    await page.getByText('Count 2').click();
    await text('Count 3');
    await stays();
  }), 60_000);

const gallery = {
  'app.json': JSON.stringify({
    app: {name: 'Gallery', id: 'test.gallery.preview'}, modules: ['app-sources'],
    web_previews: {paths: 'https://frames.invalid'}, web_routes: {client_shell: true},
  }),
  'app.contract': `routes nav:
  gallery "/" Gallery
  story "/story" Story

component App:
  view:
    main:
      outlet

component Gallery:
  view:
    iframe src="/story" title="Preview" sandbox="allow-scripts allow-same-origin" width=360 height=240

component Story:
  state n = 0
  action add:
    n = n + 1
  state draft = ""
  resource label = title() as shape string else empty()
  view:
    column:
      text "Before"
      text label
      button \`Count \${n}\` press=add testId="count"
      input bind=draft testId="draft" aria-label="Draft"
`,
  'app.ts': counter['app.ts'],
};

// The browser must still enforce the document's script policy after the new build starts.
async function refusesInline(input) {
  assert.equal(await input.evaluate(() => new Promise(resolve => {
    document.addEventListener('securitypolicyviolation', event => resolve(event.blockedURI), {once: true});
    const script = document.createElement('script');
    script.text = 'window.unpublished = true';
    document.head.append(script);
    if (window.unpublished) resolve('ran');
    script.remove();
  })), 'inline');
}

for (const engine of engines) for (const framed of [false, true]) {
  const where = framed ? 'in the preview frame' : 'on the editor origin';
  test(`${engine} keeps a gallery story open ${where}`, () => {
    const files = {...gallery};
    if (framed) files['app.contract'] = files['app.contract']
      .replace('  state draft', '  action change(value: string):\n    draft = value\n  state draft')
      .replace('bind=draft', 'value=draft input=change');
    return dev(engine, files, async ({page, save, stays, log}) => {
      const story = framed ? page.frameLocator('iframe') : page;
      const input = story.getByTestId('draft');
      await story.getByText('One').waitFor();
      const began = await input.evaluate(() => performance.timeOrigin);
      if (framed) {
        assert.notEqual(await input.evaluate(() => location.origin), new URL(page.url()).origin);
        assert.equal(await page.locator('iframe').getAttribute('sandbox'), 'allow-scripts allow-same-origin');
      }
      await story.getByText('Count 0').click();
      await story.getByText('Count 1').waitFor();
      await input.fill('unsaved');
      await input.evaluate(node => node.setSelectionRange(1, 4, 'backward'));
      for (const [file, from, to] of [['app.ts', 'One', 'Two'], ['app.contract', 'Before', 'After']]) {
        save(file, [from, to]);
        await story.getByText(to, {exact: true}).waitFor();
        await stays();
        assert.deepEqual(await input.evaluate(node => [
          performance.timeOrigin, node === document.activeElement, node.value,
          node.selectionStart, node.selectionEnd, node.selectionDirection,
        ]), [began, true, 'unsaved', 1, 4, 'backward'], log());
        assert.equal(await story.getByTestId('count').textContent(), 'Count 1');
        await refusesInline(input);
      }
      await page.keyboard.type('X');
      assert.equal(await input.inputValue(), 'uXved');
    }, {path: framed ? '/' : '/story'});
  }, 60_000);
}

for (const engine of engines) test(`${engine} gallery hears what a preview sends while a save is taken`, () => {
  const files = {...gallery, 'app.contract': gallery['app.contract'].replace('component Gallery:\n  view:\n    iframe', `component Gallery:
  state heard = ""
  action loaded:
    heard = heard + "load "
  action hear(value: string):
    heard = heard + value + " "
  view:
    column:
      text "Top"
      text heard testId="heard"
      iframe`).replace('height=240', 'height=240 load=loaded message=hear')};
  return dev(engine, files, async ({page, save, text, stays}) => {
    const heard = value => page.waitForFunction(value => document.querySelector('[data-testid=heard]').textContent === value, value);
    await page.frameLocator('iframe').getByText('One').waitFor();
    await heard('load ');
    // The new boot is in the body, but its modules have not answered.
    await page.evaluate(() => {
      let count = 0;
      new MutationObserver(records => {
        if (!records.some(({addedNodes}) => [...addedNodes].some(node => node.localName === 'script'))) return;
        document.querySelector('exact-preview').dispatchEvent(new Event('load'));
        previewPort.onmessage(new MessageEvent('message', {data: `sent${++count}`}));
      }).observe(document.body, {childList: true});
    });
    save('app.contract', ['"Top"', '"Middle"']);
    await text('Middle');
    await heard('load load sent1 ');
    save('app.contract', ['"Middle"', '"Bottom"']);
    await text('Bottom');
    await heard('load load sent1 load sent2 ');
    await stays();
  }, {init: () => {
    const Channel = MessageChannel;
    window.MessageChannel = function() {
      const channel = new Channel();
      window.previewPort = channel.port1;
      return channel;
    };
  }});
}, 60_000);

test('a gallery that cannot verify a save reloads and says so', () =>
  dev('chromium', gallery, async ({page, save, seen, log, text}) => {
    await text('One');
    // A page on a LAN address over HTTP has no Web Crypto.
    await page.evaluate(() => Object.defineProperty(crypto, 'subtle', {value: undefined}));
    save('app.ts', ['"One"', '"Two"']);
    await text('Two');
    assert.equal(seen.loads, 2);
    assert.match(log(), /an open page reloads, because the browser could not verify the saved scripts/);
  }, {path: '/story'}), 60_000);

test('a different preview origin reloads the gallery with the new policy', () =>
  dev('chromium', gallery, async ({page, save, seen, log, text}) => {
    await text('One');
    const loaded = page.waitForEvent('framenavigated', frame => frame === page.mainFrame());
    save('app.json', ['frames.invalid', 'stories.invalid']);
    await loaded;
    await text('One');
    assert.equal(seen.loads, 2);
    assert.match(log(), /an open page reloads, because its security policy changed/);
  }, {path: '/story'}), 60_000);

// Change only the update response. The subsequent navigation gets the original publication.
for (const engine of engines) for (const framed of [false, true]) {
  const where = framed ? 'in the frame' : 'on the editor origin';
  test(`${engine} refuses unpublished gallery scripts ${where}`, () =>
    dev(engine, gallery, async ({page, save, log}) => {
      const story = framed ? page.frameLocator('iframe') : page;
      const input = story.getByTestId('draft');
      const text = value => story.getByText(value, {exact: true}).waitFor();
      await text('One');
      const origin = await input.evaluate(() => location.origin);
      const script = 'sessionStorage.setItem("unpublished","ran")';
      for (const [path, edit, file, from, to] of [
        ['/story', body => body.replace('</body>', `<script>${script}</script></body>`), 'app.ts', 'One', 'Two'],
        ['/story', body => swap(body, '{"imports":', '{ "imports":'), 'app.contract', 'Before', 'Middle'],
        ['/regions/*.js', body => body + '\n' + script, 'app.contract', 'Middle', 'After'],
      ]) {
        const before = await input.evaluate(() => performance.timeOrigin);
        await page.route(origin + path, async route => {
          const response = await route.fetch();
          const headers = {...response.headers(), 'cache-control': 'no-store'};
          delete headers.etag;
          await route.fulfill({response, headers, body: edit(await response.text())});
        }, {times: 1});
        const reload = page.waitForRequest(origin + '/__exact_dev/reload?integrity');
        save(file, [from, to]);
        await reload;
        await text(to);
        assert.notEqual(await input.evaluate(() => performance.timeOrigin), before, log());
        assert.equal(await input.evaluate(() => sessionStorage.getItem('unpublished')), null);
      }
    }, {path: framed ? '/' : '/story'}), 60_000);
}

const desk = `component App:
  state items = ["a", "b", "c"]
  state shown = true
  state note = ""
  state limit = 3
  action type(value: string):
    note = value
  action flip:
    shown = !shown
  action ask:
    showModal("ask")
  view:
    column:
      text "Desk"
      button "Flip" press=flip
      button "Ask" press=ask
      dialog id="ask" aria-label="Ask":
        text "Sure?"
      input aria-label="Note" value=note input=type
      input aria-label="Loose"
      text \`Limit \${limit}\`
      Counter(title="First")
      for item in items key=item:
        Counter(title=item)
      if shown:
        Counter(title="Last")
      scroll testId="long" height=100:
        for n in range(50) key=n:
          text \`Row \${n}\` height=20
      box height=2000
component Counter(title: string):
  state taps = 0
  action tap:
    taps = taps + 1
  view:
    button \`\${title} \${taps}\` press=tap
`;

for (const engine of engines) test(`${engine} keeps what each component, row and field holds when elements are added and removed`, () =>
  dev(engine, {'app.contract': desk}, async ({page, save, text, stays}) => {
    const press = async (name, times) => { for (let i = 0; i < times; i++) await page.getByText(new RegExp(`^${name} \\d+$`)).click(); };
    await press('First', 1);
    await press('b', 2);
    await press('Last', 3);
    await page.getByLabel('Loose').fill('kept by the browser');
    await page.getByLabel('Note').fill('abcdef');
    await page.getByLabel('Note').evaluate(node => node.setSelectionRange(2, 4, 'backward'));
    await page.getByTestId('long').evaluate(node => { node.scrollTop = 300; });
    await page.evaluate(() => scrollTo(0, 120));

    // New elements, a new loop and a new call before the old ones move every number of the plan.
    save('app.contract', ['      text "Desk"\n', `      text "Office"
      row:
        for other in items key=other:
          text \`Tag \${other}\`
      Badge()
`], ['component Counter(', 'component Badge():\n  state on = false\n  view:\n    text `Badge ${on}`\ncomponent Counter(']);
    await text('Office');
    for (const label of ['First 1', 'a 0', 'b 2', 'c 0', 'Last 3', 'Badge false']) await text(label);
    assert.equal(await page.getByLabel('Loose').inputValue(), 'kept by the browser');
    assert.equal(await page.getByLabel('Note').inputValue(), 'abcdef');
    assert.deepEqual(await page.evaluate(() => {
      const at = document.activeElement;
      return [at.getAttribute('aria-label'), at.selectionStart, at.selectionEnd, at.selectionDirection];
    }), ['Note', 2, 4, 'backward']);
    await page.waitForFunction(() => scrollY === 120 && document.querySelector('[data-testid=long]').scrollTop === 300);
    await page.keyboard.type('X');
    assert.equal(await page.getByLabel('Note').inputValue(), 'abXef');

    // A state that the person has not changed takes its new start. One with another type starts over.
    save('app.contract', ['state limit = 3', 'state limit = 5']);
    await text('Limit 5');
    await text('b 2');
    save('app.contract', ['state taps = 0', 'state taps = "0"'], ['taps = taps + 1', 'taps = taps + "1"']);
    await text('b 0');
    assert.equal(await page.getByLabel('Note').inputValue(), 'abXef');

    // A hidden instance starts afresh, and an open dialog stays open.
    await page.getByText('Flip').click();
    await page.getByText('Ask', {exact: true}).click();
    save('app.contract', ['"Sure?"', '"Really?"']);
    await text('Really?');
    assert.ok(await page.getByRole('dialog').evaluate(node => node.matches(':modal')));
    await stays();
  }), 60_000);

const answers = {
  'app.json': JSON.stringify({app: {name: 'Answers', id: 'dev.example.answers'}, modules: ['app-sources']}),
  'app.contract': `component App:
  state asked = 0
  state ids = ["a", "b"]
  resource label = title() as shape string
  resource rows = row(id) for id in ids as shape string
  action again:
    asked = asked + 1
    refresh label
  view:
    column:
      button \`Asked \${asked}\` press=again
      text label
      for row, i in rows key=i:
        text row
`,
  'app.ts': `async function held(value: string): Promise<string> {
  const page = globalThis as unknown as {hold?: Promise<void>}
  if (page.hold) await page.hold
  return value
}
export const title = (): Promise<string> => held("One")
export const row = (id: string): Promise<string> => held("Row " + id)
`,
};

for (const engine of engines) test(`${engine} shows the last answers until the new build has its own, and drops the late one of an edited function`, () =>
  dev(engine, answers, async ({page, save, text, stays}) => {
    await text('One');
    await text('Row b');
    await page.evaluate(() => { globalThis.hold = new Promise(done => { globalThis.answer = done; }); });
    await page.getByText('Asked 0').click();
    save('app.contract', ['`Asked ', '`Requested ']);
    await text('Requested 1');
    for (const label of ['One', 'Row a', 'Row b']) await text(label);
    save('app.ts', ['held("One")', 'Promise.resolve("Two")'], ['held("Row "', 'Promise.resolve("Line "']);
    await text('Two');
    await text('Line b');
    await page.evaluate(async () => { answer(); await new Promise(done => setTimeout(done, 100)); });
    for (const label of ['Two', 'Line a', 'Line b', 'Requested 1']) await text(label);
    assert.equal(await page.getByText(/^(One|Row )/).count(), 0);
    await stays();
  }), 60_000);

const routes = `routes nav:
  home "/" Home
  item "/item/:id" Item
component App:
  state total = 0
  action go(url: string):
    nav = push(nav, url)
  action add:
    total = total + 1
  view:
    main navigationKey=\`\${top(nav).id}\` navigate=go:
      text \`Total \${total}\`
      button "Add" press=add
      outlet
component Home:
  view:
    column:
      text "Home"
      a "Item 7" href="/item/7"
component Item(id: string):
  state likes = 0
  action like:
    likes = likes + 1
  view:
    column:
      text \`Item \${id}\`
      button \`Likes \${likes}\` press=like
`;

for (const engine of engines) test(`${engine} stays on the screen that it shows, with the state of the screen`, () =>
  dev(engine, {'app.contract': routes}, async ({page, save, text, stays}) => {
    await page.getByText('Add', {exact: true}).click();
    await page.getByText('Item 7').click();
    await page.getByText('Likes 0').click();
    await text('Likes 1');
    save('app.contract', ['`Item ${id}`', '`Article ${id}`']);
    await text('Article 7');
    await text('Likes 1');
    await text('Total 1');
    assert.match(page.url(), /\/item\/7$/);
    // One press makes one move, and Back leaves the screen once.
    await page.goBack();
    await text('Home');
    await text('Total 1');
    await page.getByText('Item 7').click();
    await text('Article 7');
    await text('Likes 0');
    await stays();
  }), 60_000);

for (const engine of engines) test(`${engine} ends the timers of a replaced module, and keeps those of a debugger`, () =>
  dev(engine, {
    ...counter,
    'app.ts': `export async function title(): Promise<string> {
  const page = globalThis as unknown as {beats: number}
  setInterval(() => { page.beats++ }, 10)
  return "One"
}
`,
  }, async ({page, save, text, stays}) => {
    await text('One');
    await page.evaluate(() => {
      globalThis.frames = globalThis.beats = 0;
      const count = () => { globalThis.frames++; requestAnimationFrame(count); };
      count();
    });
    await page.waitForFunction(() => globalThis.beats > 2);
    save('app.ts', ['  setInterval(() => { page.beats++ }, 10)\n  return "One"', '  page.beats = 0\n  return "Two"']);
    await text('Two');
    const before = await page.evaluate(() => globalThis.frames);
    await page.waitForFunction(before => globalThis.frames > before + 20, before);
    assert.equal(await page.evaluate(() => globalThis.beats), 0);
    await stays();
  }), 60_000);

const feed = {
  'app.json': counter['app.json'],
  'app.contract': `type Page = { label: string, token: string? }
component App:
  state presses = 0
  resource feed = batch(cursor)
    pages cursor: string
    next page => page.token
    limit 3
    as shape Page
  action advance:
    presses = presses + 1
    more feed
  view:
    column:
      text "Before"
      text feed.map(p => p.label).join(",")
      button \`More \${presses} \${hasMore(feed)}\` press=advance
`,
  'app.ts': `export async function batch(cursor: string | null): Promise<{label: string, token: string | null}> {
  const page = globalThis as unknown as {hold?: Promise<void>}
  if (page.hold) await page.hold
  return { label: cursor ?? "first", token: cursor ? null : "second" }
}
`,
};

for (const engine of engines) test(`${engine} shows the loaded pages until the new build has its first page`, () =>
  dev(engine, feed, async ({page, save, text, stays}) => {
    await text('first');
    await page.getByText('More 0 true').click();
    await text('first,second');
    await text('More 1 false');
    await page.evaluate(() => { globalThis.hold = new Promise(done => { globalThis.answer = done; }); });
    save('app.contract', ['"Before"', '"After"']);
    await text('After');
    await text('first,second');
    await page.evaluate(() => { answer(); });
    await text('More 1 true');
    await text('first');
    await page.getByText('More 1 true').click();
    await text('first,second');
    save('app.ts', ['cursor ?? "first"', 'cursor ?? "start"']);
    await text('start');
    await text('More 2 true');
    await stays();
  }), 60_000);

const timed = `routes nav:
  home "/" Home
  item "/item/:id" Item
component App:
  state more = false
  action show:
    more = true
  action go(url: string):
    nav = push(nav, url)
  view:
    main navigationKey=\`\${top(nav).id}\` navigate=go:
      text "Before"
      button "More" press=show
      Timer(title="a")
      Timer(title="b")
      if more:
        Timer(title="c")
      outlet
component Home:
  view:
    a "Item 7" href="/item/7"
component Item(id: string):
  state likes = 0
  state age = 0
  action like:
    likes = likes + 1
  action grow:
    age = age + 1
  task own mount:
    every(20, grow)
  view:
    column:
      button \`Likes \${likes}\` press=like
      text \`\${age}\` testId="screen beats"
      Timer(title=\`item \${id}\`)
component Timer(title: string):
  state taps = 0
  state beats = 0
  action tap:
    taps = taps + 1
  action beat:
    beats = beats + 1
  task pulse mount:
    every(20, beat)
  view:
    row:
      button \`\${title} taps \${taps}\` press=tap
      text \`\${beats}\` testId=\`\${title} beats\`
`;
// The same components in an app without routes.
const timedPlain = `component App:
  state more = false
  action show:
    more = true
  view:
    column:
      text "Before"
      button "More" press=show
      Timer(title="a")
      Timer(title="b")
      if more:
        Timer(title="c")
      for id in [7, 8] key=id:
        Timer(title=\`item \${id}\`)
${timed.slice(timed.indexOf('component Timer('))}`;

for (const engine of engines) for (const [kind, source] of [['with routes', timed], ['without routes', timedPlain]])
  test(`${engine} goes on with the timers of each component in an app ${kind}`, () =>
    dev(engine, {'app.contract': source}, async ({page, save, text, stays}) => {
      const beats = async title => +await page.getByTestId(`${title} beats`).textContent();
      const goesOn = async title => {
        const last = await beats(title);
        await page.waitForFunction(([id, last]) => +document.querySelector(`[data-testid="${id}"]`).textContent > last + 2, [`${title} beats`, last]);
        return last;
      };
      if (source === timed) {
        await page.getByText('Item 7').click();
        await page.getByText('Likes 0').click();
      }
      await page.getByText('More').click();
      for (const title of ['a', 'c', 'item 7']) await page.getByText(`${title} taps 0`).click();
      await goesOn('item 7');
      const last = await goesOn('b');
      save('app.contract', ['"Before"', '"After"']);
      await text('After');
      for (const label of ['a taps 1', 'b taps 0', 'c taps 1', 'item 7 taps 1']) await text(label);
      if (source === timed) await text('Likes 1');
      assert.ok(await beats('b') >= last);
      for (const title of ['a', 'b', 'c', 'item 7', ...source === timed ? ['screen'] : []]) await goesOn(title);
      await stays();
    }), 60_000);

const starts = `component App:
  resource label = title() as shape string
  state early = limit * 2
  state limit = 3
  state moved = limit * 3
  action move:
    moved = moved + 1
  view:
    column:
      text "Before"
      text label
      text \`Early \${early}\`
      button \`Moved \${moved}\` press=move
      Counter(title="First", start=3)
      Counter(title="Second", start=3)
      for n in [10, 20] key=n:
        Counter(title="Row", start=n)
component Counter(title: string, start: number):
  state count = start
  state pick: number? = some(start)
  action add:
    count = count + 1
  action clear:
    pick = none
  view:
    row:
      button \`\${title} \${count}\` press=add
      button \`\${title} pick \${match pick { case some(n) => n, case none => 0 }}\` press=clear
`;

for (const engine of engines) test(`${engine} starts an unchanged state from its edited initial value`, () =>
  dev(engine, {...counter, 'app.contract': starts}, async ({page, save, text, stays}) => {
    await text('One');
    await text('Early 6');
    await page.getByText('Moved 9').click();
    await page.getByText('First 3').click();
    await page.getByText('First pick 3').click();
    await page.getByText('Row 10').click();
    save('app.contract', ['"Before"', '"After"']);
    await text('After');
    const changed = ['Moved 10', 'First 4', 'First pick 0', 'Row 11'];
    for (const label of [...changed, 'Early 6', 'Second 3', 'Second pick 3', 'Row 20']) await text(label);
    // An edit of the argument, and then of the initial value itself.
    save('app.contract', ['"Second", start=3', '"Second", start=5'], ['"First", start=3', '"First", start=5'], ['"After"', '"Argument"']);
    await text('Argument');
    for (const label of [...changed, 'Second 5', 'Second pick 5', 'Row 20']) await text(label);
    save('app.contract', ['state count = start', 'state count = start + 100'], ['limit * 2', 'limit * 4'], ['limit * 3', 'limit * 5'], ['"Argument"', '"Initial"']);
    await text('Initial');
    for (const label of [...changed, 'Early 12', 'Second 105', 'Second pick 5', 'Row 120']) await text(label);
    await stays();
  }), 60_000);

const screens = `routes nav:
  home "/" Home
  item "/item/:id" Item
component App:
  action go(url: string):
    nav = push(nav, url)
  view:
    main navigationKey=\`\${top(nav).id}\` navigate=go:
      text "Before"
      outlet
component Home:
  view:
    column:
      a "Item 7" href="/item/7"
component Item(id: string):
  state draft = \`Note \${id}\`
  state other = \`Other \${id}\`
  state fixed = 1
  action type(value: string):
    draft = value
  view:
    column:
      input aria-label="Draft" value=draft input=type
      text other
      text \`Fixed \${fixed}\`
`;

for (const engine of engines) test(`${engine} starts an unchanged state of a screen from its edited initial value`, () =>
  dev(engine, {'app.contract': screens}, async ({page, save, text, stays}) => {
    await page.getByText('Item 7').click();
    await text('Other 7');
    await page.getByLabel('Draft').fill('typed');
    save('app.contract', ['"Before"', '"After"']);
    await text('After');
    await text('Other 7');
    assert.equal(await page.getByLabel('Draft').inputValue(), 'typed');
    save('app.contract', ['`Other ${id}`', '`Another ${id}`'], ['fixed = 1', 'fixed = 2'], ['"After"', '"Initial"']);
    await text('Initial');
    assert.equal(await page.getByLabel('Draft').inputValue(), 'typed');
    await text('Another 7');
    await text('Fixed 2');
    await stays();
  }), 60_000);

const beacon = {
  'app.json': JSON.stringify({app: {name: 'Beacon', id: 'dev.example.beacon'}, packages: ['local/beacon']}),
  'app.contract': `use name from "local/beacon"
component App:
  resource label = name() as shape string
  view:
    column:
      text "Before"
      text label
`,
  'modules/beacon/module.contract': 'module:\n  read name() -> string\n',
  'modules/beacon/web/index.mjs': `const beats = window.beats ??= {One: 0, Two: 0};
setInterval(() => { beats.One++; }, 10);
export const name = async () => "One";
`,
};

for (const engine of engines) test(`${engine} ends what a package of the app started once the package is edited`, () =>
  dev(engine, beacon, async ({page, save, text, stays}) => {
    await text('One');
    const beats = name => page.evaluate(name => window.beats[name], name);
    const goesOn = async name => page.waitForFunction(([name, last]) => window.beats[name] > last + 2, [name, await beats(name)]);
    await goesOn('One');
    save('app.contract', ['"Before"', '"After"']);
    await text('After');
    await goesOn('One');
    save('modules/beacon/web/index.mjs', ['beats.One++', 'beats.Two++'], ['=> "One"', '=> "Two"']);
    await text('Two');
    const last = await beats('One');
    await goesOn('Two');
    assert.equal(await beats('One'), last);
    await stays();
  }), 60_000);

for (const engine of engines) test(`${engine} keeps selected text, an open menu and open details`, () =>
  dev(engine, {'app.contract': `component App:
  view:
    column:
      text "Before"
      text "Some words to select"
      details:
        summary "More"
        text "Hidden words"
      button "Menu" popovertarget="menu"
      column id="menu" popover="auto" role="menu" aria-label="Menu":
        button "Close" popovertarget="menu" popovertargetaction="hide"
`}, async ({page, save, text, stays}) => {
    await page.getByText('More').click();
    await page.getByText('Menu').click();
    await page.getByText('Some words to select').evaluate(node => {
      const words = node.firstChild;
      getSelection().setBaseAndExtent(words, 10, words, 5);
    });
    save('app.contract', ['"Before"', '"After"']);
    await text('After');
    await text('Hidden words');
    await page.getByText('Close').waitFor();
    assert.deepEqual(await page.evaluate(() => {
      const {anchorOffset, focusOffset} = getSelection();
      return [String(getSelection()), anchorOffset, focusOffset];
    }), ['words', 10, 5]);
    await stays();
  }), 60_000);

test('a save waits for the reply of a mutation, for up to five seconds', () =>
  dev('chromium', {
    'app.json': counter['app.json'],
    'app.contract': `component App:
  mutation saved as shape string
  action keep:
    send saved = store()
  view:
    column:
      text "First"
      button "Keep" press=keep
      text (match saved { case some(s) => s, case none => "Nothing" })
`,
    'app.ts': `export async function store(): Promise<string> {
  await new Promise<void>(done => { (globalThis as unknown as {answer: () => void}).answer = done })
  return "Kept"
}
`,
  }, async ({page, save, text, stays, log}) => {
    const built = async times => { while (log().split('): built').length <= times) await Bun.sleep(20); };
    await text('Nothing');
    await page.getByText('Keep', {exact: true}).click();
    await page.waitForFunction(() => globalThis.answer);
    save('app.contract', ['"First"', '"Second"']);
    await built(2);
    await page.waitForTimeout(500);
    await text('First');
    await page.evaluate(() => { answer(); globalThis.answer = null; });
    await text('Second');
    await text('Kept');
    await page.getByText('Keep', {exact: true}).click();
    await page.waitForFunction(() => globalThis.answer);
    save('app.contract', ['"Second"', '"Third"']);
    await text('Third');
    await text('Kept');
    await stays();
  }), 60_000);

const sheets = (...names) => `"head":[${names.map(name => `{"link":{"rel":"stylesheet","href":"/assets/${name}.css"}}`).join()}]`;

test('the stylesheets of the head take their new order', () =>
  dev('chromium', {
    'app.json': `{"app":{"name":"Page","id":"test.dev.page"},"host":{"web":{${sheets('a', 'b')}}}}`,
    'app.contract': 'component App:\n  view:\n    text "Before" id="words"\n',
    'assets/a.css': '#words { color: rgb(1, 0, 0) }',
    'assets/b.css': '#words { color: rgb(0, 2, 0) }',
  }, async ({page, save, stays}) => {
    const color = value => page.waitForFunction(value => getComputedStyle(document.getElementById('words')).color === value, value);
    await color('rgb(0, 2, 0)');
    save('app.json', [sheets('a', 'b'), sheets('b', 'a')]);
    await color('rgb(1, 0, 0)');
    await stays();
  }), 60_000);

const label = {'app.contract': 'component App:\n  view:\n    text "Before"\n'};
const named = more => JSON.stringify({app: {name: 'Page', id: 'test.dev.page'}, ...more});
const apart = 'it runs a canvas world or a release build, which hand over no state';
for (const [name, files, edits, flags] of [
  ['a release build', label, [[apart, 'app.contract', '"Before"', '"After"']], ['--release']],
  ['a page with a canvas world', {
    'app.json': named({web_worlds: {world: {dir: 'preview'}}}),
    'app.contract': `type Hud = { count: number }
component App:
  resource hud = exactSurface("world") as shape Hud
  view:
    column:
      canvas surface=world() width=180 height=120
      text "Before"
`,
    'preview/bridge.json': '{"files":["bridge.json","embed.mjs"]}',
    'preview/embed.mjs': 'export default () => ({ready: Promise.resolve(true), close() {}})',
  }, [[apart, 'app.contract', '"Before"', '"After"']]],
  ['a changed script in the head', {...label, 'app.json': named({host: {web: {head: [{script: {text: 'window.tag = 1'}}]}}})},
    [['a script in its head changed', 'app.json', '= 1', '= 2']]],
  ['a new policy, and then any edit under it,', {
    'app.json': named({}),
    'app.contract': counter['app.contract'].replace('title()', 'title(count)'),
    'app.ts': 'export async function title(count: number): Promise<string> { return "One" }\n',
    'node_modules/words/package.json': '{"main":"index.ts"}',
    'node_modules/words/index.ts': 'export function read(): string { return "Two" }\n',
  }, [
    ['its security policy changed', 'app.ts', 'export async function title(count: number): Promise<string> { return "One" }',
      'import {read} from "words"\nexport function title(count: number): string { return read() }'],
    ['its security policy admits only the scripts that it loaded with', 'app.contract', '"Before"', '"After"'],
  ]],
]) test(`${name} reloads the page, and the terminal says why`, () =>
  dev('chromium', files, async ({page, save, text, seen, log}) => {
    await text('Before');
    for (const [i, [why, file, from, to]] of edits.entries()) {
      save(file, [from, to]);
      const line = `an open page reloads, because ${why}.`, end = Date.now() + 15_000;
      while (!(log().includes(line) && seen.loads === i + 2) && Date.now() < end) await Bun.sleep(20);
      assert.ok(log().includes(line), log());
      assert.equal(seen.loads, i + 2);
      await page.waitForLoadState();
    }
  }, {flags}), 60_000);

test('a changed grant and a repaired build reload the page, and the terminal says why', () =>
  dev('chromium', counter, async ({page, save, text, seen, log}) => {
    await text('One');
    await page.getByText('Count 0').click();
    save('app.json', ['"modules":["app-sources"]', '"modules":["app-sources"],"grants":["device.clipboard"]']);
    await text('Count 0');
    await text('One');
    assert.equal(seen.loads, 2, log());
    assert.match(log(), /an open page reloads, because a module, a grant or an origin changed\.\n/);
    save('app.contract', ['"Before"', '"Before']);
    await page.getByText('Exact dev: build failed').waitFor();
    assert.match(log(), /an open page reloads, because the build failed\.\n/);
    save('app.contract', ['"Before', '"After"']);
    await text('After');
    await text('Count 0');
    assert.match(log(), /an open page reloads, because it shows the error of a failed build\.\n/);
  }), 60_000);

for (const engine of engines) test(`${engine} keeps the page beside the errors of what it leaves out`, () => {
  const error = ' aria-controls="absent"';
  return dev(engine, {'app.contract': `component App:
  state count = 0
  action add:
    count = count + 1
  view:
    column:
      button \`Count \${count}\` press=add
      Card(busy=false)
component Card(busy: bool):
  view:
    column:
      if busy:
        text "Wait"${error}
      else:
        text "Ready"
`}, async ({page, save, text, stays, log}) => {
    await page.getByText('Count 0').click();
    const notice = page.locator('[data-exact-findings]');
    await notice.getByText(/Errors in parts that this page leaves out \(.+-1\)/).waitFor();
    assert.match(await notice.locator('pre').innerText(), /absent/);
    assert.equal(log().match(/check failed/g).length, 1, log());
    await text('Count 1');
    // A save that leaves the error in names it for the new page only.
    save('app.contract', ['"Ready"', '"Done"']);
    await text('Done');
    await notice.getByText(/\(.+-2\)/).waitFor();
    assert.equal(await notice.count(), 1);
    await notice.getByRole('button', {name: 'Hide'}).click();
    assert.equal(await notice.count(), 0);
    save('app.contract', [error, ''], ['"Done"', '"Repaired"']);
    await text('Repaired');
    while (!log().includes('has no errors now')) await Bun.sleep(20);
    assert.equal(await notice.count(), 0);
    await text('Count 1');
    await stays();
  });
}, 60_000);

const omitted = `component App:
  state count = 0
  action add:
    count = count + 1
  view:
    column:
      button t("count", n=count.toString()) press=add
      Card(busy=false)
component Card(busy: bool):
  view:
    column:
      if busy:
        text "Wait" aria-controls="absent"
      else:
        text "Ready"
`;

for (const engine of engines) test(`${engine} names the errors of what it leaves out for no other build`, () =>
  dev(engine, {
    'app.contract': omitted,
    'strings/en.json': '{"count": "Count {n}"}',
    'strings/de.json': '{"count": "Zahl {n}"}',
  }, async ({page, save, text, stays, log}) => {
    const notice = page.locator('[data-exact-findings]');
    const told = async line => { while (!log().includes(line)) await Bun.sleep(20); };
    await notice.getByText(/\(.+-1\)/).waitFor();
    // An edit of the words starts no check, and the errors hold for the new version.
    save('strings/en.json', ['Count', 'Total']);
    await text('Total 0');
    await notice.getByText(/\(.+-2\)/).waitFor();
    assert.equal(log().match(/check failed/g).length, 1, log());
    await page.evaluate(() => {
      window.named = [];
      new MutationObserver(() => {
        const name = document.querySelector('[data-exact-findings]')?.dataset.exactFindings;
        if (name) named.push(name);
      }).observe(document.documentElement, {childList: true});
    });
    // The answer about the third build arrives with its errors, and the page gets the fourth.
    let asked, answer;
    const held = new Promise(done => { asked = done; });
    const go = new Promise(done => { answer = done; });
    await page.route('**/__exact_dev/version*', async route => {
      asked();
      await go;
      await route.continue();
    });
    await held;
    save('app.contract', ['"Ready"', '"Third"']);
    await told('-3). The page leaves out');
    await page.route(url => url.pathname === '/', async route => {
      save('app.contract', [' aria-controls="absent"', ''], ['"Third"', '"Fourth"']);
      await told('has no errors now');
      await route.continue();
    });
    answer();
    await text('Fourth');
    await page.waitForFunction(() => !document.querySelector('[data-exact-findings]'));
    assert.deepEqual(await page.evaluate(() => named.filter(name => name.endsWith('-4'))), []);
    await stays();
  }), 60_000);
