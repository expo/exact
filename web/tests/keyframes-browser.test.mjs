import {expect, test} from 'bun:test';
import {copyFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {resolve} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webPublisher} from './support/browser.mjs';

const root = resolve(import.meta.dir, '../..');
const unused = 'keyframes unused:\n  to opacity=0\n';
const still = `keyframes fade:
  from opacity=0 scale=1
  to opacity=1 scale="0.4 0.55"
component App:
  view:
    box width=300 height=80 testId="mark" animation="fade 1s linear both paused"
`;

const swap = `keyframes shrink:
  from scale=1 opacity=1
  to scale="0.4 0.55" opacity=0
component App:
  state calling = false
  action toggle:
    calling = !calling
  view:
    column width=340 padding=12 gap=12:
      button "Call" testId="call" press=toggle
      if calling:
        button "In call" testId="pill" width=120 height=44 press=toggle
      else:
        row width=300 height=80 testId="composer" align-items="center" gap=8 -exact-exit-animation="shrink 200ms linear both":
          text "Draft"
          button "Send" press=toggle width=56 height=32
`;

async function checkSwap(page) {
  const call = page.getByTestId('call');
  const composer = page.getByTestId('composer');
  const before = await composer.boundingBox();
  const frames = await call.evaluate(button => {
    button.click();
    const [exit] = document.getAnimations();
    exit.pause();
    const copy = exit.effect.target;
    return [0, 100, 200].map(ms => {
      exit.currentTime = ms;
      const {x, y, width, height} = copy.getBoundingClientRect();
      const send = copy.querySelector('button').getBoundingClientRect();
      return [x + width / 2, y + height / 2, width, height, send.width, send.height,
        Number(getComputedStyle(copy).opacity), copy.textContent];
    });
  });
  const expected = [[300, 80, 56, 32, 1], [210, 62, 39.2, 24.8, 0.5], [120, 44, 22.4, 17.6, 0]];
  for (const [i, frame] of frames.entries()) {
    const values = [before.x + 150, before.y + 40, ...expected[i]];
    values.forEach((v, j) => expect(frame[j]).toBeCloseTo(v, 2));
    expect(frame.at(-1)).toBe('DraftSend');
  }
  expect(await composer.count()).toBe(0);
  expect(await page.getByRole('button', {name:'Send'}).count()).toBe(0);
  await page.evaluate(() => { document.getAnimations()[0].currentTime = 0; });
  await page.getByTestId('pill').click();
  expect(await composer.count()).toBe(1);
  await page.evaluate(async () => {
    const [exit] = document.getAnimations();
    exit.finish();
    await exit.finished;
  });
  expect(await page.getByText('Draft', {exact:true}).count()).toBe(1);
  await call.evaluate(button => {
    button.click();
    document.getAnimations()[0].pause();
  });
  const draft = page.getByText('Draft', {exact:true});
  await page.emulateMedia({reducedMotion:'reduce'});
  await draft.waitFor({state:'detached'});
  await page.getByTestId('pill').click();
  await call.click();
  expect(await page.getByText('Draft', {exact:true}).count()).toBe(0);
  expect(await page.evaluate(() => document.getAnimations().length)).toBe(0);
}

const scroll = `keyframes grow:
  from scale=0.5
  to scale=1

component App:
  state on = true
  action toggle:
    on = !on
  view:
    column timeline-scope="--feed":
      button press=toggle testId="toggle":
        text "Toggle"
      scroll height=100 width=100 scroll-timeline-name="--feed" testId="scroller":
        view height=400
      view animation-range="0% 50%" animation-timeline="--feed" animation="grow 1s linear both" width=100 height=10 testId="bar"
      view animation=(on ? "grow 1s linear both" : "none") animation-timeline="--feed" animation-range="0% 50%" width=100 height=10 testId="changing"
`;

const view = `keyframes grow:
  from scale=0.5
  to scale=1

component App:
  view:
    column timeline-scope="--card":
      scroll height=100 width=100 testId="scroller":
        view height=200
        view height=100 view-timeline-name="--card" view-timeline-inset="20px" testId="card"
        view height=200
      view animation="grow 1s linear both" animation-timeline="--card" width=100 height=10 testId="bar"
`;

function barWidths(page, ids) {
  return page.evaluate(async ids => {
    await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
    return ids.map(id => document.querySelector(`[data-testid="${id}"]`).getBoundingClientRect().width);
  }, ids);
}

async function checkProgress(page, ids, samples) {
  const scroller = page.getByTestId('scroller');
  for (const [top, expected] of samples) {
    await scroller.evaluate((node, y) => { node.scrollTop = y; }, top);
    const widths = await barWidths(page, ids);
    for (const [i, id] of ids.entries()) {
      expect(widths[i], `${id} width at scrollTop ${top}`).toBeCloseTo(expected, 1);
    }
  }
}

async function checkScroll(page) {
  const ids = ['bar', 'changing'];
  // The scroller travels 300px. The range ends halfway, so both bars reach full size at 150px.
  await checkProgress(page, ids, [[0, 50], [75, 75], [150, 100], [300, 100], [30, 60]]);
  const toggle = page.getByTestId('toggle');
  await toggle.click();
  expect(await barWidths(page, ids)).toEqual([60, 100]);
  await toggle.click();
  expect(await barWidths(page, ids)).toEqual([60, 60]);
}

test('the browser runs the document’s selected keyframes and changes animations on a press', async () => {
  const app = mkdtempSync(resolve(tmpdir(), 'exact-keyframes-'));
  let browser, server, site;
  try {
    copyFileSync(resolve(root, 'apps/hello/app.json'), resolve(app, 'app.json'));
    server = Bun.serve({hostname: '127.0.0.1', port: 0, fetch(request) {
      const path = new URL(request.url).pathname;
      return new Response(Bun.file(resolve(site, path === '/' ? 'index.html' : path.slice(1))));
    }});
    browser = await suiteBrowser();
    const live = readFileSync(resolve(root, 'contract/corpus/keyframes.contract'), 'utf8');
    const cli = webPublisher(process.env.EXACT_BIN);
    for (const [name, source] of [['live', live], ['still', still], ['swap', swap], ['scroll', scroll], ['view', view]]) {
      writeFileSync(resolve(app, 'app.contract'), unused + source);
      for (const dev of [false, true]) {
        site = resolve(app, name + (dev ? '-dev' : '-release'));
        const result = Bun.spawnSync([cli, '--static-web', 'build',
          app, '--out', site, ...(dev ? ['--dev'] : [])], {cwd: root});
        expect(result.exitCode, result.stdout.toString() + result.stderr.toString()).toBe(0);
        const page = await browser.newPage();
        try {
          await page.goto(server.url.href);
          const mark = page.getByTestId('mark');
          const names = await page.evaluate(() => Array.from(document.styleSheets)
            .flatMap(sheet => Array.from(sheet.cssRules))
            .filter(rule => rule instanceof CSSKeyframesRule).map(rule => rule.name));
          if (name === 'swap') {
            expect(names).toEqual(['shrink']);
            await checkSwap(page);
          } else if (name === 'view') {
            expect(names).toEqual(['grow']);
            if (!dev) expect(await page.locator('script').count()).toBe(0);
            // With a 20px inset, the card enters at 200 − 80 and leaves at 300 − 20.
            await checkProgress(page, ['bar'], [[0, 50], [120, 50], [200, 75], [280, 100], [400, 100], [160, 62.5]]);
          } else if (name === 'scroll') {
            expect(names).toEqual(['grow']);
            await checkScroll(page);
          } else if (name === 'still') {
            expect(names).toEqual(['fade']);
            if (!dev) expect(await page.locator('script').count()).toBe(0);
            const frame = await mark.evaluate(el => {
              const animation = el.getAnimations()[0];
              animation.currentTime = 500;
              const {width, height} = el.getBoundingClientRect();
              return [Number(getComputedStyle(el).opacity), width, height];
            });
            expect(frame).toEqual([0.5, 210, 62]);
          } else {
            expect(names.sort()).toEqual(['appear', 'breathe']);
            const animations = () => mark.evaluate(el => el.getAnimations().map(a => a.animationName));
            expect(await animations()).toEqual(['breathe']);
            await page.getByTestId('toggle').click();
            expect(await animations()).toEqual([]);
            await page.getByTestId('toggle').click();
            expect(await animations()).toEqual(['breathe']);
            expect(await page.getByTestId('added').evaluate(el => getComputedStyle(el).animationName)).toBe('appear');
          }
        } finally { await page.close(); }
      }
    }
  } finally {
    await browser?.close();
    server?.stop(true);
    rmSync(app, {recursive: true, force: true});
  }
}, 30000);
