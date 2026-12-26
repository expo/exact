// A `video` with `startTime` and `endTime` plays one part of its file and goes on with the next.
// `numbers.mp4` has 30 frames a second for 4 seconds, with a key frame at each second. The eight
// squares of a frame are the bits of its number, counted from 1. `seconds.mp4` has four such frames,
// one a second.
import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdtempSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webContentType} from '../serve/serve.mjs';
import {webPublisher} from './support/browser.mjs';

const engines = ['chromium', ...(process.platform === 'darwin' ? ['webkit', 'firefox'] : [])];
let work, site, server;

beforeAll(() => {
  work = mkdtempSync(join(tmpdir(), 'exact-video-part-'));
  site = join(work, 'site');
  const app = join(import.meta.dir, 'fixtures/video-part');
  const built = Bun.spawnSync([webPublisher(process.env.EXACT_WEB_PUBLISHER), '--static-web', 'build', app, '--out', site]);
  if (built.exitCode) throw Error(built.stdout.toString() + built.stderr);
  server = Bun.serve({
    hostname: '127.0.0.1', port: 0,
    async fetch(request) {
      const {pathname} = new URL(request.url), file = Bun.file(join(site, pathname === '/' ? 'index.html' : pathname));
      if (pathname === '/held') {
        const html = await Bun.file(join(site, 'index.html')).text();
        return new Response(html.replaceAll('<script>', '<script type="held">'), {headers: {'content-type': 'text/html'}});
      }
      if (!await file.exists()) return new Response('', {status: 404});
      const headers = {'content-type': webContentType(file.name), 'accept-ranges': 'bytes'};
      const range = /bytes=(\d+)-(\d*)/.exec(request.headers.get('range') ?? '');
      if (!range) return new Response(file, {headers});
      const from = Number(range[1]), to = range[2] ? Number(range[2]) : file.size - 1;
      headers['content-range'] = `bytes ${from}-${to}/${file.size}`;
      return new Response(file.slice(from, to + 1), {status: 206, headers});
    },
  });
});
afterAll(() => {
  server.stop(true);
  rmSync(work, {recursive: true, force: true});
});

async function open(engine, path = '') {
  const page = await (await suiteBrowser(engine)).newPage();
  page.setDefaultTimeout(20000);
  await page.goto(server.url.href + path, {waitUntil: 'domcontentloaded'});
  await page.evaluate(async () => {
    const video = document.querySelector('video'), canvas = new OffscreenCanvas(8, 1);
    const context = canvas.getContext('2d', {willReadFrequently: true});
    globalThis.frames = [];
    globalThis.seeks = 0;
    video.addEventListener('seeking', () => seeks++);
    requestAnimationFrame(function look() {
      requestAnimationFrame(look);
      context.clearRect(0, 0, 8, 1);
      if (video.readyState > 1) context.drawImage(video, 0, 0, 8, 1);
      const {data} = context.getImageData(0, 0, 8, 1);
      const number = Array.from({length: 8}, (_, i) => data[i * 4] > 127 ? 1 : 0).reduce((all, bit) => all * 2 + bit, 0) - 1;
      // While a video seeks it can have no picture to copy.
      if (number >= 0 && frames.at(-1) !== number) frames.push(number);
    });
    if (video.readyState < 2) await new Promise(done => video.addEventListener('loadeddata', done, {once: true}));
  });
  const press = name => page.getByRole('button', {name}).click();
  const shown = number => page.waitForFunction(number => frames.at(-1) === number, number, {polling: 5});
  const past = number => page.waitForFunction(number => frames.some(frame => frame >= number), number, {polling: 5});
  const log = words => page.waitForFunction(words => document.querySelector('[data-testid=log]').textContent.trim() === words, words);
  /** The first and last frame of each stretch that showed. A busy browser leaves frames out, up to half a second here. */
  const runs = async () => {
    const out = [];
    for (const number of await page.evaluate(() => frames)) {
      // Firefox draws a frame ahead of its time. While the page is busy, the one after a part can show.
      if (engine === 'firefox' && [30, 60, 81].includes(number)) continue;
      const run = out.at(-1);
      if (run && number >= run[1] && number <= run[1] + 15) run[1] = number;
      else out.push([number, number]);
    }
    return out;
  };
  return {page, press, shown, past, log, runs};
}

/** No frame outside a part shows. That a part shows to its end is seen where the video rests on its last frame. */
function matches(runs, expected) {
  expect(runs.length, JSON.stringify(runs)).toBe(expected.length);
  runs.forEach(([first, last], i) => {
    const [from, to] = expected[i];
    expect(first >= from && first <= from + 15 && last <= to && last >= to - 15, JSON.stringify(runs)).toBe(true);
  });
}

for (const engine of engines) {
  test(`${engine}: a part repeats until the next one, and nothing else of the file shows`, async () => {
    const {page, press, past, log, runs} = await open(engine);
    await press('Play');
    await past(10);
    await press('Wait');
    await past(50);
    await log('ended');
    // The part has shown three times when the numbers have fallen twice.
    await page.waitForFunction(() => frames.filter((number, i) => number < frames[i - 1]).length > 1);
    await press('Wave');
    await past(119);
    await log('ended ended pause ended');
    const [first, ...repeats] = await runs();
    matches([first, repeats.pop()], [[0, 59], [90, 119]]);
    matches(repeats, repeats.map(() => [30, 59]));
    await page.close();
  }, 60000);

  test(`${engine}: a part that starts where the last one ends plays on without a seek`, async () => {
    const {page, press, past, log, runs} = await open(engine);
    await press('Play');
    await past(5);
    await page.evaluate(() => { seeks = 0; });
    await press('Middle');
    await press('Wait');
    await past(45);
    expect(await page.evaluate(() => seeks)).toBe(0);
    await log('ended');
    const [[first, last], ...rest] = await runs();
    expect(first < 15 && last >= 45 && !rest.length).toBe(true);
    await page.close();
  }, 60000);

  test(`${engine}: a part ends on its last frame, and Play or a new part goes on`, async () => {
    const {page, press, shown, log, runs} = await open(engine);
    await press('Play');
    await shown(29);
    await log('pause ended');
    await shown(29);
    expect(await page.evaluate(() => document.querySelector('video').paused)).toBe(true);
    await press('Wave');
    await shown(119);
    await log('pause ended pause ended');
    await press('Play');
    await press('Play');
    await shown(119);
    await log('pause ended pause ended pause ended');
    matches(await runs(), [[0, 29], [90, 119], [90, 119]]);
    await page.close();
  }, 60000);

  test(`${engine}: a paused video shows the first frame of a new part`, async () => {
    const {page, press, shown, runs} = await open(engine);
    await press('Middle');
    await shown(51);
    expect(await page.evaluate(() => document.querySelector('video').paused)).toBe(true);
    await press('Play');
    await shown(80);
    matches((await runs()).slice(-1), [[51, 80]]);
    await page.close();
  }, 60000);

  test(`${engine}: a move into the next part starts it at once`, async () => {
    const {page, press, past, shown, runs} = await open(engine);
    await press('Play');
    await past(5);
    await press('Now');
    await shown(119);
    const [first, second, ...rest] = await runs();
    expect(first[1]).toBeLessThan(27);
    matches([second, ...rest], [[111, 119]]);
    await page.close();
  }, 60000);

  test(`${engine}: a busy page that hears of the end late goes back to the last frame of the part`, async () => {
    const {page, press, shown, past, log} = await open(engine);
    await press('Play');
    await past(20);
    await page.evaluate(() => {
      const start = performance.now();
      while (performance.now() - start < 900);
    });
    await log('pause ended');
    await shown(29);
    expect(await page.evaluate(() => document.querySelector('video').currentTime)).toBeLessThan(1);
    await page.close();
  }, 60000);

  test(`${engine}: a move past the part stays in it, and a wrong pair of times changes nothing`, async () => {
    const {page, press, shown, log, runs} = await open(engine);
    await press('Wrong');
    await log('invalid-value');
    await press('Far');
    await shown(29);
    expect(await page.evaluate(() => frames.every(frame => frame < 30))).toBe(true);
    await press('Play');
    await log('invalid-value pause ended');
    await press('Play');
    await page.evaluate(() => { document.querySelector('video').currentTime = 0.98; });
    await press('Play');
    await log('invalid-value pause ended pause ended');
    // As a headset or the floating window does.
    await page.evaluate(() => document.querySelector('video').play());
    await log('invalid-value pause ended pause ended pause ended');
    await page.evaluate(() => { document.querySelector('video').currentTime = 3.5; });
    await page.waitForFunction(() => {
      const video = document.querySelector('video');
      return video.currentTime < 1 && !video.seeking && frames.at(-1) === 29;
    });
    const seen = await runs();
    expect(seen.every(([first, last]) => last < 30 || first > 100), JSON.stringify(seen)).toBe(true);
    await page.close();
  }, 60000);

  test(`${engine}: a part of a file with one picture a second starts with the picture before it, without moves without end`, async () => {
    const {page, press, shown, log} = await open(engine);
    await press('Seconds');
    await shown(1);
    await page.waitForFunction(() => {
      const count = seeks;
      return new Promise(done => setTimeout(() => done(count === seeks), 700));
    });
    expect(await page.evaluate(() => seeks)).toBeLessThan(8);
    await press('Play');
    await shown(2);
    await log('pause ended');
    expect(await page.evaluate(() => frames.slice(-2))).toEqual([1, 2]);
    await page.close();
  }, 60000);

  test(`${engine}: a part that the app sets when the file ends starts at once`, async () => {
    const {page, press, shown, log, runs} = await open(engine);
    await press('Wave');
    await press('Follow');
    await press('Play');
    await shown(29);
    await log('pause ended pause ended');
    matches((await runs()).slice(-2), [[90, 119], [0, 29]]);
    await page.close();
  }, 60000);

  test(`${engine}: a part that began before the page's script goes on`, async () => {
    const {page, past, runs} = await open(engine, 'held');
    await page.evaluate(() => document.querySelector('video').play());
    await past(5);
    const [before, after] = await page.evaluate(() => {
      const video = document.querySelector('video'), before = video.currentTime;
      for (const held of document.querySelectorAll('script[type=held]')) {
        const script = document.createElement('script');
        script.textContent = held.textContent;
        held.replaceWith(script);
      }
      return [before, video.currentTime];
    });
    expect(after).toBeGreaterThanOrEqual(before);
    expect(await runs()).toHaveLength(1);
    await page.close();
  }, 60000);
}
