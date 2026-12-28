import {expect, test} from 'bun:test';

export function registerHeldPress({browserEngines, drive, engineBrowser, expectReject, mode, publish, seed, text}) {
  const source = `component App:
  state locked = false
  state heard = ""
  action toggle:
    locked = !locked
  action tap(id: string):
    heard = heard + id
  view:
    column:
      button "Keep" press=tap("B") testId="b"
      if locked:
        button "Confirm" press=tap("C") testId="confirm"
      button "Remove" press=tap("A") destructive=true disabled=locked testId="a"
      button "Toggle" press=toggle testId="toggle"
      text heard testId="log"
      input testId="field" aria-label="Name"
      text "Selection" testId="word"
      link "Follow" href="https://example.org/" testId="link"
`;
  for (const engine of browserEngines.filter(e => e !== 'firefox')) {
    test(`${mode} ${engine} a held touch cannot focus or press a replacement button`, async () => {
      const app = publish('held-swap', mode, source.replace(' disabled=locked', ''));
      const touch = async page => {
        const a = page.getByTestId('a');
        await a.evaluate(n => n.onpointerdown = () => {
          document.querySelector('[data-testid=toggle]').click();
          document.querySelector('[data-testid=b]').focus();
        });
        await a.tap();
        expect(await page.evaluate(() => document.activeElement.dataset.testid), 'focus after release').toBe('b');
        expect(await text(page, 'log')).toBe('');
        await page.keyboard.press('Space');
        expect(await text(page, 'log')).toBe('B');
        await page.getByTestId('confirm').tap();
        expect(await text(page, 'log')).toBe('BC');
      };
      const run = (mutate, site = app) => drive(engineBrowser(engine), site, touch, mutate, undefined, {hasTouch:true});
      await run(undefined, publish('held', mode, source));
      await run();
      await expectReject(() => run(html => seed(html, "'pointerdown','mousedown'", "'pointerdown'")), 'focus after release');
    });
    test(`${mode} ${engine} held button tracking leaves native gestures alone`, async () => {
      await drive(engineBrowser(engine), publish('held', mode, source), async page => {
        if (engine === 'chromium') {
          const {x,y} = await page.getByTestId('word').boundingBox();
          const cdp = await page.context().newCDPSession(page);
          await cdp.send('Input.synthesizeTapGesture', {x:x+20, y:y+9, duration:850, gestureSourceType:'touch'});
          expect(await page.evaluate(() => String(getSelection()))).toBe('Selection');
        }
        await page.getByTestId('field').tap();
        await page.keyboard.type('abc');
        expect(await page.getByTestId('field').inputValue()).toBe('abc');
        await page.route('https://example.org/', route => route.fulfill({body:'followed'}));
        await page.getByTestId('link').tap();
        await page.waitForURL('https://example.org/');
      }, undefined, undefined, {hasTouch:true, isMobile:true});
    });
    test(`${mode} ${engine} disabling a held button cancels only its own press`, async () => {
      const mouse = async page => {
        const toggle = () => page.getByTestId('toggle').evaluate(n => n.click());
        const a = page.getByTestId('a');
        for (const button of [a, page.getByTestId('b')]) {
          await button.hover();
          await page.mouse.down();
          await toggle();
          expect(await a.isDisabled()).toBe(true);
          await toggle();
          await page.mouse.up();
        }
        expect(await text(page, 'log'), 'held mouse').toBe('B');
        await a.click();
        await a.press('Enter');
        expect(await text(page, 'log')).toBe('BAA');
      };
      const run = mutate => drive(engineBrowser(engine), publish('held', mode, source), mouse, mutate);
      await run();
      await expectReject(() => run(html => seed(html, "['disabled']", "['unused']")), 'held mouse');
    });
  }
}
