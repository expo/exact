import { expect, test } from 'bun:test';

export function registerFragmentLinkTests({ visit, withPage, headingInView }) {
  test('a table-of-contents link smooth-scrolls the article to its heading and respects reduced motion', async () => {
    const sampleScroll = async (page, trigger) => {
      await page.evaluate(() => {
        const start = Math.round(scrollY);
        window.__scrollSamples = [start];
        window.__scrollDone = new Promise(resolve => {
          const onScroll = () => window.__scrollSamples.push(Math.round(scrollY));
          const onEnd = () => {
            // `syncTarget`'s instant restore fires an initial `scrollend` at `start` before the scroll moves.
            if (Math.round(scrollY) === start) return;
            removeEventListener('scroll', onScroll);
            removeEventListener('scrollend', onEnd);
            window.__scrollSamples.push(Math.round(scrollY));
            resolve();
          };
          addEventListener('scroll', onScroll, { passive: true });
          addEventListener('scrollend', onEnd, { passive: true });
        });
      });
      await trigger();
      await page.evaluate(() => window.__scrollDone);
      return page.evaluate(() => {
        const samples = window.__scrollSamples.filter((y, i, all) => i === 0 || y !== all[i - 1]);
        const hash = location.hash;
        return {
          samples,
          hash,
          targetId: document.querySelector(':target')?.id ?? null,
          activeId: document.activeElement?.id ?? null,
          activeOutline: document.activeElement ? getComputedStyle(document.activeElement).outlineStyle : null,
        };
      });
    };

    await withPage({}, async page => {
      await visit(page, '/docs/recipes/website');
      const before = await page.getByTestId('h-a-deep-link').boundingBox();
      expect(before.y).toBeGreaterThan(900);
      const link = page.locator('[data-testid="toc"] a[href="/docs/recipes/website#a-deep-link"]');

      const first = await sampleScroll(page, () => link.click());
      expect(first.samples[0]).toBe(0);
      expect(first.samples.at(-1)).toBeGreaterThan(500);
      expect(first.samples.filter(y => y > first.samples[0] && y < first.samples.at(-1)).length).toBeGreaterThan(2);
      expect(first.samples).toEqual([...first.samples].sort((a, b) => a - b));
      expect([first.hash, first.targetId, first.activeId, first.activeOutline]).toEqual(['#a-deep-link', 'a-deep-link', 'a-deep-link', 'none']);
      await headingInView(page);

      // Scrolling away and clicking the same TOC item still smooth-scrolls back to its heading.
      await page.evaluate(() => window.scrollTo({ top: 0, behavior: 'instant' }));
      await page.waitForFunction(() => scrollY === 0);
      const repeat = await sampleScroll(page, () => link.click());
      expect(repeat.samples[0]).toBe(0);
      expect(repeat.samples.at(-1)).toBe(first.samples.at(-1));
      expect(repeat.samples.filter(y => y > 0 && y < repeat.samples.at(-1)).length).toBeGreaterThan(2);

      await page.goBack();
      await page.waitForFunction(() => location.hash === '' && scrollY === 0);
    });

    await withPage({ reducedMotion: 'reduce' }, async page => {
      await visit(page, '/docs/recipes/website');
      const link = page.locator('[data-testid="toc"] a[href="/docs/recipes/website#a-deep-link"]');
      const instant = await sampleScroll(page, () => link.click());
      expect(instant.samples.length).toBe(2);
      expect(instant.samples[0]).toBe(0);
      expect(instant.samples[1]).toBeGreaterThan(500);
      expect([instant.hash, instant.targetId, instant.activeId, instant.activeOutline]).toEqual(['#a-deep-link', 'a-deep-link', 'a-deep-link', 'none']);
      await headingInView(page);
    });
  });

  test('a deep page resolves and follows its table-of-contents and permalink links with a query', () => withPage({}, async page => {
    const start = '/docs/reference/developer/generate-typescript-data-source-types?utm=x';
    await visit(page, start);
    const toc = page.getByTestId('toc').getByRole('link', { name: 'Notifications', exact: true });
    const permalink = page.getByTestId('h-push').locator('..').getByRole('link', { name: 'Link to this section' });
    expect(await toc.evaluate(a => [a.getAttribute('href'), a.dataset.exactHref])).toEqual([`${start}#notifications`, '#notifications']);
    expect(await permalink.evaluate(a => [a.getAttribute('href'), a.dataset.exactHref])).toEqual([`${start}#push`, '#push']);
    await page.evaluate(() => { globalThis.sameDoc = true; });
    const inView = id => page.waitForFunction(testId => {
      const box = document.querySelector(`[data-testid="${testId}"]`).getBoundingClientRect();
      return box.top >= 0 && box.bottom <= innerHeight;
    }, id);
    await toc.click();
    await inView('h-notifications');
    expect(await page.evaluate(() => [globalThis.sameDoc, location.pathname + location.search + location.hash])).toEqual([true, `${start}#notifications`]);
    await permalink.click();
    await inView('h-push');
    expect(await page.evaluate(() => [globalThis.sameDoc, location.pathname + location.search + location.hash])).toEqual([true, `${start}#push`]);
    await page.goBack();
    await page.waitForFunction(() => location.hash === '#notifications');
    await page.goBack();
    await page.waitForFunction(() => location.hash === '');
    expect(await page.evaluate(() => [globalThis.sameDoc, location.pathname + location.search + location.hash])).toEqual([true, start]);
  }));
}
