// A component that draws its `children` as the sections of a grouped list, against a copy of it for
// each call.
import {expect, test} from 'bun:test';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
import {press, publishedPages} from './support/published-pages.mjs';

const {newPage, publish} = publishedPages(process.env.EXACT_SECTIONS_BROWSER ?? 'chromium');

const meals = (id, days) => `            Feed(id="${id}"):
              for day in range(${days}) key=day:
                section:
                  header:
                    text \`${id} day \${day}\`
                  for meal in meals key=meal:
                    row:
                      text meal
                      text \`\${day}\` color="-exact-secondary-label"
                  button press=pick(\`${id} \${day}\`):
                    text \`Pick ${id} \${day}\`
                  footer:
                    text "Every day"
`;
const optional = (id, days) => `            Feed(id="${id}"):
              for day in range(${days}) key=day:
                section:
                  header:
                    if open:
                      text \`${id} day \${day}\`
                  link "Calendar" href="https://example.com/"
                  text \`Last \${day}\` color="red"
`;
const component = (id, days) => `            Feed(id="${id}"):
              for day in range(${days}) key=day:
                Day(name="${id}", day=day, meals=meals)
`;
const page = (style, calls, size = '') => `component App:
  state meals = ["Breakfast", "Lunch", "Dinner"]
  state open = true
  state picked = ""
  action flip:
    open = !open
  action drop:
    meals = meals.slice(1)
  action pick(id: string):
    picked = id
  view:
    column width=400:
      text \`Picked \${picked}\` testId="picked"
      row:
        button "Flip" press=flip
        button "Drop" press=drop
      column gap=8:
${calls.replaceAll(/^    /gm, '')}component Feed(id: string):
  slot
  state opened = 0
  action tap:
    opened = opened + 1
  view:
    column:
      button \`Open \${id} \${opened}\` press=tap
      list testId=id height=300 listStyle="${style}" ${size}:
        children
component Day(name: string, day: number, meals: string[]):
  state seen = 0
  action look:
    seen = seen + 1
  view:
    section:
      header:
        text \`\${name} \${day}\`
      for meal in meals key=meal:
        text meal
      button press=look:
        text \`Seen \${name} \${day} \${seen}\`
`;
const apart = source => {
  const [page, rest] = source.split('component Feed('), [feed, day] = rest.split('component Day(');
  let calls = 0;
  return page.replace(/Feed\(/g, () => `Feed${calls++}(`)
    + Array.from({length: calls}, (_, i) => `component Feed${i}(${feed}`).join('') + `component Day(${day}`;
};

// Every element of the lists with its role, name, box and paint, separators included.
const reading = page => page.evaluate(() => [
  document.querySelector('[data-testid=picked]').textContent,
  document.activeElement === document.body ? null : document.activeElement?.textContent,
  ...[...document.querySelectorAll('[data-exact-list-style], [data-testid^=plain]')].map(list => {
    const paint = (node, part) => {
      const style = getComputedStyle(node, part);
      return ['content', 'color', 'backgroundColor', 'borderTopWidth', 'borderBottomWidth', 'borderRadius', 'boxShadow',
        'insetInlineStart', 'insetInlineEnd', 'height', 'position', 'visibility', 'fontSize', 'fontWeight', 'cursor'].map(name => style[name]).join();
    };
    const named = node => (node.getAttribute('aria-labelledby') ?? '').split(' ').filter(Boolean)
      .map(id => [document.querySelectorAll(`[id="${id}"]`).length, document.getElementById(id)?.textContent]);
    return [list.dataset.testid, list.scrollTop, list.scrollHeight, [list, ...list.querySelectorAll('*')].map(node => {
      const {left, top, width, height} = node.getBoundingClientRect(), own = list.getBoundingClientRect();
      return [node.tagName, node.getAttribute('role'), node.getAttribute('aria-posinset'), node.getAttribute('aria-setsize'), named(node),
        node.children.length ? '' : node.textContent, [left, top - own.top, width, height].map(n => Math.round(n * 10) / 10),
        paint(node), paint(node, '::before'), paint(node, '::after')];
    })];
  }),
]);
const settle = page => page.evaluate(async () => {
  for (let i = 0; i < 6; i++) await new Promise(requestAnimationFrame);
});
const scroll = (id, top) => page => page.evaluate(([id, top]) => {
  document.querySelector(`[data-testid=${id}]`).scrollTo({top, behavior: 'instant'});
}, [id, top]);
const steps = [
  ['the first sections', () => {}],
  ['a row', page => press(page, 'Pick meals 1')],
  ['a focused row', page => page.keyboard.press('Tab')],
  ['a hidden header', page => press(page, 'Flip')],
  ['fewer rows', page => press(page, 'Drop')],
  ['the header again', page => press(page, 'Flip')],
  ['the body\'s own state', page => press(page, 'Open meals 0')],
  ['the middle', scroll('meals', 900)],
  ['the middle of the others', scroll('more', 700)],
];
const windowSteps = [...steps,
  ['a stateful section', page => press(page, 'Seen days 0 0')],
  ['its last', scroll('days', 1e6)],
  ['its first', scroll('days', 0)],
];

async function compare(name, source, actions) {
  for (const mode of [[], ['--dev']]) {
    const sites = [['shared', source], ['copied', apart(source)]]
      .map(([form, source]) => publish(`sections-${form}-${name}`, source, ...mode).site);
    const seen = [];
    for (const [i, site] of sites.entries()) {
      const html = readFileSync(join(site, 'index.html'), 'utf8');
      if (!mode.length) expect(/function _c\d/.test(html)).toBe(i === 0);
      const server = Bun.serve({hostname: '127.0.0.1', port: 0, fetch: request => {
        const {pathname} = new URL(request.url);
        return new Response(Bun.file(join(site, /\.\w+$/.test(pathname) ? pathname : 'index.html')));
      }});
      const page = await newPage({viewport: {width: 500, height: 2600}}), errors = [];
      page.setDefaultTimeout(5000);
      page.on('pageerror', error => errors.push(error.message));
      try {
        await page.goto(server.url.href);
        const readings = [];
        for (const [name, step] of actions) {
          await step(page);
          await settle(page);
          readings.push([name, await reading(page)]);
        }
        expect(errors).toEqual([]);
        seen.push(readings);
      } finally {
        await page.close();
        server.stop(true);
      }
    }
    const [shared, copied] = seen;
    for (const [i, [name, shown]] of shared.entries()) {
      // One difference at a time, as a whole list is too long to read.
      for (const [j, list] of shown.entries()) if (Array.isArray(list)) {
        const own = copied[i][1][j];
        for (const [k, node] of list[3].entries()) expect(node, `${name}, ${list[0]}`).toEqual(own[3][k]);
      }
      expect(shown, name).toEqual(copied[i][1]);
    }
    // A list of sections is read as such.
    if (!name.startsWith('none')) expect(shared[0][1][2][3].filter(node => node[1] === 'listitem').length).toBeGreaterThan(5);
  }
}

for (const style of ['inset-grouped', 'grouped', 'plain']) {
  test(`fixed sections of a ${style} list act as their copies`, () =>
    compare(style, page(style, meals('meals', 6) + optional('more', 8)), steps), 120000);
}
for (const style of ['inset-grouped', 'plain', 'none']) {
  const others = style === 'none' ? meals('more', 30) : optional('more', 30);
  test(`windowed sections of a ${style} list act as their copies`, () =>
    compare(`${style}-window`, page(style, meals('meals', 30) + others + component('days', 30), 'virtualized=true estimated-item-height=160'),
      windowSteps), 120000);
}
