import { expect, test } from 'bun:test';
import { suiteBrowser } from '../../../scripts/agent-launch.mjs';

export function registerScrollbarLayoutTests({ visit }) {
  test('the sidebar list ends its items where the tabs end while its scrollbar takes space', async () => {
    const chrome = await suiteBrowser('chromium', { ignoreDefaultArgs: ['--hide-scrollbars'] });
    try {
      const page = await chrome.newPage({ viewport: { width: 1440, height: 900 } });
      for (const path of ['/modules', '/recipes/website']) {
        await visit(page, path);
        await page.waitForFunction(() => {
          const list = document.querySelector('[data-testid="sidebar-list"]');
          const middle = box => (box.top + box.bottom) / 2;
          const offset = middle(list.querySelector('[aria-current="page"]').getBoundingClientRect()) - middle(list.getBoundingClientRect());
          const revealed = Math.abs(offset) < 2;
          const clampedAtTop = offset < 0 && list.scrollTop === 0;
          const clampedAtBottom = offset > 0 && list.scrollTop >= list.scrollHeight - list.clientHeight - 1;
          return revealed || clampedAtTop || clampedAtBottom;
        });
        const edges = await page.evaluate(() => {
          const list = document.querySelector('[data-testid="sidebar-list"]');
          const right = element => Math.round(element.getBoundingClientRect().right * 10) / 10;
          return {
            scrollbar: list.offsetWidth - list.clientWidth,
            item: right(list.querySelector('[aria-current="page"]')),
            tabs: right(document.querySelector('[data-testid="tab-reference"]')),
            scrollLeft: list.scrollLeft,
          };
        });
        expect([path, edges.scrollbar > 0]).toEqual([path, true]);
        expect([path, edges.item, edges.scrollLeft]).toEqual([path, edges.tabs, 0]);
      }
    } finally {
      await chrome.close();
    }
  });

  test('a page keeps its frame and text in place whether it scrolls and while a dialog locks its scroll', async () => {
    const chrome = await suiteBrowser('chromium', { ignoreDefaultArgs: ['--hide-scrollbars'] });
    try {
      const page = await chrome.newPage({ viewport: { width: 1440, height: 900 } });
      const edges = () => page.evaluate(() => ({
        scrolls: document.documentElement.scrollHeight > document.documentElement.clientHeight,
        frame: document.querySelector('[data-testid="page-frame"]').getBoundingClientRect().right,
        title: document.querySelector('h1').getBoundingClientRect().left,
      }));
      await visit(page, '/reference/contract-grammar');
      const short = await edges();
      await visit(page, '/reference/contract-grammar/built-in-tags');
      const long = await edges();
      expect([short.scrolls, long.scrolls]).toEqual([false, true]);
      expect([long.frame, long.title]).toEqual([short.frame, short.title]);
      await page.click('[data-testid="search-open"]');
      await page.waitForFunction(() => document.documentElement.hasAttribute('data-exact-scroll-locked'));
      expect(await edges()).toEqual(long);
    } finally {
      await chrome.close();
    }
  });
}
