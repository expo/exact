import { expect, test } from 'bun:test';
import { pollUntil, suiteBrowser } from '../../../scripts/agent-launch.mjs';

const classicScrollbars = { args: ['--disable-features=OverlayScrollbar'], ignoreDefaultArgs: ['--hide-scrollbars'] };

export function registerScrollbarLayoutTests({ visit }) {
  test('the sidebar list ends its items where the tabs end while its scrollbar takes space', async () => {
    const chrome = await suiteBrowser('chromium', classicScrollbars);
    try {
      const page = await chrome.newPage({ viewport: { width: 1440, height: 900 } });
      for (const path of ['/modules', '/recipes/website']) {
        await visit(page, path);
        await page.waitForFunction(() => {
          const list = document.querySelector('[data-testid="sidebar-list"]');
          const current = list?.querySelector('[aria-current="page"]');
          if (!current) return false;
          const middle = box => (box.top + box.bottom) / 2;
          const offset = middle(current.getBoundingClientRect()) - middle(list.getBoundingClientRect());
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

  test('the setup header shows tabs without a scrollbar above 640px, and a dropdown that fits its labels at 640px and below', async () => {
    const chrome = await suiteBrowser('chromium', classicScrollbars);
    try {
      const page = await chrome.newPage();
      for (const width of [1440, 641]) {
        await page.setViewportSize({ width, height: 900 });
        await visit(page, '/');
        const strip = await page.evaluate(() => {
          const tablist = document.querySelector('[data-testid="setup"] [role="tablist"]');
          const bottom = element => element.getBoundingClientRect().bottom;
          const active = tablist.querySelector('[aria-selected="true"]');
          return {
            dropdown: document.querySelector('[data-testid="setup-select"]').checkVisibility(),
            bars: [tablist.offsetWidth - tablist.clientWidth, tablist.offsetHeight - tablist.clientHeight],
            overflows: [tablist.scrollWidth > tablist.clientWidth, tablist.scrollHeight > tablist.clientHeight],
            underlineClipped: bottom(active) - bottom(tablist) >= 0.5,
            underlineOffHairline: Math.abs(bottom(active) - bottom(tablist.parentElement)) >= 0.5,
          };
        });
        expect([width, strip]).toEqual([width, {
          dropdown: false,
          bars: [0, 0],
          overflows: [false, false],
          underlineClipped: false,
          underlineOffHairline: false,
        }]);
      }
      for (const width of [640, 320]) {
        await page.setViewportSize({ width, height: 900 });
        await visit(page, '/');
        const picker = await page.evaluate(() => {
          const select = document.querySelector('[data-testid="setup-select"]');
          const style = getComputedStyle(select);
          const context = document.createElement('canvas').getContext('2d');
          context.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
          const room = select.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
          const textEnd = select.getBoundingClientRect().right - parseFloat(style.paddingRight);
          return {
            tabs: document.querySelector('[data-testid="setup"] [role="tablist"]').checkVisibility(),
            options: [...select.options].map(option => option.text),
            labelsFit: [...select.options].every(option => context.measureText(option.text).width <= room),
            chevronClearOfLabel: select.nextElementSibling.getBoundingClientRect().left >= textEnd,
          };
        });
        expect([width, picker]).toEqual([width, { tabs: false, options: ['Agent prompt', 'CLI', 'Web & native'], labelsFit: true, chevronClearOfLabel: true }]);
      }
      await page.selectOption('[data-testid="setup-select"]', 'platforms');
      await page.waitForFunction(() => document.getElementById('setup-tab-platforms').getAttribute('aria-selected') === 'true'
        && document.getElementById('setup-panel-platforms').checkVisibility()
        && !document.getElementById('setup-panel-prompt').checkVisibility());
    } finally {
      await chrome.close();
    }
  });

  test('a page keeps its frame and text in place whether it scrolls and while a dialog locks its scroll', async () => {
    const chrome = await suiteBrowser('chromium', classicScrollbars);
    try {
      const page = await chrome.newPage({ viewport: { width: 1440, height: 900 } });
      const edges = () => page.evaluate(() => ({
        scrolls: document.documentElement.scrollHeight > document.documentElement.clientHeight,
        gutter: innerWidth - document.documentElement.getBoundingClientRect().right,
        frame: document.querySelector('[data-testid="page-frame"]').getBoundingClientRect().right,
        title: document.querySelector('h1').getBoundingClientRect().left,
      }));
      await visit(page, '/reference/contract-grammar');
      const short = await edges();
      await visit(page, '/reference/contract-grammar/built-in-tags');
      const long = await edges();
      expect([short.scrolls, long.scrolls, short.gutter > 0]).toEqual([false, true, true]);
      expect([long.gutter, long.frame, long.title]).toEqual([short.gutter, short.frame, short.title]);
      await page.click('[data-testid="search-open"]');
      await page.waitForFunction(() => document.documentElement.hasAttribute('data-exact-scroll-locked'));
      expect(await edges()).toEqual(long);
      await page.keyboard.press('Escape');
      await page.waitForFunction(() => !document.documentElement.hasAttribute('data-exact-scroll-locked'));
      expect(await edges()).toEqual(long);
    } finally {
      await chrome.close();
    }
  });

  test('each breakpoint shows and enables the same chrome where a reserved gutter narrows 100vw', async () => {
    const chrome = await suiteBrowser('chromium', classicScrollbars);
    try {
      for (const width of [840, 1280]) {
        const context = await chrome.newContext({ viewport: { width, height: 900 } });
        await context.route('**/assets/scrollbar.css', async route => {
          const response = await route.fetch();
          await route.fulfill({ response, body: (await response.text()).replaceAll('::-webkit-scrollbar', '.unstyled::-webkit-scrollbar') });
        });
        const page = await context.newPage();
        await visit(page, '/reference/contract-grammar/built-in-tags');
        const read = () => page.evaluate(() => {
          const units = document.createElement('div');
          units.style.width = '100vw';
          document.body.append(units);
          const narrowed = units.getBoundingClientRect().width < innerWidth;
          units.remove();
          const usable = (selector, drawn) => {
            const element = document.querySelector(selector);
            return drawn(element.getBoundingClientRect()) !== Boolean(element.closest('[inert]'));
          };
          return {
            narrowed,
            header: usable('header', box => box.height > 1),
            sidebar: usable('[data-testid="sidebar-shown"]', box => box.width > 0),
            toc: usable('[data-testid="toc"]', box => box.width > 0),
          };
        });
        const parts = await pollUntil(read, ({ header, sidebar, toc }) => header && sidebar && toc, { bound: 3000 });
        expect([width, parts]).toEqual([width, { narrowed: true, header: true, sidebar: true, toc: true }]);
        await context.close();
      }
    } finally {
      await chrome.close();
    }
  });
}
