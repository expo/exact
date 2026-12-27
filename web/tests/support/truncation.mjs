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
      } finally {
        await browser.close();
      }
    });
  }
}
