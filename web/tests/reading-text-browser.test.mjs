import {afterAll, beforeAll, describe, expect, test} from 'bun:test';
import {mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {publishedPage, until, webPublisher} from './support/browser.mjs';

// 志 and 承 stand side by side, and their readings are far wider than they are.
const contract = `use { reading-text, ReadingRun, ReadingSpan } from "local/reading-text"

component App:
  state shown: string[] = []
  state picked: string[4] = []
  state width = 340
  state broken = false
  derive sentence = [
    ReadingRun(id="tomorrow", base="明日", reading=some("あした"), spans=[]),
    ReadingRun(id="topic", base="は", reading=none, spans=[]),
    ReadingRun(id="tokyo", base="東京", reading=some("とうきょう"), spans=[
      ReadingSpan(id="capital", start=1, end=2),
      ReadingSpan(id="east", start=0, end=1),
    ]),
    ReadingRun(id="go", base="に行きます。", reading=none, spans=[]),
  ]
  derive more = [
    ReadingRun(id="today", base="今日", reading=some("きょう"), spans=[]),
    ReadingRun(id="will", base="志", reading=some("こころざし"), spans=[]),
    ReadingRun(id="hear", base="承", reading=some("うけたまわ"), spans=[]),
    ReadingRun(id="eat", base="食", reading=some("た"), spans=[]),
    ReadingRun(id="eats", base="べる。", reading=none, spans=[]),
  ]
  derive emoji = [ReadingRun(id="tea", base="🍵茶", reading=some("ちゃ"), spans=[ReadingSpan(id="half", start=1, end=3)])]
  action reveal:
    shown = ["tomorrow", "tokyo", "today", "will", "hear", "eat"]
  action narrow:
    width = 90
  action open(id: string):
    picked = picked.concat([id])
  action break:
    broken = true
  view:
    column width=width font-size=20:
      reading-text testId="sentence" runs=sentence revealed=shown scale=0.45 activated=open width="100%" min-height=1
      reading-text testId="more" runs=more revealed=shown width="100%" min-height=1
      if broken:
        reading-text testId="emoji" runs=emoji revealed=shown activated=open width="100%" min-height=1
      button "Reveal" press=reveal
      button "Narrow" press=narrow
      button "Break" press=break
      text picked.join(" ") testId="picked"
`;

let root;
beforeAll(() => {
  root = mkdtempSync(join(tmpdir(), 'exact-reading-text-'));
  writeFileSync(join(root, 'app.json'), '{"app":{"id":"test.reading","name":"Reading"}}');
  writeFileSync(join(root, 'app.contract'), contract);
  const install = Bun.spawnSync([webPublisher(process.env.EXACT_BIN), 'module', 'install', 'reading-text'], {cwd: root});
  expect(install.exitCode, install.stdout.toString()).toBe(0);
});
afterAll(() => rmSync(root, {recursive: true, force: true}));

/** The em boxes of each base and reading, by line, and the text that is selected. */
const layout = page => page.evaluate(() => {
  const boxes = (node, keep) => {
    const texts = document.createTreeWalker(node, NodeFilter.SHOW_TEXT), found = [];
    while (texts.nextNode()) {
      if (!!texts.currentNode.parentElement.closest('rt') !== keep) continue;
      const range = document.createRange(), size = parseFloat(getComputedStyle(texts.currentNode.parentElement).fontSize);
      range.selectNodeContents(texts.currentNode);
      for (const {left, right, top, bottom} of range.getClientRects()) {
        // A font's ascent and descent reach past the em square that holds a character.
        const middle = (top + bottom) / 2;
        found.push({left, right, top: middle - size / 2, bottom: middle + size / 2});
      }
    }
    return found;
  };
  const views = [...document.querySelectorAll('p:has(> ruby)')];
  return {
    bases: views.flatMap(view => boxes(view, false)),
    readings: views.flatMap(view => boxes(view, true)),
    heights: views.map(view => view.getBoundingClientRect().height),
    scroll: scrollY,
    selected: getSelection().toString(),
  };
});

const overlap = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 &&
  Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;

const engine = process.env.EXACT_WINDOW_BROWSER ?? 'chromium';
describe(engine, () => {
  let browser, page;
  const errors = [];
  beforeAll(async () => {
    browser = await suiteBrowser(engine);
    page = await publishedPage(root, join(root, 'site-' + engine), browser);
    page.on('console', async message => {
      // Firefox gives an error's text only as its value.
      if (message.type() === 'error') for (const value of message.args()) errors.push(await value.evaluate(error => String(error)));
    });
    await page.locator('rt').nth(5).waitFor({state: 'attached'});
  }, 60000);
  afterAll(() => browser?.close());
  const picked = text => page.getByTestId('picked').and(page.getByText(text, {exact: true})).waitFor();

  test('a reveal keeps the lines, the selection and the scroll position', async () => {
    await page.setViewportSize({width: 400, height: 120});
    await page.getByText('Narrow').click();
    await page.waitForFunction(() => document.querySelector('p:has(> ruby)').getBoundingClientRect().width === 90);
    await page.evaluate(() => {
      const [first, second] = document.querySelectorAll('p:has(> ruby)');
      window.kept = first.querySelector('ruby');
      getSelection().setBaseAndExtent(kept.firstChild, 1, second.querySelector('ruby').firstChild, 1);
      scrollTo(0, 40);
    });
    const hidden = await layout(page);
    expect(hidden.scroll).toBe(40);
    expect(hidden.bases.length).toBeGreaterThan(8);
    expect(await page.getByTestId('sentence').ariaSnapshot()).not.toContain('とうきょう');
    await page.evaluate(() => [...document.querySelectorAll('button')].find(b => b.textContent === 'Reveal').click());
    await page.waitForFunction(() => getComputedStyle(document.querySelector('rt')).visibility === 'visible');
    expect(await layout(page)).toEqual(hidden);
    expect(await page.evaluate(() => kept === document.querySelector('ruby'))).toBe(true);
    expect(await page.getByTestId('sentence').ariaSnapshot()).toContain('とうきょう');
  });

  test('a reading stays clear of its neighbors and of the line above', async () => {
    const {bases, readings} = await layout(page);
    expect(readings.length).toBeGreaterThanOrEqual(6);
    for (const [i, reading] of readings.entries()) {
      for (const other of [...bases, ...readings.slice(i + 1)]) {
        expect(overlap(reading, other), JSON.stringify([reading, other])).toBe(false);
      }
    }
    const sizes = await page.locator('rt').evaluateAll(all => all.map(rt => parseFloat(getComputedStyle(rt).fontSize)));
    expect(sizes.map(size => size.toFixed(1))).toEqual(['9.0', '9.0', '10.0', '10.0', '10.0', '10.0']);
  });

  test('a click or a key sends the span, and a drag across it copies the base text once', async () => {
    await page.setViewportSize({width: 400, height: 600});
    const capital = page.getByRole('button', {name: '京', exact: true});
    // The person can have the sentence selected.
    await page.getByTestId('sentence').evaluate(node => getSelection().selectAllChildren(node));
    await capital.click();
    await picked('capital');
    await page.getByRole('button', {name: '東', exact: true}).press('Enter');
    await picked('capital east');

    const [from, to] = await page.evaluate(() => {
      const line = document.querySelector('p:has(> ruby)');
      const at = (node, end) => {
        const range = document.createRange();
        range.selectNodeContents(node);
        const box = [...range.getClientRects()].at(end ? -1 : 0);
        return [end ? box.right - 1 : box.left + 1, (box.top + box.bottom) / 2];
      };
      return [at(line.firstChild.firstChild, false), at(line.lastChild.lastChild, true)];
    });
    await page.evaluate(() => getSelection().removeAllRanges());
    await page.mouse.move(...from);
    await page.mouse.down();
    await page.mouse.move(...to, {steps: 8});
    await page.mouse.up();
    await page.keyboard.press('ControlOrMeta+c');
    await page.evaluate(() => document.body.append(document.createElement('textarea')));
    await page.locator('textarea').focus();
    await page.keyboard.press('ControlOrMeta+v');
    expect(await page.locator('textarea').inputValue()).toBe('明日は東京に行きます。');
    await page.locator('textarea').evaluate(field => field.remove());

    // A drag inside one span ends in a click on it.
    const box = await capital.boundingBox();
    await page.mouse.move(box.x + 3, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width - 3, box.y + box.height / 2, {steps: 4});
    await page.mouse.up();
    expect(await page.evaluate(() => getSelection().toString())).toBe('京');
    await page.evaluate(() => getSelection().removeAllRanges());
    await page.getByRole('button', {name: '東', exact: true}).press(' ');
    await picked('capital east east');
  });

  test('a span that cuts a character is refused by name', async () => {
    await page.getByText('Break').click();
    await page.getByText('View unavailable. Retry').waitFor();
    await until(() => errors.length, 'error');
    expect(errors.join('\n')).toContain('Span "half" of run "tea" covers 1 to 3');
  });
});
