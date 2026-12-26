// `IconLabels` and `GroupBox` of the dashboard pattern, on a published page.
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { suiteBrowser } from '../../tools/browser/launch.mjs';
import { publishedPage, scriptIn } from './support/browser.mjs';

const parts = resolve(import.meta.dir, '../../contract/reference/docs/patterns/dashboard/parts.contract');
const app = `use IconLabel, IconLabels, GroupBox from "./parts.contract"

component App:
  derive stats = [IconLabel(symbol="symbol:chart", title="Due"), IconLabel(symbol="symbol:ellipsis", title="Learned"), IconLabel(symbol="symbol:book", title="Time spent on every lesson this month")]
  view:
    column width=200:
      column testId="ltr":
        IconLabels(items=stats)
      column testId="rtl" direction="rtl":
        IconLabels(items=stats)
      column testId="set":
        IconLabels(items=stats, iconWidth=28, gap=0)
      GroupBox(title="Lessons completed over the last week"):
        svg viewBox="0 0 40 20" width=40 height=20 role="img" aria-label="Lessons a day":
          rect x=0 y=10 width=10 height=10 fill="currentColor"
          rect x=20 y=0 width=10 height=20 fill="currentColor"
        text "12 lessons completed"
        link "Details" href="#details"
`;

let temp;
beforeAll(() => {
  temp = mkdtempSync(join(tmpdir(), 'exact-label-parts-'));
  mkdirSync(join(temp, 'app'));
  copyFileSync(parts, join(temp, 'app/parts.contract'));
  writeFileSync(join(temp, 'app/app.contract'), app);
  writeFileSync(join(temp, 'app/app.json'), JSON.stringify({ name: 'Parts', app: { id: 'dev.exact.parts', name: 'Parts' } }));
});
afterAll(() => rmSync(temp, { recursive: true, force: true }));

/** Each row's symbol and title edges from its leading side, and the line boxes of the title. */
const rows = (page, id) => page.evaluate(id => {
  const box = document.querySelector(`[data-testid="${id}"]`);
  const [outer, rtl] = [box.getBoundingClientRect(), getComputedStyle(box).direction === 'rtl'];
  const lead = r => rtl ? outer.right - r.right : r.left - outer.left;
  return [...box.firstElementChild.children].map(row => {
    const [icon, title] = [...row.querySelectorAll('[aria-hidden=true]')].slice(0, 1).concat(row.lastElementChild);
    const range = document.createRange();
    range.selectNodeContents(title);
    const symbol = icon.getBoundingClientRect();
    return { icon: lead(symbol), width: symbol.width, lines: [...range.getClientRects()].map(lead) };
  });
}, id);

test('titles line up, and the link in a group takes the focus', async () => {
  const browser = await suiteBrowser();
  try {
    const page = await publishedPage(join(temp, 'app'), join(temp, 'site'), browser);
    expect(await page.locator('script').count()).toBe(0);
    expect(scriptIn(join(temp, 'site'), '**/*.{js,mjs,wasm}')).toBeUndefined();
    for (const [id, width, gap] of [['ltr', 22.64, 8.36], ['rtl', 22.64, 8.36], ['set', 28, 0]]) {
      const read = await rows(page, id);
      expect(read.map(r => r.lines.length > 1)).toEqual([false, false, true]);
      for (const row of read) {
        expect(row.icon).toBeCloseTo(0, 1);
        expect(row.width).toBeCloseTo(width, 1);
        for (const line of row.lines) expect(Math.abs(line - width - gap)).toBeLessThan(0.1);
      }
    }
    const group = page.getByRole('group', { name: 'Lessons completed over the last week' });
    const heading = group.getByRole('heading', { level: 3 });
    const { height, line } = await heading.evaluate(n => ({ height: n.offsetHeight, line: parseFloat(getComputedStyle(n).fontSize) }));
    expect(height).toBeGreaterThan(2 * line);
    expect(await group.getByRole('img', { name: 'Lessons a day' }).count()).toBe(1);
    expect(await group.evaluate(n => getComputedStyle(n).backgroundColor)).not.toBe('rgba(0, 0, 0, 0)');
    await page.keyboard.press('Tab');
    expect(await page.evaluate(() => document.activeElement.textContent)).toBe('Details');
    await page.keyboard.press('Enter');
    expect(new URL(page.url()).hash).toBe('#details');
    expect(await page.locator('[role=list], [role=listitem]').count()).toBe(0);
  } finally { await browser.close(); }
}, 120000);
