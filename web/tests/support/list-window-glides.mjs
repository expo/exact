// A smooth reveal of a row crosses rows whose heights the page does not know yet.
import { expect, test } from 'bun:test';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { suiteBrowser } from '../../../tools/browser/launch.mjs';
import { once, rejectionMessage } from './differential.mjs';

const blocks = ['start', 'center', 'end', 'nearest'];
const ports = { element: 'height=480 overflow-y="auto"', document: 'display="block" max-height="none"' };
const reveal = (row, block, behavior) =>
  `scrollIntoView("rows", ${row}, block="${block}", behavior="${behavior}")`;
const actions = [
  ...blocks.flatMap(block => [
    [`down-${block}`, reveal(50, block, 'smooth')],
    [`up-${block}`, reveal(60, block, 'smooth')],
  ]),
  ['far', reveal(110, 'start', 'instant')],
  ['grow', 'before = 3'],
];
const name = id => id.replace('-', '');
const source = port => `component App
  state before = 0
${actions.map(([id, body]) => `  action ${name(id)}\n    ${body}\n`).join('')}  view
    column
${actions.map(([id]) => `      button "${id}" press=${name(id)} testId="${id}"\n`).join('')}      list id="rows" testId="rows" listStyle="none" virtualized=true estimated-item-height=60 ${ports[port]}
        for n in range(before + 160) key=(n - before)
          row height=(n % 3 == 0 ? 40 : (n % 3 == 1 ? 90 : 150)) flex-shrink=0 testId=\`row-\${n - before}\`
            text \`\${n - before}\`
`;

const press = (page, id) => page.getByTestId(id).evaluate(button => button.click());

/** Resolves at the first of 30 frames that leave the scroller where it is. */
const rest = page => page.getByTestId('rows').evaluate((list, bound) => new Promise((done, fail) => {
  const port = list.scrollHeight > list.clientHeight + 1 ? list : document.scrollingElement;
  const from = performance.now();
  let last, still = 0;
  const frame = () => {
    still = port.scrollTop === last ? still + 1 : 0;
    last = port.scrollTop;
    if (still === 30) done(last);
    else if (performance.now() - from > bound) fail(Error('the scroll never rests'));
    else requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
}), 20_000);

/** The distance of the row from where `block` puts it. */
const miss = (page, row, block) => page.evaluate(([row, block]) => {
  const node = document.querySelector(`[data-testid=row-${row}]`);
  if (!node) return `row ${row} is not mounted`;
  const list = document.querySelector('[data-testid=rows]');
  const own = list.scrollHeight > list.clientHeight + 1;
  const top = own ? list.getBoundingClientRect().top : 0;
  const height = own ? list.clientHeight : innerHeight;
  const box = node.getBoundingClientRect();
  const free = height - box.height;
  return Math.round(box.top - top - { start: 0, center: free / 2, end: free }[block]);
}, [row, block]);

export function registerGlides({ cli, engine }) {
  async function visit(port, mode, run, { change = html => html, ...options } = {}) {
    const work = mkdtempSync(join(tmpdir(), 'list-window-glides-'));
    writeFileSync(join(work, 'app.json'), '{"name":"Glides","app":{"id":"dev.exact.glides","name":"Glides"}}');
    writeFileSync(join(work, 'app.contract'), source(port));
    const out = join(work, 'out');
    const args = [cli, '--static-web', 'build', work, '--out', out, '--json'];
    if (mode === 'development') args.push('--dev');
    const result = Bun.spawnSync(args);
    expect(result.exitCode, result.stdout.toString() + result.stderr.toString()).toBe(0);
    const html = change(readFileSync(join(out, 'index.html'), 'utf8'));
    const server = Bun.serve({ hostname: '127.0.0.1', port: 0, fetch: request => {
      const path = new URL(request.url).pathname;
      return new Response(path === '/' ? html : Bun.file(join(out, path)),
        path === '/' ? { headers: { 'content-type': 'text/html' } } : undefined);
    } });
    const browser = await suiteBrowser(engine);
    const context = await browser.newContext({ viewport: { width: 420, height: 700 }, ...options });
    try {
      const open = async run => {
        const page = await context.newPage(), errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.goto(server.url.href);
        await page.getByTestId('row-0').waitFor();
        await run(page);
        expect(errors).toEqual([]);
        await page.close();
      };
      await run(open);
    } finally {
      await context.close();
      server.stop(true);
      rmSync(work, { recursive: true, force: true });
    }
  }

  const lands = (port, mode, options) => visit(port, mode, async open => {
    const missed = {};
    for (const direction of ['down', 'up']) for (const block of blocks) await open(async page => {
      if (direction === 'up') {
        await press(page, 'far');
        await rest(page);
      }
      await press(page, `${direction}-${block}`);
      await rest(page);
      const edge = block !== 'nearest' ? block : direction === 'down' ? 'end' : 'start';
      const distance = await miss(page, direction === 'down' ? 50 : 60, edge);
      if (!(Math.abs(distance) <= 1)) missed[`${direction}-${block}`] = distance;
    });
    expect(missed).toEqual({});
  }, options);

  for (const [port, mode] of [['element', 'release'], ['document', 'development']])
    test(`${port} ${mode} a smooth reveal rests on its row across unmeasured rows`, () => lands(port, mode));
  test('a smooth reveal rests on its row with reduced motion', () =>
    lands('element', 'release', { reducedMotion: 'reduce' }));

  const midway = page => page.waitForFunction(() => {
    const list = document.querySelector('[data-testid=rows]');
    return Math.max(list.scrollTop, scrollY) > 300;
  }, undefined, { polling: 'raf' });

  test('a smooth reveal follows its row when rows arrive above it', () =>
    visit('element', 'release', open => open(async page => {
      await press(page, 'down-start');
      await midway(page);
      await press(page, 'grow');
      await rest(page);
      expect(await miss(page, 50, 'start')).toBeWithin(-1, 2);
    })));

  test('the last reveal wins', () => visit('element', 'release', open => open(async page => {
    await press(page, 'down-end');
    await midway(page);
    await press(page, 'far');
    await rest(page);
    expect(await miss(page, 110, 'start')).toBeWithin(-1, 2);
  })));

  const interrupted = (port, input, options) => visit(port, 'release', open => open(async page => {
    const box = await page.getByTestId('rows').boundingBox();
    await page.mouse.move(box.x + 100, Math.min(box.y + 100, 600));
    if (port === 'element') await page.getByTestId('rows').evaluate(list => {
      list.tabIndex = 0;
      list.focus({ preventScroll: true });
    });
    await press(page, 'down-start');
    await midway(page);
    if (input === 'wheel') await page.mouse.wheel(0, -40);
    else await page.keyboard.press(input);
    await rest(page);
    const row = page.getByTestId('row-50');
    if (await row.count()) expect((await row.boundingBox()).y, 'the reader keeps their place').toBeGreaterThan(700);
  }), options);
  for (const port of Object.keys(ports)) for (const input of ['wheel', 'ArrowUp'])
    test(`${port} a reader who scrolls with ${input} during a smooth reveal keeps their place`, () =>
      interrupted(port, input));
  test('seed ignores the reader during a smooth reveal', async () => {
    const change = html => once(html, "['wheel','pointerdown','keydown']", '[]');
    expect(await rejectionMessage(interrupted('element', 'wheel', { change }))).toMatch('the reader keeps their place');
  });
}
