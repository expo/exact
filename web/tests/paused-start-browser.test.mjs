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
  Object.defineProperty(self, 'scheduler', {value: {postTask: run => { held.push(run); }}});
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
      await check(page, {open, send: () => send()});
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
      'click', 'focusin', 'visibilitychange', 'pagehide']) {
      await open();
      expect(await started(page)).toBe(false);
      await page.evaluate(type => {
        // A page that the browser keeps for a return.
        if (type === 'pagehide') return dispatchEvent(new PageTransitionEvent(type, {persisted: true}));
        const target = type === 'visibilitychange' ? document : document.querySelector('button');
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
