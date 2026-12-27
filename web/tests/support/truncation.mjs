// `truncationchange` against the lines that a browser draws.
import { expect, test } from 'bun:test';
import { suiteBrowser } from '../../../tools/browser/launch.mjs';

const source = `component App:
  state meaning = "one two three four"
  state reports = ""
  state path = ""
  state wide = false
  state small = false
  state shown = true
  action cut(truncated: bool):
    reports = \`\${reports}\${truncated},\`
  action ended(truncated: bool):
    path = \`\${path}\${truncated},\`
  action lengthen:
    meaning = "one two three four five six seven"
  action widen:
    wide = !wide
  action shrink:
    small = !small
  action hide:
    shown = !shown
  view:
    column:
      if shown:
        text meaning testId="meaning" font-family="monospace" font-size=(small ? 8 : 16) line-height=(small ? 2 : 1) width=(wide ? 400 : 120) height=44 padding=6 box-sizing="border-box" line-clamp=2 truncationchange=cut
      text "lessons/01" testId="path" font-family="monospace" font-size=16 width=(wide ? 400 : 60) white-space="nowrap" overflow="hidden" text-overflow="ellipsis" truncationchange=ended
      text reports testId="reports"
      text path testId="path-reports"
      button "Lengthen" press=lengthen
      button "Widen" press=widen
      button "Shrink" press=shrink
      button "Hide" press=hide
`;

const hidden = `component App:
  state reports = ""
  state mounted = true
  state shown = false
  action record(cut: bool):
    reports = \`\${reports}\${cut},\`
  action show:
    shown = true
  action toggle:
    mounted = !mounted
  view:
    column:
      if mounted:
        column display=(shown ? "block" : "none"):
          p "one two three four" testId="label" width=110 font-size=16 font-family="monospace" line-height=1.25 white-space="pre" overflow="hidden" text-overflow="ellipsis" truncationchange=record
      text reports testId="log"
      button "Show" press=show
      button "Toggle" press=toggle
`;

async function hiddenLabel(page, url, settled) {
  await page.addInitScript(() => {
    const watching = new Set();
    window.watching = () => watching.size;
    // An initially hidden box can mount without a resize or any later DOM mutation.
    const afterMount = run => (...args) => { if (window.mounted) run(...args); };
    window.ResizeObserver = class extends ResizeObserver {
      constructor(run) { super(afterMount(run)); }
    };
    window.MutationObserver = class extends MutationObserver {
      constructor(run) { super(afterMount(run)); }
      observe(node, options) {
        if (node === document.documentElement && options.subtree) watching.add(this);
        super.observe(node, options);
      }
      disconnect() {
        watching.delete(this);
        super.disconnect();
      }
    };
  });
  await page.goto(url.href);
  const press = name => page.getByRole('button', {name}).click();
  let log = 'false,';
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => resolve())));
  expect(await page.getByTestId('log').textContent()).toBe(log);
  await page.evaluate(() => { window.mounted = true; });
  await press('Show');
  log += 'true,';
  await settled(page, 'log', log);
  for (const [css, cut] of [
    ['white-space:nowrap!important;overflow:visible!important', false],
    ['overflow:hidden!important', true],
    ['white-space:normal!important;display:-webkit-box!important;-webkit-box-orient:vertical;-webkit-line-clamp:2;height:40px', false],
    ['height:20px', true],
  ]) {
    await page.addStyleTag({content: `[data-testid=label]{${css}}`});
    log += `${cut},`;
    await settled(page, 'log', log);
  }
  await press('Toggle');
  await page.getByTestId('label').waitFor({state: 'detached'});
  expect(await page.evaluate(() => window.watching())).toBe(0);
  await press('Toggle');
  await settled(page, 'log', log + 'true,');
  await page.getByTestId('label').dispatchEvent('exact-retire', {bubbles: true});
  expect(await page.evaluate(() => window.watching())).toBe(0);
}

export function registerTruncation(publish, visit, settled) {
  for (const engine of ['chromium', 'firefox', 'webkit']) {
    test(`a text says when words are cut from a box that keeps its size in ${engine}`, async () => {
      const html = publish(`truncation-${engine}`, source, false);
      const browser = await suiteBrowser(engine);
      try {
        await visit(html, async (page, url) => {
          await page.goto(url.href);
          const box = () => page.getByTestId('meaning').evaluate(n => [n.offsetWidth, n.offsetHeight]);
          const press = name => page.getByRole('button', { name }).click();
          await settled(page, 'reports', 'false,');
          await settled(page, 'path-reports', 'true,');
          expect(await box()).toEqual([120, 44]);
          await press('Lengthen');
          await settled(page, 'reports', 'false,true,');
          expect(await box()).toEqual([120, 44]);
          await press('Widen');
          await settled(page, 'reports', 'false,true,false,');
          await settled(page, 'path-reports', 'true,false,');
          await press('Widen');
          await settled(page, 'reports', 'false,true,false,true,');
          await press('Shrink');
          await settled(page, 'reports', 'false,true,false,true,false,');
          expect(await box()).toEqual([120, 44]);
          await press('Hide');
          await press('Hide');
          await settled(page, 'reports', 'false,true,false,true,false,false,');
        }, undefined, browser);
        const hiddenPage = publish(`hidden-${engine}`, hidden, false);
        await visit(hiddenPage, (page, url) => hiddenLabel(page, url, settled), undefined, browser);
      } finally {
        await browser.close();
      }
    });
  }
}
