// A Contract button asks the browser for motion, and a shake then rolls the dice (LLP 1183.000 F5).
// The game's rule for a shake is the one that ships. Its world, and the browser's question, are
// stood in for.
import {afterAll, beforeAll, expect, setDefaultTimeout, test} from 'bun:test';
import {createServer} from 'node:http';
import {copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {serveStatic, staticPublication} from '../serve/serve.mjs';
import {webPublisher} from './support/browser.mjs';

setDefaultTimeout(60_000);
const root = resolve(import.meta.dir, '../..');
const shakes = readFileSync(join(root, 'game/web/tests/shake-samples.txt'), 'utf8');
const trace = shakes.split('= shake 1\n')[1].split('\n= ')[0].trim().split('\n').map(line => line.split(' ').map(Number));

const app = `type Hud = { rolls: number }
component App:
  state shown = true
  state heard = ""
  resource hud = exactSurface("world") as shape Hud
  mutation answer as shape string then noted
  action ask:
    send answer = requestPermission("accelerometer", "world")
  action noted:
    heard = answer ?? ""
  action toggle:
    shown = !shown
  view:
    column:
      button "Allow shake" press=ask testId="ask"
      button "Toggle" press=toggle testId="toggle"
      if shown:
        canvas surface=world() width=180 height=120
      text (failed(answer) ? "failed" : pending(answer) ? "asking" : heard) testId="answer"
      text hud.rolls.toString() testId="rolls"
`;
const manifest = {name: 'Dice', app: {id: 'dev.exact.dice', name: 'Dice'}, web_worlds: {world: {dir: 'dice'}}};
const GRANT = 'device.motion purpose.motion';

let dir, browser;
beforeAll(async () => {
  dir = mkdtempSync(join(tmpdir(), 'exact-shake-'));
  browser = await suiteBrowser();
});
afterAll(async () => {
  await browser?.close();
  rmSync(dir, {recursive: true, force: true});
});

function build(name, {source = app, grants = [GRANT], shake = true} = {}) {
  const home = join(dir, name), out = join(home, 'site'), game = join(home, 'dice');
  mkdirSync(game, {recursive: true});
  mkdirSync(join(home, 'strings'));
  writeFileSync(join(home, 'strings/en.json'), JSON.stringify({'purpose.motion': 'Shake the phone to roll the dice.'}));
  writeFileSync(join(home, 'app.contract'), source);
  writeFileSync(join(home, 'app.json'), JSON.stringify({...manifest, grants}));
  writeFileSync(join(game, 'bridge.json'), JSON.stringify({files: ['bridge.json', 'embed.mjs', 'shake.mjs'], ...(shake ? {shake} : {})}));
  copyFileSync(join(root, 'game/web/shake.mjs'), join(game, 'shake.mjs'));
  writeFileSync(join(game, 'embed.mjs'), `import {recognizer, watch} from './shake.mjs';
    export function mount(canvas, options) {
      let rolls = 0;
      const ended = new AbortController();
      const roll = () => options.onRecord({rolls: ++rolls}, rolls + 1);
      const shaken = watch(recognizer, roll, ended.signal, () => true);
      shaken.want(true);
      options.onRecord({rolls}, 1);
      return {ready: Promise.resolve(true), close: () => ended.abort(), allowShake: shaken.allow};
    }`);
  const built = Bun.spawnSync([webPublisher(process.env.EXACT_WEB_PUBLISHER), '--static-web', 'build', home, '--out', out, '--json']);
  const report = built.stdout.toString();
  writeFileSync(out + '.json', report);
  return {out, home, passed: built.exitCode === 0, report: report && JSON.parse(report), text: report + built.stderr.toString()};
}

/** Opens the release from the static server, with a question that `window.reply` answers. */
async function opened(site, check, asks = true) {
  const publication = staticPublication(site);
  const server = createServer((request, response) => serveStatic(site, request, response, null, null, publication));
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const context = await browser.newContext(), page = await context.newPage(), errors = [];
  page.setDefaultTimeout(20_000);
  page.on('pageerror', error => errors.push(error.message));
  await page.addInitScript(asks => {
    // The page's sensor is `window.sample` alone: Chromium sends an empty event where it has none.
    window.reading = 0;
    const {addEventListener, removeEventListener} = window, held = new Set();
    window.addEventListener = function(name, listener, options) {
      if (name !== 'devicemotion') return addEventListener.call(this, name, listener, options);
      held.add(listener);
      window.reading = held.size;
      // A look for a sensor lasts a second, so the sample it finds is ready before it starts.
      const first = window.first;
      window.first = null;
      if (first) queueMicrotask(() => window.sample(first));
    };
    window.removeEventListener = function(name, listener, options) {
      if (name !== 'devicemotion') return removeEventListener.call(this, name, listener, options);
      held.delete(listener);
      window.reading = held.size;
    };
    window.asked = [];
    if (asks) DeviceMotionEvent.requestPermission = () => {
      window.asked.push(window.event?.type);
      return new Promise(done => { window.reply = done; });
    };
    window.sample = ([at, x, y, z]) => {
      const event = new DeviceMotionEvent('devicemotion', {accelerationIncludingGravity: {x, y, z}});
      Object.defineProperty(event, 'timeStamp', {value: at});
      for (const listener of [...held]) listener.call(window, event);
    };
  }, asks);
  try {
    const response = await page.goto(`http://127.0.0.1:${server.address().port}/`);
    await page.waitForFunction(() => window.reading === 1);
    await check(page, response.headers());
    expect(errors).toEqual([]);
  } finally {
    await context.close();
    await new Promise(done => server.close(done));
  }
}
const press = (page, id) => page.getByTestId(id).click();
const shows = (page, id, text) => page.waitForFunction(([id, text]) =>
  document.querySelector(`[data-testid=${id}]`)?.textContent === text, [id, text]);

test('each answer reaches the action, and one shake rolls once', async () => {
  const site = build('granted');
  expect(site.passed, site.text).toBe(true);
  await opened(site.out, async (page, headers) => {
    expect(headers['permissions-policy']).toBe('accelerometer=(self), gyroscope=(self)');
    for (const [reply, first, answer] of [
      ['denied', null, 'denied'],
      ['granted', [1, null, null, null], 'unavailable'],
      ['granted', [2, 0, 0, 9.8], 'granted'],
    ]) {
      await press(page, 'ask');
      await shows(page, 'answer', 'asking');
      await page.evaluate(([reply, first]) => { window.first = first; window.reply(reply); }, [reply, first]);
      await shows(page, 'answer', answer);
    }
    expect(await page.evaluate(() => window.asked)).toEqual(['click', 'click', 'click']);
    await page.evaluate(trace => trace.forEach(window.sample), trace);
    await shows(page, 'rolls', '1');
  });
});

test('a browser that asks nobody still answers', async () => {
  const site = build('silent');
  await opened(site.out, async page => {
    await page.evaluate(() => { window.first = [1, 0, 0, 9.8]; });
    await press(page, 'ask');
    await shows(page, 'answer', 'granted');
  }, false);
});

test('a canvas that leaves ends its question and stops the sensor', async () => {
  const site = build('leaves');
  await opened(site.out, async page => {
    await press(page, 'ask');
    await shows(page, 'answer', 'asking');
    await press(page, 'toggle');
    await shows(page, 'answer', 'failed');
    expect(await page.evaluate(async () => {
      window.reply('granted');
      await new Promise(done => setTimeout(done));
      return window.reading;
    })).toBe(0);
    await press(page, 'ask');
    await shows(page, 'answer', 'failed');
    expect(await page.evaluate(() => window.asked.length)).toBe(1);
    // The game that takes its place asks anew.
    await press(page, 'toggle');
    await page.waitForFunction(() => window.reading === 1);
    await press(page, 'ask');
    await page.evaluate(() => window.reply('denied'));
    await shows(page, 'answer', 'denied');
  });
});

test('the build names what a question lacks, and a game without the grant gets no motion', async () => {
  const lacks = build('no-grant', {grants: []});
  expect(lacks.passed).toBe(false);
  expect(lacks.text).toContain(GRANT);
  const deaf = build('no-shake', {shake: false});
  expect(deaf.passed).toBe(false);
  expect(deaf.text).toContain('export_shake!()');
  const source = app.replace('send answer = requestPermission("accelerometer", "world")', 'shown = shown');
  const still = build('no-question', {source, grants: []});
  expect(still.passed, still.text).toBe(true);
  expect(still.report.findings.map(({id}) => id)).toContain('web.shake-off');
  const checked = Bun.spawnSync([webPublisher(process.env.EXACT_WEB_PUBLISHER), 'check', 'web', still.home, '--json']);
  expect(JSON.parse(checked.stdout.toString()).findings.map(({id}) => id)).toContain('web.shake-off');
  await opened(still.out, async (page, headers) => {
    expect(headers['permissions-policy']).toBe('accelerometer=(), gyroscope=()');
  });
  // A game that takes no shake has no policy about motion.
  expect(build('plain', {source, grants: [], shake: false}).report.result.permissions_policy).toBeUndefined();
});

test('a test of the app gives the answer in place of the browser', () => {
  const {home} = build('doubles');
  writeFileSync(join(home, 'app.test.contract'), `test "the player refuses":
  answer call "requestPermission" with "denied"
  tap "ask"
  expect sent requestPermission.1 == "world"
  expect text "answer" == "denied"
  expect text "answer" == "granted" // wrong
`);
  for (const host of [[], ['web']]) {
    const ran = Bun.spawnSync([webPublisher(process.env.EXACT_WEB_PUBLISHER), 'test', ...host, home, '--json']);
    const {findings} = JSON.parse(ran.stdout.toString());
    expect(findings.map(({range}) => range?.start?.line ?? range?.line), JSON.stringify(findings)).toEqual([6]);
  }
});
