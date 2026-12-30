// A keyed `scrollIntoView` keeps the `scroll-padding` of a vertical virtualized list clear.
import {expect} from 'bun:test';
import {publishedPages} from './support/published-pages.mjs';

const {published} = publishedPages(process.env.EXACT_WINDOW_BROWSER ?? 'chromium');

// The place of a row of 40 px in a port of 200 px that keeps 30 px clear above and 10 px below.
const cases = [['start', 30], ['end', 150], ['center', 90], ['nearest', 150]];
const page = (row, behavior) => `component App:
${cases.map(([block], i) => `  action to${block}:
    scrollIntoView("rows", ${300 + i * 150}, block="${block}", behavior="${behavior}")
`).join('')}  action offset:
    scrollIntoView("rows", 100, block="start", offset=7)
  view:
    column width=300:
      list id="rows" testId="rows" virtualized=true listStyle="none" height=200 scroll-padding-top=30 scroll-padding-bottom=10 ${row}:
        for n in range(1000) key=n:
          text \`Row \${n}\` testId=\`row-\${n}\` height=40
${[...cases.map(([block]) => 'to' + block), 'offset'].map(name => `      button "${name}" press=${name}\n`).join('')}`;

const place = (page, row) => page.evaluate(row => {
  const box = id => document.querySelector(`[data-testid="${id}"]`)?.getBoundingClientRect().top;
  return box(`row-${row}`) - box('rows');
}, row);

for (const [kind, row, behavior] of [['fixed rows', 'estimated-item-height=40', 'instant'],
  ['measured rows', 'estimated-item-height=25', 'instant'], ['a smooth scroll', 'estimated-item-height=40', 'smooth']])
  published(`a keyed reveal keeps scroll-padding clear: ${kind}`, `padding-${kind.replaceAll(' ', '-')}`, page(row, behavior), '/', async page => {
    for (const [i, [block, top]] of cases.entries()) {
      await page.getByRole('button', {name: `to${block}`}).click();
      let at, last;
      // A smooth scroll passes near the place before it rests there.
      for (let tries = 0; tries < 60 && !(at === last && Math.abs(at - top) < 1); tries++) {
        await page.waitForTimeout(50);
        last = at;
        at = await place(page, 300 + i * 150);
      }
      expect(Math.round(at), block).toBe(top);
    }
    // An offset counts from the row itself.
    await page.getByRole('button', {name: 'offset'}).click();
    await page.waitForTimeout(100);
    expect(Math.round(await place(page, 100))).toBe(-7);
  });
