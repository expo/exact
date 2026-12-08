import { expect, test } from 'bun:test';

export function registerSidebarShadowTests({ visit, withPage }) {
  test('the shadow under the sidebar tabs shows only while the list under them is scrolled', () => withPage({}, async page => {
    const read = () => page.evaluate(() => {
      const list = document.querySelector('[data-testid="sidebar"]').parentElement;
      return { scrolled: list.scrollTop > 0, shadow: Number(getComputedStyle(document.querySelector('[data-testid="tabs-shadow"]')).opacity) };
    });
    const settled = () => page.waitForFunction(() => {
      const list = document.querySelector('[data-testid="sidebar"]').parentElement;
      return Number(getComputedStyle(document.querySelector('[data-testid="tabs-shadow"]')).opacity) === (list.scrollTop > 0 ? 1 : 0);
    });
    const scrollList = async top => {
      await page.evaluate(top => { document.querySelector('[data-testid="sidebar"]').parentElement.scrollTop = top; }, top);
      await settled();
      return read();
    };

    await visit(page, '/');
    expect(await read()).toEqual({ scrolled: false, shadow: 0 });
    expect(await scrollList(120)).toEqual({ scrolled: true, shadow: 1 });
    expect(await scrollList(0)).toEqual({ scrolled: false, shadow: 0 });

    await visit(page, '/recipes/website');
    await page.waitForFunction(() => document.querySelector('[data-testid="sidebar"]').parentElement.scrollTop > 0);
    await settled();
    expect(await read()).toEqual({ scrolled: true, shadow: 1 });
    await page.getByTestId('tab-home').click();
    await page.waitForURL(url => !url.pathname.startsWith('/recipes/'));
    await settled();
  }));
}
