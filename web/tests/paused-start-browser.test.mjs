import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {publishLiteral} from './route-loading/literal-browser.mjs';
import {webPublisher} from './support/browser.mjs';

// The document shows about two elements for each of `rows`, from a loop with one `text` in the plan.
// The queue of early presses does not take `Fit` or the icon, whose actions read the viewport.
const app = ({rows = 300, routes = '', state = '', view = '', root = ''} = {}) => `routes nav:
  home "/"
${routes}type Viewport = {width: number}
component App:
  resource viewport = exactViewport() as shape Viewport
${state}  state log = ""
  state draft = ""
  state on = false
  state size = ""
  action add:
    log = log + "add "
  action fit:
    log = log + (current(viewport) ? "fit:" : "none:") + draft + " "
  action type(value: string):
    log = log + "type:" + value + " "
    draft = value
  action note(value: string):
    log = log + "note:" + value + " "
  action turn(value: bool):
    log = log + (value ? "on " : "off ")
    on = value
  action pick(value: string):
    log = log + "pick:" + value + " "
    size = value
  view:
    column${root}:
      button "Add" press=add
      button "Fit" press=fit
      button aria-label="Icon" press=fit:
        image "symbol:star" width=24 height=24
      input aria-label="Draft" value=draft input=type
      input aria-label="Name" value=draft change=type
      input aria-label="Note" value=draft change=note
      input type="checkbox" aria-label="Bold" checked=on change=turn
      select aria-label="Size" value=size change=pick:
        option "None" value=""
        option "Large" value="l"
${view}      text log testId="log"
      text \`\${viewport.width}\` testId="width"
      for i in range(${rows}) key=i:
        row:
          text \`Line \${i}\`
`;
const sources = {
  large: app(),
  small: app({rows: 20}),
  saved: app({
    state: '  state units = "C" persist\n  action swap:\n    units = "F"\n',
    view: '      button "Swap" press=swap\n      text units testId="units"\n',
  }),
  guarded: app({
    routes: '  closed "/closed"\n    when allowed else redirect home\n',
    state: '  state allowed = false\n  action allow:\n    allowed = true\n',
    view: '      button "Allow" press=allow\n      text top(nav).name testId="page"\n',
  }),
  keys: app({
    root: ' keycapture=record',
    state: '  action record(key: string, event: KeyboardEvent):\n    log = log + key\n',
  }),
  tooltip: app({
    view: '      button "Help" aria-describedby="hint"\n      text "Tip" id="hint" role="tooltip" popover="manual"\n',
  }),
  hovered: app({
    state: '  action over(value: bool):\n    log = log + (value ? "over " : "out ")\n',
    view: '      button "Hover" press=add hover=over\n',
  }),
  heard: app({
    state: `  action saw(kind: string):
    log = log + kind + " "
  action scrolled(left: number, top: number):
    log = log + "scroll "
`,
    view: `      input aria-label="Focused" value=draft focus=saw("focus")
      input aria-label="Pasted" value=draft input=type paste=saw("paste")
      column testId="zone" drop=saw("drop"):
        text "Here"
      scroll testId="list" height=40 scroll=scrolled:
        column height=400:
          text "Tall"
      column id="menu" popover="auto" toggle=saw("toggle"):
        text "Item"
`,
  }),
  routed: app({
    routes: '  other "/other"\n',
    state: '  state units = "C" persist\n  action swap:\n    units = "F"\n',
    view: '      button "Swap" press=swap\n      link "Other" href="/other"\n      text units testId="units"\n      text top(nav).name testId="page"\n',
  }),
  fenced: app({
    routes: '  closed "/closed"\n    when allowed else redirect home\n',
    state: '  state allowed = true persist\n  action out:\n    allowed = false\n    nav = reset(nav, "/")\n',
    view: '      button "Out" press=out\n      text top(nav).name testId="page"\n',
  }),
  pictured: app({
    state: '  action loaded:\n    log = log + "load "\n  action failed(message: string):\n    log = log + "error "\n',
    view: '      image "https://pictures.test/a.png" alt="Picture" width=20 height=20 load=loaded\n      image "https://pictures.test/b.png" alt="Picture" width=20 height=20 error=failed\n',
  }),
  // It has no field and no press that the queue takes.
  bare: `routes nav:
  home "/"
type Viewport = {width: number}
component App:
  resource viewport = exactViewport() as shape Viewport
  state log = ""
  action fit:
    log = log + (current(viewport) ? "fit: " : "none: ")
  view:
    column:
      button "Fit" press=fit
      text log testId="log"
      for i in range(300) key=i:
        row:
          text \`Line \${i}\`
`,
};

let dir, cli;
const sites = {};
beforeAll(() => {
  dir = mkdtempSync(join(tmpdir(), 'exact-paused-start-'));
  cli = webPublisher(process.env.EXACT_WEB_PUBLISHER);
  sites.modules = dataSite();
  for (const [name, source] of Object.entries(sources)) {
    sites[name] = publishLiteral(dir, name, source, cli);
    expect(sites[name].ok, JSON.stringify(sites[name].findings)).toBe(true);
  }
}, 120000);
afterAll(() => { if (dir) rmSync(dir, {recursive: true, force: true}); });

const documentOf = (out, path = '/') => readFileSync(join(out, path, 'index.html'), 'utf8');
const pauses = out => documentOf(out).includes('later=run');

test('only a large document can pause in its start', () => {
  expect(pauses(sites.large.out)).toBe(true);
  expect(pauses(sites.small.out)).toBe(false);
});

// The document shows its own source as text and in a label. Only its elements count.
test('the limit counts elements and no text that looks like one', async () => {
  const shown = JSON.stringify('<p data-k="n1"> data-k="n2"</p>'.repeat(300));
  const count = async (rows, more) => {
    const view = `      text ${shown}\n      button "Shown" aria-label=${shown} press=add\n      text "# One\\n\\n**Two** three" markup="markdown"\n${'      text "More"\n'.repeat(more)}`;
    const {ok, out, findings} = publishLiteral(dir, `count-${rows}-${more}`, app({rows, view}), cli);
    expect(ok, JSON.stringify(findings)).toBe(true);
    let keyed = 0;
    await new HTMLRewriter().on('[data-k]', {element() { keyed++; }}).transform(new Response(documentOf(out))).text();
    return [keyed, pauses(out)];
  };
  const [few, paused] = await count(1, 0);
  expect(paused).toBe(false);
  // Each row is two elements.
  for (const total of [499, 500]) {
    const missing = total - few;
    expect(await count(1 + (missing >> 1), missing % 2)).toEqual([total, total === 500]);
  }
}, 60000);

function dataSite() {
  const source = join(dir, 'modules'), out = join(source, 'site');
  mkdirSync(source);
  writeFileSync(join(source, 'app.json'), JSON.stringify({modules: ['app-sources'], name: 'Data', app: {id: 'dev.exact.data', name: 'Data'}}));
  writeFileSync(join(source, 'app.ts'), 'export async function load() { return "Loaded"; }');
  writeFileSync(join(source, 'app.contract'), app({
    state: '  resource label = load() as shape string\n', view: '      text label\n',
  }));
  const built = Bun.spawnSync([cli, '--static-web', 'build', source, '--out', out]);
  expect(built.exitCode, built.stdout.toString() + built.stderr.toString()).toBe(0);
  return {out};
}

// The document was published for this width. At another one its first-paint guard hides it.
const width = 390;
// Holds the task that ends each pause until the test runs it.
const holdTasks = () => {
  self.held = [];
  Object.defineProperty(self, 'scheduler', {value: {postTask: (run, options) => {
    if (options?.priority !== 'background') throw Error('A pause asks for background priority');
    held.push(run);
  }}});
};
const waiting = page => page.evaluate(() => held.length);
const resume = page => page.evaluate(() => held.shift()());
const text = (page, id) => page.getByTestId(id).textContent();
const log = page => text(page, 'log');
const button = (page, name) => page.getByRole('button', {name});
const started = page => page.evaluate(() => !!document.querySelector('button').onclick);

for (const engine of ['chromium', 'firefox', 'webkit']) {
  // `parts` cuts the document into pieces, and `send` lets the next one go.
  async function visit(site, check, {init = holdTasks, parts, ...options} = {}) {
    const browser = await suiteBrowser(engine);
    let send;
    const server = Bun.serve({hostname: '127.0.0.1', port: 0, fetch(request) {
      const {pathname} = new URL(request.url), headers = {'content-type': 'text/html; charset=utf-8'};
      if (pathname === '/favicon.ico') return new Response(null, {status: 204});
      const {out} = sites[site];
      if (pathname.endsWith('.js') || pathname.endsWith('.mjs')) return new Response(Bun.file(join(out, pathname)));
      const html = documentOf(out, pathname);
      if (!parts) return new Response(html, {headers});
      const [first, ...rest] = parts(html).map(part => new TextEncoder().encode(part));
      return new Response(new ReadableStream({start(stream) {
        stream.enqueue(first);
        send = () => { stream.enqueue(rest.shift()); if (!rest.length) stream.close(); };
      }}), {headers});
    }});
    const context = await browser.newContext({viewport: {width, height: 700}, ...options});
    try {
      const page = await context.newPage(), errors = [];
      page.setDefaultTimeout(5000);
      page.on('pageerror', error => errors.push(error.message));
      await page.addInitScript(init);
      const open = async (path = '/') => {
        await page.goto('about:blank');
        await page.goto(new URL(path, server.url).href, {waitUntil: parts ? 'commit' : 'load'});
      };
      await open();
      await check(page, {open, context, send: () => send()});
      expect(errors).toEqual([]);
    } finally {
      await context.close();
      server.stop(true);
    }
  }

  test(`${engine} a start pauses before it draws and before its first turn`, () => visit('large', async page => {
    for (let pause = 0; pause < 2; pause++) {
      expect(await waiting(page)).toBe(1);
      expect(await started(page)).toBe(false);
      await resume(page);
    }
    expect(await waiting(page)).toBe(0);
    await button(page, 'Fit').click();
    expect(await log(page)).toBe('fit: ');
  }), 60000);

  const noHover = `(${holdTasks})();const match = matchMedia;self.matchMedia = query => query === '(any-hover:hover)' ? {matches: false} : match(query);`;
  for (const site of ['large', 'modules', 'saved', 'guarded', 'keys', 'tooltip', 'hovered', 'heard', 'routed', 'fenced', 'bare'])
    test(`${engine} both pauses of the ${site} page can end by themselves`, () => visit(site, async page => {
      for (let pause = 0; pause < 2; pause++) {
        expect(await waiting(page)).toBe(1);
        await resume(page);
      }
      expect(await waiting(page)).toBe(0);
      await button(page, 'Fit').click();
      expect(await log(page)).toBe('fit: ');
    }, {init: noHover}), 60000);

  test(`${engine} a guarded page that starts by itself hears its presses`, () => visit('guarded', async page => {
    for (let pause = 0; pause < 2; pause++) await resume(page);
    await button(page, 'Allow').click();
    await button(page, 'Add').click();
    expect([await log(page), await text(page, 'page')]).toEqual(['add ', 'home']);
  }), 60000);

  // Runs `act` in each pause and after the start. Each time `shown` must come to read `expected`.
  const alike = (site, path, act, shown, expected) => async () => {
    for (let before = 0; before < 3; before++) await visit(site, async (page, tools) => {
      if (path !== '/') await tools.open(path);
      for (let i = 0; i < before; i++) await resume(page);
      expect(await waiting(page)).toBe(before < 2 ? 1 : 0);
      await act(page, tools);
      const end = Date.now() + 5000;
      while (!Bun.deepEquals(await shown(page), expected) && Date.now() < end) await Bun.sleep(20);
      expect(await started(page)).toBe(true);
      while (await waiting(page)) await resume(page);
      await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
      expect(await shown(page)).toEqual(expected);
    });
  };
  const paste = node => {
    const clipboardData = new DataTransfer();
    clipboardData.setData('text/plain', 'x');
    const event = new ClipboardEvent('paste', {bubbles: true, cancelable: true});
    // Firefox ignores `clipboardData` in the constructor.
    Object.defineProperty(event, 'clipboardData', {value: clipboardData});
    node.dispatchEvent(event);
  };
  const drop = node => {
    const dataTransfer = new DataTransfer();
    dataTransfer.items.add(new File(['x'], 'a.txt'));
    for (const type of ['dragenter', 'dragover', 'drop'])
      node.dispatchEvent(new DragEvent(type, {bubbles: true, cancelable: true, dataTransfer}));
  };
  for (const [kind, act] of [
    ['focus', page => page.getByLabel('Focused').evaluate(n => n.focus())],
    ['paste', page => page.getByLabel('Pasted').evaluate(paste)],
    ['drop', page => page.getByTestId('zone').evaluate(drop)],
    ['scroll', page => page.getByTestId('list').evaluate(n => { n.scrollTop = 50; })],
    ['toggle', page => page.evaluate(() => document.querySelector('[popover]').showPopover())],
  ]) test(`${engine} a script's ${kind} in a pause reaches its action once`, alike('heard', '/', act, log, `${kind} `), 60000);

  const place = async page => [new URL(page.url()).pathname + new URL(page.url()).hash, await text(page, 'page')];
  for (const [what, act, expected] of [
    ['a new fragment', page => page.evaluate(() => { location.hash = 'x'; }), ['/#x', 'home']],
    ['a pushed address', page => page.evaluate(() => { history.pushState(null, '', '/other'); }), ['/other', 'other']],
    ['a pushed address and Back', page => page.evaluate(() => new Promise(done => {
      addEventListener('popstate', done, {once: true});
      history.pushState(null, '', '/other');
      history.back();
    })), ['/', 'home']],
  ]) test(`${engine} ${what} in a pause leaves the page where it leaves a started one`, async () => {
    // Without the Navigation API the browser tells no page of a push.
    if (what === 'a pushed address' && !await navigates()) return;
    await alike('routed', '/', act, place, expected)();
  }, 60000);
  const navigates = async () => {
    let has;
    await visit('bare', async page => { has = await page.evaluate(() => !!self.navigation); });
    return has;
  };

  const inOtherTab = name => async (page, {context}) => {
    const other = await context.newPage();
    await other.goto(page.url());
    await button(other, name).click();
  };
  test(`${engine} a pause takes a state that another tab saves`,
    alike('routed', '/', inOtherTab('Swap'), page => text(page, 'units'), 'F'), 60000);
  test(`${engine} a pause takes a reset in another tab`,
    alike('fenced', '/closed', inOtherTab('Out'), place, ['/', 'home']), 60000);

  test(`${engine} an image that settles in a pause tells its action once`, () => visit('pictured', async (page, {context}) => {
    const address = page.url();
    const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64');
    for (let before = 0; before < 3; before++) {
      let settle;
      const settled = new Promise(done => { settle = done; });
      await context.unrouteAll();
      await context.route('https://pictures.test/**', async route => {
        await settled;
        if (route.request().url().endsWith('a.png')) await route.fulfill({contentType: 'image/png', body: png});
        else await route.abort();
      });
      await page.goto('about:blank');
      await page.goto(address, {waitUntil: 'domcontentloaded'});
      for (let i = 0; i < before; i++) await resume(page);
      expect(await waiting(page)).toBe(before < 2 ? 1 : 0);
      settle();
      await page.waitForFunction(() => [...document.querySelectorAll('img')].every(n => n.complete));
      while (await waiting(page)) await resume(page);
      await page.waitForFunction(() => document.querySelector('[data-testid=log]').textContent.length > 10);
      expect((await log(page)).trim().split(' ').sort()).toEqual(['error', 'load']);
    }
  }), 60000);

  test(`${engine} a pause takes the width of the first turn when it ends`, () => visit('large', async page => {
    await page.setViewportSize({width: 500, height: 700});
    await page.waitForFunction(() => innerWidth === 500);
    for (let pause = 0; pause < 2; pause++) await resume(page);
    expect(await text(page, 'width')).toBe('500');
  }), 60000);

  const fill = (field, value) => field.evaluate((n, value) => {
    n.value = value;
    for (const type of ['input', 'change']) n.dispatchEvent(new Event(type, {bubbles: true}));
  }, value);

  test(`${engine} a page with a data module and no module view pauses and loads its data`, () => visit('modules', async page => {
    expect(await waiting(page)).toBe(1);
    await fill(page.getByLabel('Name'), 'Ada');
    await button(page, 'Fit').click();
    expect(await log(page)).toBe('type:Ada fit:Ada ');
    await page.getByText('Loaded').waitFor();
  }), 60000);

  test(`${engine} root key capture receives the key that ends a pause`, () => visit('keys', async page => {
    expect(await waiting(page)).toBe(1);
    await page.keyboard.press('k');
    expect(await log(page)).toBe('k');
  }), 60000);

  test(`${engine} the focus of the window ends no pause`, () => visit('large', async page => {
    await page.evaluate(() => { for (const target of [self, document]) target.dispatchEvent(new Event('focus')); });
    expect(await started(page)).toBe(false);
  }), 60000);

  test(`${engine} a page already hidden starts at once`, () => visit('large', async page => {
    expect(await waiting(page)).toBe(0);
    expect(await started(page)).toBe(true);
  }, {init: `(${holdTasks})();Object.defineProperty(document, 'hidden', {value:true});`}), 60000);

  for (const pause of [1, 2]) {
    const paused = (check, options) => visit('large', async (page, tools) => {
      if (pause === 2) await resume(page);
      expect(await waiting(page)).toBe(1);
      await check(page, tools);
      // The task of the pause that ended finds nothing to do.
      const before = await log(page);
      await resume(page);
      expect(await waiting(page)).toBe(0);
      expect(await log(page)).toBe(before);
    }, options);

    test(`${engine} input ends pause ${pause} and reaches the page in order`, async () => {
      for (const name of ['Fit', 'Icon']) await paused(async page => {
        await button(page, name).click();
        expect(await log(page)).toBe('fit: ');
      });
      await paused(async page => {
        await page.getByLabel('Draft').click();
        await page.keyboard.press('a');
        await button(page, 'Fit').click();
        await page.getByLabel('Draft').focus();
        await page.getByLabel('Draft').evaluate(n => n.setSelectionRange(n.value.length, n.value.length));
        await page.keyboard.press('b');
        await page.getByLabel('Bold').click();
        expect(await log(page)).toBe('type:a fit:a type:ab on ');
        expect(await page.getByLabel('Draft').inputValue()).toBe('ab');
      });
      await paused(async page => {
        await page.keyboard.press('Tab');
        expect(await started(page)).toBe(true);
      });
    }, 60000);

    // The browser can fill in a field, and a script can press a control, with no key or pointer.
    test(`${engine} a change with no press before it ends pause ${pause} and counts once`, async () => {
      for (const [label, value, heard, shown = value] of [
        ['Draft', 'a', 'type:a '],
        ['Name', 'b', 'type:b '],
        ['Note', 'c', 'note:c ', ''],
        ['Size', 'l', 'pick:l '],
      ]) await paused(async page => {
        await fill(page.getByLabel(label), value);
        expect(await log(page)).toBe(heard);
        expect(await page.getByLabel(label).inputValue()).toBe(shown);
      });
      await paused(async page => {
        await page.getByLabel('Bold').evaluate(box => box.click());
        expect(await log(page)).toBe('on ');
        expect(await page.getByLabel('Bold').isChecked()).toBe(true);
      });
    }, 60000);
  }

  test(`${engine} the first event of each kind ends a pause`, () => visit('large', async (page, {open}) => {
    for (const type of ['pointerdown', 'mousedown', 'touchstart', 'keydown', 'beforeinput', 'input', 'change', 'submit',
      'click', 'focus', 'focusin', 'visibilitychange', 'popstate', 'hashchange', 'storage', 'pagehide']) {
      await open();
      expect(await started(page)).toBe(false);
      await page.evaluate(type => {
        // A page that the browser keeps for a return.
        if (type === 'pagehide') return dispatchEvent(new PageTransitionEvent(type, {persisted: true}));
        const target = type === 'visibilitychange' ? document : /^(popstate|hashchange|storage)$/.test(type) ? self : document.querySelector('button');
        target.dispatchEvent(new Event(type, {bubbles: true}));
      }, type);
      expect([type, await started(page)]).toEqual([type, true]);
    }
  }), 60000);

  for (const scheduler of [true, false]) test(`${engine} a pause ends without a frame ${scheduler ? 'with' : 'without'} a task scheduler`, () => visit('large', async page => {
    await page.waitForFunction(() => document.querySelector('button').onclick, undefined, {polling: 20});
  }, {init: `self.requestAnimationFrame = () => 0;${scheduler ? '' : "Object.defineProperty(self, 'scheduler', {value: undefined});"}`}), 60000);

  const beforeScript = html => { const at = html.lastIndexOf('<script>'); return [html.slice(0, at), html.slice(at)]; };
  test(`${engine} a blurred field with no recorder is delivered before a pause`, () => visit('keys', async (page, {send}) => {
    const name = page.getByLabel('Name');
    await name.fill('Ada');
    await name.blur();
    expect(await page.evaluate(() => !!document.body._picks)).toBe(false);
    send();
    await page.waitForFunction(() => document.readyState === 'complete');
    expect(await waiting(page)).toBe(0);
    expect(await log(page)).toBe('type:Ada ');
  }, {parts: beforeScript}), 60000);

  for (const [what, act, heard] of [
    ['a press', page => button(page, 'Add').click(), 'add '],
    ['a choice', page => page.getByLabel('Bold').click(), 'on '],
    ['typed text', async page => { await page.getByLabel('Draft').click(); await page.keyboard.press('a'); }, 'type:a '],
    ['the focus', page => page.getByLabel('Draft').click(), ''],
  ]) test(`${engine} a start does not pause after ${what} that came before the script`, () => visit('large', async (page, {send}) => {
    await act(page);
    // A press need not leave the focus on its control.
    if (heard) await page.evaluate(() => document.activeElement.blur());
    expect(await log(page)).toBe('');
    send();
    await page.waitForFunction(() => document.readyState === 'complete');
    expect(await waiting(page)).toBe(0);
    expect(await log(page)).toBe(heard);
  }, {parts: beforeScript}), 60000);

  test(`${engine} the end of the document in a pause leaves the recorder to the start`, () => visit('large', async (page, {send}) => {
    await page.waitForFunction(() => self.held?.length === 1);
    expect(await page.evaluate(() => document.readyState)).toBe('loading');
    send();
    await page.waitForFunction(() => document.readyState === 'complete');
    expect(await started(page)).toBe(false);
    const recorder = () => page.evaluate(() => [document.body._log, document.body._picks].map(Boolean));
    expect(await recorder()).toEqual([true, true]);
    await button(page, 'Add').click();
    expect(await log(page)).toBe('add ');
    expect(await recorder()).toEqual([false, false]);
  }, {parts: html => { const at = html.lastIndexOf('</script>') + 9; return [html.slice(0, at), html.slice(at)]; }}), 60000);

  test(`${engine} a start does not pause at an address that the document does not show`, () => visit('large', async (page, {open}) => {
    for (const path of ['/?q=1', '/#q']) {
      await open(path);
      expect(await waiting(page)).toBe(0);
      expect(await started(page)).toBe(true);
    }
  }), 60000);

  test(`${engine} a start does not pause for a visit that the history restores`, () => visit('large', async page => {
    for (let pause = 0; pause < 2; pause++) await resume(page);
    await page.reload();
    expect(await waiting(page)).toBe(0);
    expect(await started(page)).toBe(true);
  }), 60000);

  test(`${engine} a start pauses for a saved state only if the document shows it`, () => visit('saved', async (page, {open}) => {
    expect(await waiting(page)).toBe(1);
    await button(page, 'Swap').click();
    await open();
    expect(await waiting(page)).toBe(0);
    expect(await text(page, 'units')).toBe('F');
  }), 60000);

  test(`${engine} a start does not pause at a page that a guard refuses`, () => visit('guarded', async (page, {open}) => {
    expect(await waiting(page)).toBe(1);
    await open('/closed');
    expect(await waiting(page)).toBe(0);
    expect(await text(page, 'page')).toBe('home');
  }), 60000);

  test(`${engine} a start does not pause behind the first-paint guard`, () => visit('large', async page => {
    expect(await waiting(page)).toBe(0);
    expect(await text(page, 'width')).toBe('777');
    expect(await page.locator('style[data-exact-viewport-pending]').count()).toBe(0);
  }, {viewport: {width: 777, height: 700}}), 60000);

  test(`${engine} a page that hears a hover pauses only where no pointer can hover`, async () => {
    const hovers = value => `(${holdTasks})();const match = matchMedia;self.matchMedia = query => query === '(any-hover:hover)' ? {matches: ${value}} : match(query);`;
    await visit('hovered', async page => {
      expect(await waiting(page)).toBe(0);
      await button(page, 'Hover').hover();
      await page.waitForFunction(() => document.querySelector('[data-testid=log]').textContent === 'over ');
    }, {init: hovers(true)});
    await visit('tooltip', async page => {
      expect(await waiting(page)).toBe(0);
      await button(page, 'Help').hover();
      await page.getByRole('tooltip').waitFor();
    }, {init: hovers(true)});
    await visit('hovered', async page => expect(await waiting(page)).toBe(1), {init: hovers(false)});
  }, 60000);
}
