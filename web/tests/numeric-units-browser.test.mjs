import { afterAll, beforeAll, expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { suiteBrowser } from '../../tools/browser/launch.mjs';
import { tool } from '../../tools/browser/paths.mjs';

const root = resolve(import.meta.dir, '../..');
const cli = process.env.EXACT_LIST_MAXIMUM_CLI ?? tool(root, 'exact', ['-p', 'exact-cli', '--bin', 'exact']);
const units = ['px', '%', 'em', 'rem', 'vw', 'vh', 'vmin', 'vmax', 'svw', 'svh', 'lvw', 'lvh', 'dvw', 'dvh'];

let browser, work;
beforeAll(async () => {
  browser = await suiteBrowser('chromium');
  work = mkdtempSync(join(tmpdir(), 'exact-numeric-units-'));
});
afterAll(async () => {
  await browser?.close();
  if (work) rmSync(work, { recursive: true, force: true });
});

function source() {
  const boxes = units.map((unit, i) => `      view width=\`\${size}${unit}\` height=4 font-size=8 testId="slot-${i}"\n` +
    `      view width=(size == 25 ? "25${unit}" : "10${unit}") height=4 font-size=8 testId="literal-${i}"`).join('\n');
  return `component App:
  state size = 10
  action grow:
    size = 25
  action invalid:
    size = -1
  action overflow:
    size = size / 0
  view:
    column width=400:
      button "Grow" press=grow
      button "Invalid" press=invalid
      button "Overflow" press=overflow
${boxes}
`;
}

async function visit(name, sourceCode, dev, check) {
  const app = join(work, `${name}-${dev}`), out = join(app, 'out');
  mkdirSync(app);
  writeFileSync(join(app, 'app.json'), '{"name":"Units","app":{"id":"dev.exact.units","name":"Units"}}');
  writeFileSync(join(app, 'app.contract'), sourceCode);
  const result = Bun.spawnSync([cli, '--static-web', 'build', app, '--out', out, '--json', ...(dev ? ['--dev'] : [])], { cwd: root });
  expect(result.exitCode, result.stdout.toString() + result.stderr.toString()).toBe(0);
  const html = readFileSync(join(out, 'index.html'), 'utf8');
  const server = Bun.serve({ hostname: '127.0.0.1', port: 0, fetch: () => new Response(html, { headers: { 'content-type': 'text/html' } }) });
  let page;
  try {
    page = await browser.newPage({ viewport: { width: 800, height: 600 } });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(server.url.href);
    await check(page);
    expect(errors).toEqual([]);
  } finally {
    server.stop(true);
    await page?.context().close();
  }
}

// The value that each length has when `points` is 12, 20 and 16.
const lengths = [
  ['number', 'points >= 16 ? points : 4', ['4px', '20px', '16px']],
  ['unit', 'points >= 16 ? "1rem" : "50%"', ['50%', '1rem', '1rem']],
  ['number-unit', 'points >= 16 ? "1rem" : points', ['12px', '1rem', '1rem']],
  ['percent', 'points >= 16 ? "1rem" : `${points}%`', ['12%', '1rem', '1rem']],
  ['pixels', 'points >= 16 ? "50%" : `${points}px`', ['12px', '50%', '50%']],
  ['rem', 'points >= 16 ? `${points}rem` : "4px"', ['4px', '20rem', '16rem']],
  ['templates', 'points >= 16 ? `${points}%` : `${points}px`', ['12px', '20%', '16%']],
];

function sample(uses) {
  const texts = lengths.map(([id, value]) => `      text "Sample" padding-left=(${value}) testId="${id}"`).join('\n');
  return `component App:
  state size = 12
  action grow:
    size = 20
  view:
    column width=400:
      button "Grow" press=grow
${uses.map(points => `      Sample(points=${points})`).join('\n')}

component Sample(points: number):
  view:
    column:
${texts}
`;
}

for (const dev of [false, true]) {
  test(`a component used twice keeps the lengths it has when used once (dev=${dev})`, async () => {
    for (const uses of [['size'], ['size', 16]]) {
      await visit(`sample-${uses.length}`, sample(uses), dev, async page => {
        const check = async state => {
          const actual = await page.evaluate(ids => ids.map(id =>
            [...document.querySelectorAll(`[data-testid="${id}"]`)]
              .map(node => [node.style.paddingLeft, getComputedStyle(node).paddingLeft])
          ), lengths.map(([id]) => id));
          const computed = value => parseFloat(value) * (value.endsWith('%') ? 4 : value.endsWith('rem') ? 16 : 1) + 'px';
          const points = [state, 2].slice(0, uses.length);
          expect(actual, `${uses.length} uses`).toEqual(lengths.map(([, , values]) => points.map(i => [values[i], computed(values[i])])));
        };
        await check(0);
        await page.getByText('Grow').click();
        await check(1);
      });
    }
  }, 60000);

  test(`a numeric slot in each length unit matches its literal in Chrome (dev=${dev})`, async () => {
    await visit('units', source(), dev, async page => {
      const widths = kind => page.locator(`[data-testid^="${kind}-"]`).evaluateAll(nodes => nodes.map(n => n.getBoundingClientRect().width));
      const initial = await widths('literal');
      expect(initial).toHaveLength(units.length);
      expect(await widths('slot')).toEqual(initial);
      await page.getByText('Grow').click();
      const grown = await widths('literal');
      expect(grown).toHaveLength(units.length);
      expect(grown.every((width, i) => width > initial[i])).toBe(true);
      expect(await widths('slot')).toEqual(grown);
      for (const action of ['Invalid', 'Overflow']) {
        await page.getByText(action).click();
        expect(await widths('slot'), action).toEqual(grown);
      }
      console.info(JSON.stringify({ dev, units, initial, grown }));
    });
  });

  test(`numeric styles bind line height, aspect ratio, transform origin and SVG geometry (dev=${dev})`, async () => {
    const rows = readFileSync(join(import.meta.dir, 'numeric-rows.contract.in'), 'utf8');
    await visit('rows', rows, dev, async page => {
      const check = async n => {
        const actual = await page.evaluate(() => {
          const node = id => document.querySelector('[data-testid=' + id + ']');
          const css = id => getComputedStyle(node(id));
          return {
            lines: [css('unitless').lineHeight, css('pixels').lineHeight],
            heights: ['single', 'mixed', 'ratio'].map(id => node(id).getBoundingClientRect().height),
            origins: ['mixed', 'origin'].map(id => css(id).transformOrigin),
            edges: ['paddingInlineStart', 'paddingInlineEnd', 'marginInlineStart', 'marginInlineEnd',
              'insetInlineStart'].map(p => css('edges')[p]),
            trailing: css('trailing').insetInlineEnd,
            circle: ['cx', 'cy', 'r'].map(p => css('circle')[p]),
            rect: ['x', 'y', 'rx', 'ry'].map(p => css('rect')[p]),
          };
        });
        const px = v => v + 'px';
        expect(actual).toEqual({
          lines: [px(n * 10), px(n)],
          heights: [60 / n, 60 / n, 60 * (n + 1) / n],
          origins: [px(n) + ' 1px', px(-n) + ' ' + px(n)],
          edges: [n + 1, n + 1, -n, -n, -n].map(px),
          trailing: px(-n),
          circle: [-n, 1 - n, n].map(px),
          rect: [-n, 1 - n, n, n + 1].map(px),
        });
      };
      const press = name => page.getByRole('button', { name, exact: true }).click();
      await check(2);
      await press('More');
      await check(3);
      for (const name of ['Overflow', 'Line', 'Pixels', 'Width', 'Height', 'Radius', 'Horizontal', 'Vertical']) {
        await press(name);
        await check(3);
      }
      await press('More');
      await check(4);
      if (dev) {
        const insets = await page.evaluate(() => {
          const host = [...document.querySelectorAll('*')].find(node => node.sessionHost).sessionHost;
          return ['padding_inline_start', 'padding_inline_end', 'margin_inline_start', 'margin_inline_end']
            .map(property => host.style('edges', property));
        });
        expect(insets).toEqual(['5px', '5px', '-4px', '-4px']);
      }
      const inverse = page.getByTestId('inverse');
      const height = () => inverse.evaluate(node => node.getBoundingClientRect().height);
      expect(await height()).toBe(48);
      await press('Zero');
      expect(await height()).toBe(0);
    });
  });
}
