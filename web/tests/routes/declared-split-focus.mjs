import assert from 'node:assert/strict';

/** Which pane has the focus after a link in the list opens a detail. */
export function declaredSplitFocusTests({ regressionTest, engines, fillFilter, frames }) {
  regressionTest('split-focus', 900, 'yields the next key to detail autofocus', async (page, url) => {
    await fillFilter(page, url, 'edit');
    await page.keyboard.press('Enter');
    await page.keyboard.press('x');
    await frames(page);
    const draft = page.getByLabel('Draft');
    assert.equal(await draft.inputValue(), 'x');
    assert.ok(await draft.evaluate(node => node.matches(':focus')));
    assert.equal(await page.getByTestId('saved').textContent(), '1');
  }, engines);

  regressionTest('split-focus', 900, 'waits a frame when a sheet covers the list', async (page, url) => {
    const field = await fillFilter(page, new URL('/detail', url), 'ab');
    await field.evaluate(node => node.addEventListener('blur', () => {
      requestAnimationFrame(() => { window.beforeArrival = document.activeElement.tagName; });
    }, { once: true }));
    await page.keyboard.press('Enter');
    await frames(page);
    assert.equal(await page.evaluate(() => window.beforeArrival), 'BODY');
    assert.ok(await page.getByTestId('sheet').evaluate(node => node === document.activeElement));
  }, engines);

  regressionTest('split-focus', 900, 'keeps a focus choice made during arrival', async (page, url) => {
    const field = await fillFilter(page, url, 'reply');
    await page.keyboard.press('Enter');
    await page.keyboard.press('x');
    await frames(page);
    assert.equal(await page.getByLabel('Reply').inputValue(), 'x');
    assert.equal(await field.inputValue(), 'reply');
    assert.equal(await page.getByTestId('saved').textContent(), '1');
  }, engines);

  regressionTest('split-focus', 900, 'respects changes before restoring the filter', async (page, url) => {
    for (const [change, target] of [
      ['focus', 'button'],
      ['overlay', 'body'],
      ['navigate', '[data-testid=next]'],
      ['off', '[data-testid=detail]'],
    ]) {
      const field = await fillFilter(page, url, change);
      await field.evaluate((node, change) => node.addEventListener('blur', () => queueMicrotask(() => {
        const button = document.querySelector('[data-testid=detail] button');
        if (change === 'focus') button.focus();
        if (change === 'overlay') document.querySelector('[popover]').showPopover();
        if (change === 'navigate') button.click();
      }), { once: true }), change);
      await page.keyboard.press('Enter');
      await frames(page);
      assert.ok(await page.evaluate(selector => document.activeElement.matches(selector), target), change);
      assert.equal(await page.getByTestId('saved').textContent(), '1');
    }
  }, engines);
}
