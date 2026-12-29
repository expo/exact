import {expect, test} from 'bun:test';
import {readFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {press, publishedPages, text} from './support/published-pages.mjs';

const {place, publish, published, newPage} = publishedPages();
const hello = JSON.parse(readFileSync(resolve(import.meta.dir, '../../apps/hello/app.json'), 'utf8'));
const files = {'app.json': JSON.stringify({...hello, data: ['kind'], web_shortcuts: {in_editors: [], when_hidden: ['chord']}})};

const app = (state, view) => `component App:
  state items = ["a", "b", "c"]
  state said = ""
${state}
  action drop(item: string, before: string?, e: ReorderEvent):
    said = \`\${item}/\${before ?? "end"}/\${e.from}/\${e.to}\`
  action focused(e: FocusEvent):
    said = \`focus \${e.target}\`
  action find:
    said = querySelectorAll("[data-kind~=\\"field\\"]").join(",")
  action leave:
    blur("field")
  action chord:
    said = "chord"
  view:
${view}
`;
const list = (indent, name) => `text said testId=${name('said')}
button "Find" press=find testId=${name('find')}
input id="field" aria-label="Field" value="" focusin=focused submit=leave data-kind="field" testId=${name('field')}
button id="chord" press=chord aria-keyshortcuts="F2" display="none":
  text "Chord"
list id="order" virtualized=true reorderdrop=drop height=160 testId=${name('order')}:
  for i in items key=i:
    row height=40:
      box reorderFor="order" width=40 height=40 touch-action="none" aria-label=i
      text i`.replaceAll(/^/gm, ' '.repeat(indent));

// Drives the parts whose test ids end with `of`.
async function drive(page, of) {
  const part = name => page.getByTestId(`${name}-${of}`);
  const said = value => part('said').filter({hasText: new RegExp(`^${value}$`)}).waitFor();
  const grip = name => part('order').getByLabel(name, {exact: true});
  await part('order').locator('[data-reorderfor][tabindex="0"]').first().waitFor();
  const to = await grip('a').boundingBox();
  await grip('c').hover();
  await page.mouse.down();
  await page.mouse.move(to.x + 4, to.y + 2, {steps: 12});
  await page.mouse.up();
  await said('c/a/order/order');
  await part('field').focus();
  await said('focus field');
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.activeElement === document.body);
  await page.keyboard.press('F2');
  await said('chord');
}

const routed = 'routes nav:\n  home "/"\n    sort "/sort/:id"\n\n' + app(`  action open(to: string):
    nav = push(nav, to)`, `    main navigationKey=\`\${top(nav).id}\` width="100%" height="100%":
      for e in stack(nav) key=e.id:
        if e.name == "home":
          column navigationKey=\`\${e.id}\`:
            button "One" press=open("/sort/1")
        if e.name == "sort":
          column navigationKey=\`\${e.id}\` position="absolute" inset=0 background-color="white":
            button "Two" press=open("/sort/2")
${list(12, name => `\`${name}-\${e.params.id}\``)}`);
const looped = app('', `    column:
      for group in ["1", "2"] key=group:
        column:
${list(10, name => `\`${name}-\${group}\``)}`);

for (const engine of ['chromium', 'webkit', 'firefox']) {
  published(`each open visit reorders its own list and reads its own ids (${engine})`,
    `visits-${engine}`, routed, '/', async page => {
      await press(page, 'One');
      await drive(page, '1');
      await page.getByTestId('find-1').click();
      expect(await text(page, 'said-1')).toBe('field');
      await press(page, 'Two');
      await drive(page, '2');
      await page.goBack();
      await page.getByTestId('order-1').waitFor();
      await drive(page, '1');
    }, [], files, engine);
  published(`each row reorders its own list and reads its own ids (${engine})`,
    `rows-${engine}`, looped, '/', async page => {
      await drive(page, '1');
      await drive(page, '2');
      await page.getByTestId('find-2').click();
      expect(await text(page, 'said-2')).toBe('field,field');
    }, [], files, engine);
}

const opens = (action, body) => `component App:
  action ${action}:
    showModal("panel")
  view:
    column:
${body}
`;
const selects = `component App:
  state said = ""
  state draft = "hello world"
  action edit(value: string):
    draft = value
  action chosen(e: InputEvent):
    said = \`\${e.selectionStart} \${e.selectionEnd}\`
  action read(e: Selection):
    said = e.text
  action leave:
    blur("field")
  view:
    column:
      text said testId="said"
      input id="field" value=draft input=edit selectionchange=chosen submit=leave aria-label="Field"
      textarea value=draft input=edit selectionchange=chosen aria-label="Area"
      text "Readable words" user-select="text" selectionchange=read
`;

// Opens a page whose `#a` and `#b` each hold the app, and gives the second one to `check`.
async function mounted({site}, {shadow, fragment}, check) {
  const html = fragment ? readFileSync(join(site, 'index.html'), 'utf8') : '';
  const body = fragment ? `<div id="a"></div><div id="b"><div id="part"><template shadowrootmode="open">${html}</template></div></div>`
    : `<div id="a"></div><div id="b"></div><script type="module">
      import {mount} from '/index.js';
      for (const host of [a, b]) mount(host, {shadow: ${shadow}});
    </script>`;
  const server = Bun.serve({hostname: '127.0.0.1', port: 0, fetch: request =>
    new URL(request.url).pathname === '/index.js' ? new Response(Bun.file(join(site, 'index.js')))
      : new Response('<!doctype html>' + body, {headers: {'content-type': 'text/html'}})});
  const page = await newPage(), errors = [];
  page.setDefaultTimeout(5000);
  page.on('pageerror', error => errors.push(error.message));
  try {
    await page.goto(server.url.href);
    await check(page.locator('#b'), page);
    expect(errors).toEqual([]);
  } finally {
    await page.context().close();
    server.stop(true);
  }
}

const row = opens('open(n: number)', `      for n in [1] key=n:
        column:
          button "Open" press=open(n)
          dialog id="panel" aria-label="Panel":
            text "Panel"`);
for (const [name, source, manifest] of [
  ['dialog', opens('open', `      button "Open" press=open
      dialog id="panel" aria-label="Panel":
        text "Panel"`)],
  // A repeated dialog has an id of its own in each row.
  ['row', row],
  // Here the only row takes the id that the app wrote.
  ['mounted reference', row, {web_mounted_references: true}],
]) test(`showModal opens the dialog of its own mount without a shadow root (${name})`, async () => {
  const app = 'modal-' + name.replace(' ', '-');
  place(app, {'app.json': JSON.stringify({...hello, ...manifest})});
  await mounted(publish(app, source, '--embed'), {shadow: false}, async (second, page) => {
    const modal = () => page.locator('dialog').evaluateAll(all => all.map(dialog => dialog.matches(':modal')));
    await press(second, 'Open');
    await second.getByRole('dialog').waitFor();
    expect(await modal()).toEqual([false, true]);
    await page.keyboard.press('Escape');
    await press(page.locator('#a'), 'Open');
    await page.locator('#a').getByRole('dialog').waitFor();
    expect(await modal()).toEqual([true, false]);
  });
}, 120000);

for (const [name, flags, mode] of [
  ['an embed in a shadow root', ['--embed'], {shadow: true}],
  ['an embed without one', ['--embed'], {shadow: false}],
  ['a fragment in a shadow root', ['--fragment', 'part'], {fragment: true}],
]) test(`selections and blur reach ${name}`, async () => {
  await mounted(publish('selects', selects, ...flags), mode, async (second, page) => {
    const said = value => second.getByTestId('said').getByText(value, {exact: true}).waitFor();
    for (const label of ['Field', 'Area']) {
      const field = second.getByLabel(label);
      await field.press('ControlOrMeta+a');
      await said('0 11');
      await field.press('Home');
      await said('0 0');
      await page.keyboard.press('Shift+ArrowRight');
      await said('0 1');
    }
    await second.getByText('Readable words').dblclick({position: {x: 20, y: 8}});
    await said('Readable');
    await second.getByLabel('Field').press('Enter');
    await page.waitForFunction(() => document.activeElement === document.body);
  });
}, 120000);
