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

published('a remounted list restores a measured row or its surviving neighbor', 'restore-row',
  `use RestoringList, RestoringRow from "exact:lists"
component App:
  state keys: string[500] = range(400).map(i => \`item-\${i}\`)
  state shown = true
  state short = false
  state query = ""
  action seek:
    scrollIntoView("rows", "item-301", block="start", offset=45, behavior="instant")
  action leave:
    shown = false
  action back(edit: string):
    if edit == "insert":
      keys = ["new"].concat(keys)
    elif edit == "shorten":
      short = true
    elif edit == "remove":
      keys = keys.filter(k => k != "item-301")
    elif edit == "tail":
      keys = keys.slice(0, 302).concat(["x|item-303|z", "y", "z"])
    elif edit == "reset":
      query = "other"
    shown = true
  view:
    column:
      RestoringList(name="rows", keys=keys, shown=shown, height=200, estimate=80, reset=query):
        for k in keys key=k:
          RestoringRow(item=k):
            view testId=k height=(short && k == "item-301" ? 30 : 80)
      if shown:
        button "Seek" press=seek
        button "Leave" press=leave
      else:
        for edit in ["insert", "shorten", "remove", "tail", "reset"] key=edit:
          button edit press=back(edit)
`, '/', async page => {
    const click = name => page.getByRole('button', {name, exact: true}).click();
    const check = async (id, top) => {
      await page.waitForFunction(async ([id, top]) => {
        const y = key => document.querySelector(`[data-testid="${key}"]`)?.getBoundingClientRect().top;
        if (y(id) - y('rows') !== top) return false;
        // The first window can still be at zero before the measured reveal runs.
        await new Promise(requestAnimationFrame);
        await new Promise(requestAnimationFrame);
        return y(id) - y('rows') === top;
      }, [id, top]);
    };
    await click('Seek');
    await check('item-301', -45);
    for (const [edit, key, top] of [['insert', 'item-301', -45], ['shorten', 'item-301', 0],
      ['remove', 'item-302', 0], ['tail', 'item-300', 0], ['reset', 'new', 0]]) {
      await click('Leave');
      await click(edit);
      await check(key, top);
    }
  });
