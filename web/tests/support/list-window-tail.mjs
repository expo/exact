import { expect, test } from 'bun:test';
import { rejectionMessage } from './differential.mjs';

export function registerTailCases({ withPage, fill, frames, scroll, seed }) {
  async function appendAtEnd(page, follows = true) {
    const atBottom = index => page.getByTestId('list').evaluate((port, index) => {
      const row = port.querySelector('[data-testid="row-' + index + '"]');
      return !!row && Math.abs(port.getBoundingClientRect().bottom -
        row.getBoundingClientRect().bottom) * devicePixelRatio <= 1;
    }, index);
    const append = () => page.getByTestId('append').evaluate(button => button.click());
    await fill(page, 84);
    await frames(page);
    const list = page.getByTestId('list');
    expect(await list.evaluate(n => n.scrollTop), 'follow alone opens at the first row').toBe(0);
    // Mount the last rows, then use the end measured from their actual heights.
    for (let i = 0; i < 2; i++) {
      await scroll(page, 'element', 1e6);
      await frames(page);
    }
    expect(await atBottom(83), 'reached the last measured row').toBe(true);
    await append();
    await frames(page);
    expect(await atBottom(follows ? 95 : 83), follows ?
      'append follows the new last row' : 'append keeps the old last row').toBe(true);

    await scroll(page, 'element', 220);
    await frames(page);
    const row = page.getByTestId('row-3');
    const y = () => row.evaluate(n => n.getBoundingClientRect().top);
    const before = await y();
    await append();
    await frames(page);
    expect(await y(), 'append holds the reader’s place away from the end').toBe(before);
  }

  for (const mode of ['release', 'development']) test(mode + ' follows an appended page only at the end of an opted-in list', async () => {
    for (const [selection, follows] of [['-variable-tail', true], ['-variable', false]]) {
      await withPage('element', mode, page => appendAtEnd(page, follows), selection, undefined, '', 2);
    }
  });

  test('ignoring a pinned end fails the append check', async () => {
    seed('element', 'release', 'ignore-tail', 'return pinned?end:normal;', 'return normal;', '-variable-tail');
    expect(await rejectionMessage(withPage('element', 'release', appendAtEnd, '-ignore-tail')))
      .toMatch('append follows the new last row');
  });
}
