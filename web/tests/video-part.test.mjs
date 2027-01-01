// A `video` with `startTime` and `endTime` plays one part of its file and goes on with the next.
// `numbers.mp4` has 30 frames a second for 4 seconds, with a key frame at each second. The eight
// squares of a frame are the bits of its number, counted from 1. `seconds.mp4` has four such frames,
// one a second.
import {afterAll, beforeAll, expect, test} from 'bun:test';
import {cpSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webContentType} from '../serve/serve.mjs';
import {webPublisher} from './support/browser.mjs';

const engines = ['chromium', ...(process.platform === 'darwin' ? ['webkit', 'firefox'] : [])];
let work, site, server, secure;
let ranges = 0;

beforeAll(() => {
  work = mkdtempSync(join(tmpdir(), 'exact-video-part-'));
  site = join(work, 'site');
  const app = join(import.meta.dir, 'fixtures/video-part'), second = join(work, 'second');
  const publish = (app, out) => {
    const built = Bun.spawnSync([webPublisher(process.env.EXACT_WEB_PUBLISHER), '--static-web', 'build', app, '--out', out]);
    if (built.exitCode) throw Error(built.stdout.toString() + built.stderr);
  };
  publish(app, site);
  cpSync(app, second, {recursive: true});
  writeFileSync(join(second, 'app.contract'), `component App:
  view:
    video "assets/numbers.mp4" muted=true autoplay=true startTime=(47 / 30) endTime=4 width=128 height=32
`);
  publish(second, join(work, 'starts'));
  const options = {
    port: 0,
    async fetch(request) {
      const {pathname} = new URL(request.url);
      if (pathname === '/remote') return new Response(Bun.file(join(work, 'remote/index.html')));
      if (['/held', '/starts', '/moving', '/loops'].includes(pathname)) {
        const html = await Bun.file(join(work, pathname === '/held' ? 'site' : pathname.slice(1), 'index.html')).text();
        return new Response(html.replaceAll('<script>', '<script type="held">'), {headers: {'content-type': 'text/html'}});
      }
      const file = pathname === '/numbers.mp4' ? Bun.file(join(app, 'assets/numbers.mp4'))
        : Bun.file(join(site, pathname === '/' ? 'index.html' : pathname));
      if (!await file.exists()) return new Response('', {status: 404});
      const headers = {'content-type': webContentType(file.name), 'accept-ranges': 'bytes'};
      const range = /bytes=(\d+)-(\d*)/.exec(request.headers.get('range') ?? '');
      if (!range) return new Response(file, {headers});
      if (pathname === '/numbers.mp4') ranges++;
      const from = Number(range[1]), to = range[2] ? Number(range[2]) : file.size - 1;
      headers['content-range'] = `bytes ${from}-${to}/${file.size}`;
      return new Response(file.slice(from, to + 1), {status: 206, headers});
    },
  };
  server = Bun.serve({hostname: '127.0.0.1', ...options});
  writeFileSync(join(second, 'app.contract'), `component App:
  state start = 47 / 30
  state log = ""
  action replay:
    start = 0
  action say(word: string):
    log = \`\${log} \${word}\`
  action lasts(seconds: number):
    log = \`\${log} \${seconds}\`
  view:
    column:
      video "assets/numbers.mp4" muted=true autoplay=true startTime=start endTime=4 loadedmetadata=say("metadata") durationchange=lasts width=128 height=32
      video "${server.url.href}missing.mp4" endTime=(start + 9) error=say width=128 height=32
      text log testId="log"
      button "Replay" press=replay
`);
  publish(second, join(work, 'moving'));
  writeFileSync(join(second, 'app.contract'), `component App:
  state end = 9
  state log = ""
  action shorten:
    end = 1
  action say(word: string):
    log = \`\${log} \${word}\`
  view:
    column:
      video "assets/numbers.mp4" muted=true autoplay=true loop=true endTime=end pause=say("pause") ended=say("ended") width=128 height=32
      button "Shorten" press=shorten
      text log testId="log"
`);
  publish(second, join(work, 'loops'));
  const key = join(work, 'key'), cert = join(work, 'cert');
  const made = Bun.spawnSync(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '2',
    '-subj', '/CN=127.0.0.1', '-keyout', key, '-out', cert]);
  if (made.exitCode) throw Error(made.stderr.toString());
  secure = Bun.serve({hostname: '127.0.0.1', ...options, tls: {key: Bun.file(key), cert: Bun.file(cert)}});
  // The first ended action queues the return while the second part starts.
  writeFileSync(join(second, 'app.contract'), `component App:
  state start = 0
  state end = 1
  state log = ""
  action wave:
    start = 3
    end = 4
  action done:
    log = \`\${log} ended\`
    start = 0
    end = 1
  action say(word: string):
    log = \`\${log} \${word}\`
  view:
    column:
      video "${secure.url.href}numbers.mp4" muted=true autoplay=true startTime=start endTime=end ended=done play=say("play") pause=say("pause") width=128 height=32
      button "Wave" press=wave
      text log testId="log"
      video "assets/numbers.mp4" -exact-video-cuts="1:2" paused=true muted=true testId="preview" width=128 height=32
`);
  publish(second, join(work, 'remote'));
}, 60000);
afterAll(() => {
  server?.stop(true);
  secure?.stop(true);
  rmSync(work, {recursive: true, force: true});
});

async function open(engine, path = '') {
  const remote = path === 'remote';
  const page = await (await suiteBrowser(engine)).newPage({ignoreHTTPSErrors: remote});
  page.setDefaultTimeout(20000);
  await page.goto((remote ? secure : server).url.href + path, {waitUntil: 'domcontentloaded'});
  await page.evaluate(async () => {
    const box = document.querySelector('exact-video,video');
    globalThis.front = () => {
      const videos = box.shadowRoot?.querySelectorAll('video');
      return videos ? [...videos].find(node => getComputedStyle(node).visibility === 'visible') : box;
    };
    globalThis.player = () => box.play ? box : front();
    const video = player(), canvas = new OffscreenCanvas(8, 1);
    const context = canvas.getContext('2d', {willReadFrequently: true});
    globalThis.frames = [];
    globalThis.samples = [];
    let previous, gap = 0;
    globalThis.seeks = 0;
    globalThis.runHeld = () => {
      for (const held of document.querySelectorAll('script[type=held]')) {
        const script = document.createElement('script');
        script.textContent = held.textContent;
        held.replaceWith(script);
      }
    };
    video.addEventListener('seeking', () => seeks++);
    requestAnimationFrame(function look(now) {
      requestAnimationFrame(look);
      if (previous) gap = Math.max(gap, now - previous);
      previous = now;
      context.clearRect(0, 0, 8, 1);
      if (video.readyState > 1) context.drawImage(front(), 0, 0, 8, 1);
      const {data} = context.getImageData(0, 0, 8, 1);
      const number = Array.from({length: 8}, (_, i) => data[i * 4] > 127 ? 1 : 0).reduce((all, bit) => all * 2 + bit, 0) - 1;
      // While a video seeks it can have no picture to copy.
      if (number >= 0 && frames.at(-1) !== number) {
        frames.push(number);
        samples.push({now, gap});
        gap = 0;
      }
    });
    if (video.readyState < 2) await new Promise(done => video.addEventListener('loadeddata', done, {once: true}));
  });
  const press = name => page.getByRole('button', {name}).click();
  // The page presses these when it shows a frame from `number` on, before the part ends. A test on a
  // busy machine can be too late for that.
  const pressAt = (number, ...names) => page.evaluate(async ([number, names]) => {
    const picture = () => new Promise(requestAnimationFrame);
    while (!(frames.at(-1) >= number)) await picture();
    seeks = 0;
    for (const name of names) {
      [...document.querySelectorAll('button')].find(button => button.textContent === name).click();
      await picture();
    }
  }, [number, names]);
  const shown = number => page.waitForFunction(number => frames.at(-1) === number, number, {polling: 5});
  const past = number => page.waitForFunction(number => frames.some(frame => frame >= number), number, {polling: 5});
  const log = words => page.waitForFunction(words => document.querySelector('[data-testid=log]').textContent.trim() === words, words);
  /** The first and last frame of each stretch that showed. A busy browser leaves frames out, up to half a second here. */
  const runs = async () => {
    const out = [];
    for (const number of await page.evaluate(() => frames)) {
      // Firefox draws a frame ahead of its time. While the page is busy, the one after a part can show
      // there and in WebKit.
      if (engine !== 'chromium' && [30, 60, 81].includes(number)) continue;
      const run = out.at(-1);
      if (run && number >= run[1] && number <= run[1] + 15) run[1] = number;
      else out.push([number, number]);
    }
    return out;
  };
  return {page, press, pressAt, shown, past, log, runs};
}

/** The page moves a video at rest a few times at most. */
async function rests(page) {
  const moves = () => page.evaluate(() => {
    const count = seeks;
    return new Promise(done => setTimeout(() => done(seeks - count), 700));
  });
  for (let looks = 0; await moves(); looks++) expect(looks).toBeLessThan(10);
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
  for (const path of ['', 'remote']) test(`${engine}: queued jumps in a ${path || 'bundled'} file need no seek at the join`, async () => {
    // A busy page can miss the join altogether. Repeat the recording only if
    // the sampler missed a whole frame. A seek or a pause fails on every pass.
    for (let attempt = 0; ; attempt++) {
      ranges = 0;
      const {page, press, pressAt, past, log} = await open(engine, path);
      if (!path) await press('Play');
      await pressAt(4, 'Wave');
      await past(93);
      if (!path) await press('Arrive');
      await page.waitForFunction(() => frames.at(-1) < 15);
      const seen = await page.evaluate(() => {
        const joins = [];
        frames.forEach((n, i) => {
          if (Math.abs(n - frames[i - 1]) > 40) joins.push({
            last: frames[i - 1], first: n, elapsed: samples[i].now - samples[i - 1].now,
            gap: Math.max(samples[i].gap, samples[i - 1].gap),
          });
        });
        return {joins, seeks};
      });
      await log((path ? 'play ' : '') + 'ended ended pause ended');
      // A cut list on the same page keeps its own player and file clock.
      if (path) {
        const [paused, time] = await page.getByTestId('preview').evaluate(el => [el.paused, el.currentTime]);
        expect(paused).toBe(true);
        expect(time).toBeCloseTo(1, 2);
        expect(ranges).toBeGreaterThan(0);
      }
      await page.close();
      const detail = JSON.stringify(seen);
      expect(seen.seeks, detail).toBe(0);
      expect(seen.joins, detail).toHaveLength(2);
      if (attempt < 2 && seen.joins.some(join => join.gap > 40)) continue;
      for (const [i, {last, first, elapsed}] of seen.joins.entries()) {
        expect(Math.abs(last - (i ? 119 : 29)), detail).toBeLessThanOrEqual(1);
        expect(Math.abs(first - (i ? 0 : 90)), detail).toBeLessThanOrEqual(1);
        expect(elapsed, detail).toBeLessThan(67);
      }
      break;
    }
  }, 60000);

  test(`${engine}: a part repeats until the next one, and nothing else of the file shows`, async () => {
    const {page, press, pressAt, past, log, runs} = await open(engine);
    await press('Play');
    await pressAt(10, 'Wait');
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
    const {page, press, pressAt, past, log, runs} = await open(engine);
    await press('Play');
    await pressAt(5, 'Middle', 'Wait');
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
    expect(await page.evaluate(() => player().paused)).toBe(true);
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
    await shown(47);
    expect(await page.evaluate(() => player().paused)).toBe(true);
    await press('Play');
    await shown(80);
    matches((await runs()).slice(-1), [[47, 80]]);
    await page.close();
  }, 60000);

  test(`${engine}: a move into the next part starts it at once`, async () => {
    const {page, press, pressAt, shown, runs} = await open(engine);
    await press('Play');
    await pressAt(5, 'Now');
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
    expect(await page.evaluate(() => player().currentTime)).toBeLessThan(1);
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
    await page.evaluate(() => { player().currentTime = 0.98; });
    await press('Play');
    await log('invalid-value pause ended pause ended');
    // As a headset or the floating window does.
    await page.evaluate(() => player().play());
    await log('invalid-value pause ended pause ended pause ended');
    await page.evaluate(() => { player().currentTime = 3.5; });
    await page.waitForFunction(() => {
      const video = player();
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
    await rests(page);
    await press('Far');
    await shown(2);
    await rests(page);
    await press('Play');
    await shown(1);
    await shown(2);
    await log('pause ended');
    expect(await page.evaluate(() => frames.slice(-2))).toEqual([1, 2]);
    await rests(page);
    await page.close();
  }, 60000);

  test(`${engine}: the next part starts also where a file with one picture a second ends`, async () => {
    const {page, press, pressAt, shown, log} = await open(engine);
    await press('Seconds');
    await press('Tail');
    await press('Play');
    await pressAt(3, 'Arrive');
    await shown(0);
    // The browser pauses at the end of the file unless the page has seen the time of the end before.
    await page.waitForFunction(() => /^(pause )?ended pause ended$/.test(document.querySelector('[data-testid=log]').textContent.trim()));
    await page.close();
  }, 60000);

  test(`${engine}: another file forgets the part that waits`, async () => {
    const {page, press, pressAt, past, shown, log, runs} = await open(engine);
    await press('Fast');
    await press('Play');
    await past(5);
    await press('Numbers');
    await shown(29);
    await log('pause ended');
    matches((await runs()).slice(-1), [[0, 29]]);
    await press('Wave');
    await pressAt(91, 'Wait', 'Seconds');
    await shown(2);
    await rests(page);
    await log('pause ended pause ended');
    expect(await page.evaluate(() => frames.at(-1))).toBe(2);
    await page.close();
  }, 60000);

  test(`${engine}: a new part waits for a video that is out of view`, async () => {
    const {page, press, shown, log} = await open(engine);
    const move = far => page.evaluate(far => { player().style.marginLeft = far ? '-9999px' : ''; }, far);
    await press('Hides');
    await press('Play');
    await shown(29);
    await log('pause ended');
    await move(true);
    await page.waitForTimeout(300);
    await press('Wave');
    await page.waitForTimeout(700);
    expect(await page.evaluate(() => player().paused)).toBe(true);
    await move(false);
    await shown(119);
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
    await page.evaluate(() => player().play());
    await past(5);
    const [before, after] = await page.evaluate(() => {
      const video = player(), before = video.currentTime;
      runHeld();
      return [before, video.currentTime];
    });
    expect(after).toBeGreaterThanOrEqual(before);
    expect(await runs()).toHaveLength(1);
    await page.close();
  }, 60000);

  for (const path of ['starts', 'moving']) test(`${engine}: autoplay waits for the page's script with ${path === 'moving' ? 'dynamic' : 'fixed'} bounds`, async () => {
    const {page, past, runs} = await open(engine, path);
    expect(await page.evaluate(() => [front().paused, front().autoplay, front().currentTime])).toEqual([true, false, 0]);
    await page.evaluate(() => runHeld());
    expect(await page.evaluate(() => !!player().shadowRoot)).toBe(path === 'moving');
    await past(80);
    const seen = (await runs()).filter(([first]) => first > 0);
    expect(seen.length === 1 && seen[0][0] >= 47, JSON.stringify(seen)).toBe(true);
    await page.close();
  }, 60000);
}

for (const engine of engines) {
  test(`${engine}: the page hears a load that ended before its script`, async () => {
    const {page} = await open(engine, 'moving');
    await page.waitForFunction(() => {
      const [first, missing] = [...document.querySelectorAll('exact-video')].map(box => box.shadowRoot.querySelector('video'));
      return first.readyState > 2 && missing.error;
    });
    await page.waitForTimeout(100);
    await page.evaluate(() => runHeld());
    await page.waitForFunction(() => document.querySelector('[data-testid=log]')?.textContent.trim().split(' ').length > 2);
    await page.waitForTimeout(300);
    const words = await page.evaluate(() => document.querySelector('[data-testid=log]').textContent.trim().split(' ').sort());
    expect(words).toEqual(['4', 'metadata', 'src-not-supported']);
    await page.close();
  }, 60000);

  for (const next of ['ready', 'late', 'late without frame reports']) test(`${engine}: a whole file repeats without a stop when the next picture is ${next}`, async () => {
    const {page} = await open(engine, 'loops');
    await page.evaluate(next => {
      // Without frame reports the page first hears of the end from the browser.
      if (next.endsWith('reports')) HTMLVideoElement.prototype.requestVideoFrameCallback = undefined;
      runHeld();
      const box = player();
      globalThis.moves = 0;
      box.addEventListener('seeking', () => moves++);
      if (next !== 'ready') box.addEventListener('playing', () => {
        const prepared = [...box.shadowRoot.querySelectorAll('video')].find(video => video !== front());
        if (!prepared?.getAttribute('src')) return;
        prepared.removeAttribute('src');
        prepared.load();
      });
      globalThis.repeats = () => frames.filter((n, i) => n < frames[i - 1] - 60).length;
    }, next);
    await page.waitForFunction(() => repeats() > 1);
    expect(await page.evaluate(() => [player().paused, document.querySelector('[data-testid=log]').textContent])).toEqual([false, '']);
    if (next === 'ready') expect(await page.evaluate(() => moves)).toBe(0);
    await page.close();
  }, 60000);

  test(`${engine}: a part paused at the join plays from its start`, async () => {
    const {page, press, pressAt, past, log} = await open(engine);
    await press('Play');
    await pressAt(3, 'Wave');
    await past(93);
    await press('Arrive');
    await page.evaluate(() => {
      player().addEventListener('ended', () => player().pause(), {once: true});
    });
    await log('ended ended pause');
    await page.evaluate(() => {
      frames.length = 0;
      return player().play();
    });
    await log('ended ended pause pause ended');
    expect(await page.evaluate(() => frames.filter(n => n < 25).length)).toBeGreaterThan(5);
    await page.close();
  }, 60000);
}

async function queuedWave() {
  const run = await open('chromium');
  await run.press('Play');
  await run.pressAt(3, 'Wave');
  await run.page.evaluate(() => {
    globalThis.first = front();
    globalThis.second = [...player().shadowRoot.querySelectorAll('video')].find(v => v !== first);
  });
  return run;
}

test('chromium: a frame ahead of the clock cannot end the part early or reveal a stale picture', async () => {
  const {page, press, pressAt, past} = await open('chromium', 'held');
  await page.evaluate(() => {
    // Supply the two frame reports independently of the elements' clocks.
    HTMLVideoElement.prototype.requestVideoFrameCallback = function (callback) {
      this.report = mediaTime => callback(performance.now(), {mediaTime, expectedDisplayTime: performance.now()});
    };
    runHeld();
  });
  await press('Play');
  await pressAt(3, 'Wave');
  await page.waitForFunction(() => [...player().shadowRoot.querySelectorAll('video')].some(v =>
    v !== front() && v.currentTime >= 3 && v.readyState > 2 && !v.seeking));
  const early = await page.evaluate(() => {
    const first = front(), second = [...player().shadowRoot.querySelectorAll('video')].find(v => v !== first);
    first.report(1.1);
    second.report(0);
    return first !== front();
  });
  expect(early).toBe(false);
  await past(93);
  expect(await page.evaluate(() => seeks)).toBe(1);
  await page.close();
}, 10000);

test('chromium: a late refusal of sound preserves a seek on the original player', async () => {
  const {page, past, log} = await queuedWave();
  await page.evaluate(() => {
    player().muted = false;
    // Playback looks possible until the browser finishes checking permission.
    second.play = async () => {
      Object.defineProperty(second, 'paused', {value: false, configurable: true});
      await Promise.resolve();
      player().currentTime = 3.5;
      delete second.paused;
      throw new DOMException('Press required', 'NotAllowedError');
    };
  });
  await past(93);
  expect(await page.evaluate(() => [first === front(), first.paused, second.paused, first.currentTime >= 3.5]))
    .toEqual([true, false, true, true]);
  await log('ended pause ended');
  await page.close();
}, 10000);

test('chromium: the next playing event after a join still reaches the page', async () => {
  const {page, past} = await queuedWave();
  await page.evaluate(() => {
    player().muted = false;
    globalThis.events = [];
    for (const type of ['play', 'playing']) player().addEventListener(type, () => events.push(type));
    // The prepared element can start without the box hearing its first playing.
    second.addEventListener('playing', e => e.stopImmediatePropagation(), {capture: true, once: true});
  });
  await past(93);
  const resumed = await page.evaluate(async () => {
    const ready = new Promise(done => second.addEventListener('playing', done, {once: true}));
    player().currentTime = 3.5;
    await ready;
    return events;
  });
  expect(resumed).toEqual(['playing']);
  await page.close();
}, 10000);

test('chromium: a Play at the join starts the prepared element only once', async () => {
  const {page, log} = await queuedWave();
  await page.evaluate(() => {
    globalThis.starts = 0;
    second.play = () => {
      starts++;
      return HTMLMediaElement.prototype.play.call(second);
    };
    player().addEventListener('ended', () => player().play(), {once: true});
  });
  await log('ended pause ended');
  expect(await page.evaluate(() => starts)).toBe(1);
  await page.close();
}, 10000);

test('chromium: a prepared frame lost before a delayed join causes an immediate seek', async () => {
  const {page, past, log} = await queuedWave();
  await page.evaluate(() => {
    player().playbackRate = 0.5;
    first.requestVideoFrameCallback(function lose(now, {mediaTime}) {
      if (mediaTime < 0.96) return first.requestVideoFrameCallback(lose);
      second.removeAttribute('src');
      second.load();
    });
  });
  await log('ended');
  await past(93);
  expect(await page.evaluate(() => [front() === first, seeks, frames.filter(n => n >= 30 && n < 90)])).toEqual([true, 1, []]);
  await page.close();
}, 10000);

test('chromium: another file forgets how long a frame is', async () => {
  const {page, press, shown, log} = await open('chromium');
  await press('Fast');
  await press('Play');
  // The script learns it from two frames that follow each other.
  await page.evaluate(() => new Promise(done => {
    const video = front();
    let last;
    video.requestVideoFrameCallback(function look(now, {mediaTime}) {
      if (mediaTime > last && mediaTime < last + 0.02) return done();
      last = mediaTime;
      video.requestVideoFrameCallback(look);
    });
  }));
  await press('Numbers');
  await shown(29);
  await log('pause ended');
  // The video rests at the start of its last frame, 0.967, or just before the end of the part if the
  // next frame had come. A busy page can be too late in any one pass, but with the time of the other
  // file's frames it would be in each.
  const rest = () => page.evaluate(() => player().currentTime);
  for (let passes = 1; await rest() > 0.98; passes++) {
    expect(passes).toBeLessThan(20);
    await press('Play');
    await press('Play');
    await log('pause ended'.concat(' pause ended'.repeat(passes)));
  }
  await page.close();
}, 60000);
