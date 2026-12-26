import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {resolve} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webPublisher} from './support/browser.mjs';

const root = resolve(import.meta.dir, '../..');
// Every kind of control, with a name for its place.
const controls = (place, indent) => [
  `input value=words input=word testId="${place}-text" aria-label="Text"`,
  `textarea value=notes input=note testId="${place}-area" aria-label="Notes"`,
  `input type="checkbox" checked=agreed change=agree testId="${place}-check" aria-label="Agree"`,
  `input type="checkbox" role="switch" checked=on change=turn testId="${place}-switch" aria-label="On"`,
  `input type="range" min=0 max=10 value=level input=slide testId="${place}-range" aria-label="Level"`,
  `select value=size change=pick testId="${place}-select" aria-label="Size":`,
  '  option "Small" value="s"',
  '  option "Large" value="l"',
  'for n in [1, 2] key=n:',
  `  button \`Row \${n}\` press=count(n) testId=\`${place}-row-\${n}\``,
].map(line => ' '.repeat(indent) + line).join('\n');
const state = `  state words = "a"
  state notes = "b"
  state agreed = false
  state on = false
  state level = 5
  state size = "s"
  state presses = 0
  action word(value: string):
    words = value
  action note(value: string):
    notes = value
  action agree(value: bool):
    agreed = value
  action turn(value: bool):
    on = value
  action slide(value: number):
    level = value
  action pick(value: string):
    size = value
  action count(n: number):
    presses = presses + n
`;
const page = `component App:
${state}  state locked = true
  state shut = false
  action open:
    showModal("panel")
  action shutDialog:
    shut = true
  action aim:
    focus("live")
  action aimOff:
    focus("off")
  view:
    column:
      button "Open" testId="open" press=open
      text \`\${words} \${notes} \${agreed} \${on} \${level} \${size} \${presses}\` testId="read"
      column inert=locked:
        text "Page"
        dialog id="panel" testId="panel" aria-label="Panel" inert=shut:
          column:
${controls('live', 12)}
            input id="live" value=words input=word aria-label="Live"
            button "Key" press=count(10) aria-keyshortcuts="F2"
            button "Aim" press=aim testId="aim"
            button "Aim off" press=aimOff testId="aim-off"
            button "Shut" testId="shut" press=shutDialog
            row role="radiogroup" aria-label="Side":
              button "A" role="radio" aria-checked=(size == "s") press=pick("s") testId="side-a"
              button "B" role="radio" aria-checked=(size == "l") press=pick("l") testId="side-b"
            column inert=true:
              input id="off" value=words input=word aria-label="Off"
              button "Off key" press=count(100) aria-keyshortcuts="F4"
${controls('off', 14)}
`;
// Buttons of one shape share one function, which also asks whether the button is inert.
const shaped = `component App:
  state title = "First"
  state label = "Other"
  state version = 1
  derive summary = version + 1
  action choose(value: string):
    title = value
  action rename(value: string):
    label = value
  action open:
    showModal("panel")
  view:
    column:
      input value=label input=rename change=rename aria-label="Label"
      text \`\${summary} \${label} \${title}\` testId="read"
      for item in [1] key=item:
        text title
        text label
      button "Open" press=open testId="open"
      column inert=true:
        dialog id="panel" aria-label="Panel":
          column:
            button press=choose("North") testId="north":
              text title
          column:
            button press=choose("South") testId="south":
              text label
`;
// A page that another page covers takes no input, also in a dialog that it left open.
const routed = `routes nav:
  home "/"
  away "/away"
component App:
  state words = "a"
  action word(value: string):
    words = value
  action open:
    showModal("panel")
  action leave:
    nav = go(nav, "/away")
  view:
    main navigationKey=\`\${top(nav).id}\`:
      text words testId="read"
      for visit in stack(nav) key=visit.id:
        column navigationKey=\`\${visit.id}\`:
          text visit.name testId=\`at-\${visit.name}\`
          if visit.name == "home":
            button "Open" testId="open" press=open
            column inert=true:
              dialog id="panel" aria-label="Panel":
                input value=words input=word aria-label="Words" testId="field"
                button "Leave" press=leave testId="leave"
`;
// The browser opens this dialog itself, so a person can act in it before the script arrives. The page
// records presses alone in one way and presses with edits in another.
const early = (field = '') => `component App:
  state total = 0
  state words = "a"
  action add(n: number):
    total = total + n
  action word(value: string):
    words = value
  action ask:
    showModal("panel")
  view:
    column:
      button "Open" testId="open" commandfor="panel" command="show-modal"
      button "Ask" press=ask
      text \`\${total} \${words}\` testId="read"
      column inert=true:
        dialog id="panel" aria-label="Panel":
          button "Add" press=add(1) testId="add"
          button "More" press=add(10) testId="more"
${field}`;
const field = '          input value=words input=word aria-label="Words" testId="field"\n';
const sources = {page, shaped, routed, presses: early(), edits: early(field)};

const app = mkdtempSync(resolve(tmpdir(), 'exact-inert-dialog-'));
const modes = ['release', 'development'];
const engines = (process.env.EXACT_INERT_ENGINES ?? 'chromium,firefox').split(',');
const html = {};
beforeAll(() => {
  writeFileSync(resolve(app, 'app.json'), '{"app":{"id":"dev.exact.test.inert-dialog","name":"InertDialog"},"web_shortcuts":{},"host":{"web":{}}}');
  const cli = webPublisher(process.env.EXACT_BIN);
  for (const [name, source] of Object.entries(sources)) {
    writeFileSync(resolve(app, 'app.contract'), source);
    for (const mode of modes) {
      const out = resolve(app, name, mode);
      const result = Bun.spawnSync([cli, '--static-web', 'build', app, '--out', out, ...(mode === 'release' ? [] : ['--dev'])], {cwd: root});
      expect(result.exitCode, result.stdout.toString() + result.stderr.toString()).toBe(0);
      html[`${name} ${mode}`] = readFileSync(resolve(out, 'index.html'), 'utf8');
    }
  }
}, 60000);
afterAll(() => rmSync(app, {recursive: true, force: true}));

// Opens `text` and runs `check`. With `stall`, the bytes from that text on wait for `arrive`.
async function visit(engine, text, check, stall) {
  const rest = Promise.withResolvers(), at = stall ? text.indexOf(stall) : text.length;
  expect(at).toBeGreaterThan(0);
  if (!stall) rest.resolve();
  const server = Bun.serve({hostname: '127.0.0.1', port: 0, idleTimeout: 60, fetch: request =>
    new Response(new URL(request.url).pathname === '/favicon.ico' ? null : new ReadableStream({async start(body) {
      body.enqueue(new TextEncoder().encode(text.slice(0, at)));
      await rest.promise;
      body.enqueue(new TextEncoder().encode(text.slice(at)));
      body.close();
    }}), {headers: {'content-type': 'text/html; charset=utf-8'}})});
  const browser = await suiteBrowser(engine), page = await browser.newPage(), errors = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    await page.goto(server.url.href, {waitUntil: stall ? 'commit' : 'load'});
    const node = id => page.getByTestId(id);
    const arrive = async () => { rest.resolve(); await page.waitForLoadState('load'); };
    const result = await check(page, node, () => node('read').textContent(), arrive);
    expect(errors).toEqual([]);
    return result;
  } finally {
    rest.resolve();
    await page.close();
    server.stop(true);
  }
}
const seeded = (text, from, to) => {
  if (!text.includes(from)) throw Error('The seed needs ' + from);
  return text.replaceAll(from, to);
};
// The rule before dialogs escaped, and one under which nothing is inert.
const ancestors = text => seeded(text, "'[inert],dialog:modal'", "'[inert]'");
const nothing = text => seeded(text, "?.matches('[inert]')", '&&false');

// Playwright's own actions wait for ever on a control below `inert`, so a person's input goes to the page.
const press = async (page, node) => {
  const box = await node.boundingBox();
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
};
const keys = (...names) => async (page, node) => {
  await node.evaluate(n => n.focus());
  for (const name of names) await page.keyboard.press(name);
};
const operate = {
  text: keys('End', 'x'), area: keys('End', 'y'), check: press, switch: press,
  range: keys('ArrowRight'), select: keys('l'), 'row-2': press,
};
const changed = ['ax b false false 5 s 0', 'ax by false false 5 s 0', 'ax by true false 5 s 0', 'ax by true true 5 s 0',
  'ax by true true 6 s 0', 'ax by true true 6 l 0', 'ax by true true 6 l 2'];
const operated = async (page, node, read) => {
  await node('open').click();
  const seen = [];
  for (const [kind, act] of Object.entries(operate)) {
    await act(page, node(`live-${kind}`));
    seen.push(await read());
  }
  return seen;
};
// The browser sends an inert control no input, so the events come from a script.
const forced = (node, place) => Promise.all(['text', 'area', 'check', 'switch', 'range', 'select'].map(kind =>
  node(`${place}-${kind}`).evaluate(n => {
    if (n.type === 'checkbox') n.checked = !n.checked;
    else n.value = n.type === 'range' ? '9' : n.localName === 'select' ? 'l' : 'forced';
    for (const type of ['input', 'change']) n.dispatchEvent(new Event(type, {bubbles: true}));
  })));
const start = 'a b false false 5 s 0', focused = page => page.evaluate(() => document.activeElement.id);

for (const engine of engines) for (const mode of modes) {
  test(`${engine} ${mode}: the controls of a modal dialog in an inert part take input`, async () => {
    const text = html[`page ${mode}`];
    expect(await visit(engine, text, operated)).toEqual(changed);
    // Only the buttons still worked: they are not of one shape, so the browser alone decides.
    expect(await visit(engine, ancestors(text), operated)).toEqual([...Array(6).fill(start), 'a b false false 5 s 2']);
  }, 60000);

  test(`${engine} ${mode}: an inert part of the dialog and an inert dialog stay inert`, async () => {
    const text = html[`page ${mode}`];
    const inner = async (page, node, read) => {
      await node('open').click();
      await forced(node, 'off');
      return read();
    };
    const whole = async (page, node, read) => {
      await node('open').click();
      await press(page, node('shut'));
      await forced(node, 'live');
      return read();
    };
    for (const check of [inner, whole]) {
      expect(await visit(engine, text, check)).toBe(start);
      expect(await visit(engine, nothing(text), check)).not.toBe(start);
    }
  }, 60000);

  test(`${engine} ${mode}: focus, shortcuts and arrow keys reach the dialog and not its inert part`, async () => {
    const check = async (page, node, read) => {
      await node('open').click();
      await press(page, node('aim'));
      const live = await focused(page);
      await press(page, node('aim-off'));
      const off = await focused(page);
      await page.keyboard.press('F2');
      await page.keyboard.press('F4');
      await keys('ArrowRight')(page, node('side-a'));
      return [live, off, ...(await read()).split(' ').slice(-2)];
    };
    const text = html[`page ${mode}`];
    expect(await visit(engine, text, check)).toEqual(['live', '', 'l', '10']);
    expect(await visit(engine, ancestors(text), check)).toEqual(['', '', 's', '0']);
    expect((await visit(engine, nothing(text), check))[3]).not.toBe('10');
  }, 60000);

  test(`${engine} ${mode}: buttons of one shape act in the dialog`, async () => {
    const check = async (page, node, read) => {
      await node('open').click();
      await press(page, node('south'));
      return read();
    };
    const text = html[`shaped ${mode}`];
    expect(text.includes('function shapeDoor(')).toBe(true);
    expect(await visit(engine, text, check)).toBe('2 Other South');
    expect(await visit(engine, ancestors(text), check)).toBe('2 Other First');
  }, 60000);

  test(`${engine} ${mode}: a covered page blocks the dialog it left open`, async () => {
    const check = async (page, node, read) => {
      await node('open').click();
      await keys('End', 'x')(page, node('field'));
      const open = await read();
      await press(page, node('leave'));
      await node('at-away').waitFor();
      await node('field').evaluate(n => { n.value = 'late'; n.dispatchEvent(new Event('input', {bubbles: true})); });
      return [open, await read()];
    };
    const text = html[`routed ${mode}`];
    expect(await visit(engine, text, check)).toEqual(['ax', 'ax']);
    const uncovered = seeded(text, `||n.closest('[data-route-pane=""][inert]')`, '');
    expect(await visit(engine, uncovered, check)).toEqual(['ax', 'late']);
  }, 60000);
}

for (const engine of engines) test(`${engine}: input in the dialog before the script arrives still counts`, async () => {
  const check = (...acts) => async (page, node, read, arrive) => {
    await node('open').click();
    for (const [act, id] of acts) await act(page, node(id));
    expect(await page.evaluate(() => document.readyState)).toBe('loading');
    await arrive();
    return read();
  };
  const type = [keys('End', 'x'), 'field'], add = [press, 'add'], more = [press, 'more'];
  for (const [name, acts, kept, lost] of [
    ['presses', [add, more], '11 a', '0 a'],
    ['edits', [add, type, more], '11 ax', '0 a'],
  ]) {
    const text = html[`${name} release`];
    expect(await visit(engine, text, check(...acts), '<script>(()=>{'), name).toBe(kept);
    expect(await visit(engine, ancestors(text), check(...acts), '<script>(()=>{'), name).toBe(lost);
  }
}, 60000);
