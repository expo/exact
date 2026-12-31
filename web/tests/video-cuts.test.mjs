// A `video` with `-exact-video-cuts` plays a list of cuts of one file without a stop between them.
// The clip is `numbers.mp4` of the video-part fixture with a tone: 30 numbered frames a second for 4
// seconds, and 500, 700, 900 and 1100 Hz in them.
import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webContentType} from '../serve/serve.mjs';
import {webPublisher} from './support/browser.mjs';
import {withTone} from './support/tone.mjs';

const engines = ['chromium', ...(process.platform === 'darwin' ? ['webkit', 'firefox'] : [])];
const LIST = '0:1,2:3,3.5:4';
let work, site, server;

/** Publishes `source` as an app with the clip to the folder `name` of the site. */
function publish(name, source) {
  const app = join(work, `app${name}`);
  mkdirSync(join(app, 'assets'), {recursive: true});
  writeFileSync(join(app, 'app.json'), '{"app":{"id":"org.example.cuts","name":"Cuts"}}');
  const clip = readFileSync(join(import.meta.dir, 'fixtures/video-part/assets/numbers.mp4'));
  writeFileSync(join(app, 'assets/other.mp4'), clip);
  writeFileSync(join(app, 'assets/clip.mp4'), withTone(clip, 4));
  writeFileSync(join(app, 'app.contract'), source);
  const built = Bun.spawnSync([webPublisher(process.env.EXACT_WEB_PUBLISHER), '--static-web', 'build', app, '--out', join(site, name)]);
  if (built.exitCode) throw Error(built.stdout.toString() + built.stderr);
}

beforeAll(() => {
  work = mkdtempSync(join(tmpdir(), 'exact-video-cuts-'));
  site = join(work, 'site');
  publish('', `component App:
  state cuts = "${LIST}"
  state paused = true
  state here = true
  state alone = false
  state log = ""
  action play:
    paused = !paused
  action halted:
    paused = true
    log = \`\${log} pause\`
  action list(next: string):
    cuts = next
  action move(to: number):
    fastSeek("hero", to)
  action hide:
    here = !here
  action start:
    here = false
    alone = true
  action began(at: number):
    log = \`\${log} playing\`
  action ended:
    log = \`\${log} ended\`
  action moved:
    log = \`\${log} seeked\`
  action failed(code: string):
    log = \`\${log} \${code}\`
  action time(at: number):
    if at == 1 || at == 3:
      log = \`\${log} \${at}\`
  view:
    column gap=8:
      if here:
        video "assets/clip.mp4" id="hero" -exact-video-cuts=cuts paused=paused playing=began pause=halted ended=ended seeked=moved timeupdate=time error=failed width=128 height=32
      if alone:
        video "assets/clip.mp4" -exact-video-cuts="1:2,3:4" autoplay=true muted=true ended=ended error=failed width=128 height=32
      button "Play" press=play
      button "Start" press=start
      button "Gap" press=move(1.5)
      button "Late" press=move(3.8)
      button "Past" press=move(9)
      button "Grown" press=list("0:1,2:3.4,3.6:4")
      button "Other" press=list("0:0.5,3:4")
      button "Long" press=list("0:1,6:7")
      button "Wrong" press=list("3:1")
      button "Hide" press=hide
      text log testId="log"
`);
  // This video is not in the published page, so nothing records its events before its script runs.
  publish('late', `component App:
  state here = false
  state paused = true
  state quiet = true
  state speed = 2
  state other = false
  state log = ""
  action show:
    here = true
  action play:
    paused = false
  action unmute:
    quiet = false
  action slow:
    speed = 1
  action change:
    paused = true
    other = true
  action fast:
    speed = 2
  action say(word: string):
    log = \`\${log} \${word}\`
  action time(at: number):
    if at == 2:
      log = \`\${log} \${at}\`
  view:
    column gap=8:
      if here:
        video src=(other ? "assets/other.mp4" : "assets/clip.mp4") -exact-video-cuts="1:2,3:4" paused=paused muted=quiet volume=0.5 playbackRate=speed preservesPitch=false canplay=say("canplay") waiting=say("waiting") volumechange=say("volumechange") seeking=say("seeking") seeked=say("seeked") playing=say("playing") ended=say("ended") timeupdate=time width=128 height=32
      button "Show" press=show
      button "Play" press=play
      button "Unmute" press=unmute
      button "Slow" press=slow
      button "Fast" press=fast
      button "Other" press=change
      text log testId="log"
`);
  // Each button makes one video. Only the first one has `paused`.
  publish('alone', `component App:
  state kind = ""
  state cuts = "3:1"
  state other = false
  state local = true
  state log = ""
  action show(next: string, list: string):
    kind = next
    cuts = list
  action list(next: string):
    cuts = next
  action change:
    other = !other
  action mistake:
    other = !other
    cuts = "3:1"
  action cast:
    local = !local
  action past:
    fastSeek("still", 9)
  action say(word: string):
    log = \`\${log} \${word}\`
  action failed(code: string):
    log = \`\${log} \${code}\`
  view:
    column gap=8:
      if kind == "wrong":
        video "assets/clip.mp4" -exact-video-cuts=cuts paused=false muted=true playing=say("playing") error=failed width=128 height=32
      if kind == "auto":
        video src=(other ? "assets/other.mp4" : "assets/clip.mp4") -exact-video-cuts=cuts autoplay=true muted=true disableremoteplayback=local ended=say("ended") error=failed width=128 height=32
      if kind == "still":
        video "assets/clip.mp4" id="still" -exact-video-cuts=cuts muted=true playing=say("playing") seeked=say("seeked") width=128 height=32
      button "Wrong" press=show("wrong", "3:1")
      button "Auto" press=show("auto", "1:2,3:4")
      button "Still" press=show("still", "0:1,2:3")
      button "Good" press=list("1:2,3:4")
      button "Beyond" press=list("6:7")
      button "Longer" press=list("0:1,2:4")
      button "Other" press=change
      button "Mistake" press=mistake
      button "Cast" press=cast
      button "Past" press=past
      text log testId="log"
`);
  server = Bun.serve({
    hostname: '127.0.0.1', port: 0,
    async fetch(request) {
      const path = new URL(request.url).pathname.replace(/\/$/, '/index.html');
      // Every app asks the root for its files.
      let file;
      for (const app of ['', 'late', 'alone']) {
        file = Bun.file(join(site, app, path));
        if (await file.exists()) break;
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

/** Opens the app at `path`, where the button `first` makes the video. */
async function open(engine, init, path = '', first = 'Show') {
  const page = await (await suiteBrowser(engine)).newPage();
  page.setDefaultTimeout(20000);
  if (init) await page.addInitScript(init);
  await page.goto(server.url.href + path, {waitUntil: 'domcontentloaded'});
  const press = name => page.getByRole('button', {name}).click();
  if (path) await press(first);
  await page.evaluate(async () => {
    const canvas = new OffscreenCanvas(8, 1), context = canvas.getContext('2d', {willReadFrequently: true});
    // What shows, the elements that make a sound, and the moves of the element that shows.
    globalThis.frames = [];
    globalThis.audible = new Set();
    globalThis.seeks = 0;
    globalThis.videos = () => [...document.querySelector('exact-video')?.shadowRoot.querySelectorAll('video') ?? []];
    globalThis.shown = () => videos().find(video => getComputedStyle(video).zIndex === '1');
    const watched = new Set();
    requestAnimationFrame(function look() {
      requestAnimationFrame(look);
      const video = shown();
      for (const each of videos()) if (!watched.has(each)) {
        watched.add(each);
        each.addEventListener('seeking', () => { if (each === shown()) seeks++; });
      }
      if (!video) return;
      if (!video.paused) audible.add(videos().filter(video => !video.muted && !video.paused).length);
      context.clearRect(0, 0, 8, 1);
      if (video.readyState > 1) context.drawImage(video, 0, 0, 8, 1);
      const {data} = context.getImageData(0, 0, 8, 1);
      const number = Array.from({length: 8}, (_, i) => data[i * 4] > 127 ? 1 : 0).reduce((all, bit) => all * 2 + bit, 0) - 1;
      if (number >= 0 && frames.at(-1) !== number) frames.push(number);
    });
    while (!(shown()?.readyState > 2)) await new Promise(requestAnimationFrame);
  });
  const log = async words => {
    // A player at rest can tell its time more than once.
    const read = () => document.querySelector('[data-testid=log]').textContent.trim().replace(/( \d)\1+/g, '$1');
    await page.waitForFunction(`(${read})() === ${JSON.stringify(words)}`, null, {timeout: 10000}).catch(() => {});
    expect(await page.evaluate(read)).toBe(words);
  };
  const shows = number => page.waitForFunction(number => frames.at(-1) === number, number, {polling: 5});
  const time = () => page.evaluate(() => document.querySelector('exact-video').currentTime);
  /** Presses `name` when the page shows a frame from `number` on. */
  const pressAt = (number, name) => page.evaluate(async ([number, name]) => {
    while (!(frames.at(-1) >= number)) await new Promise(requestAnimationFrame);
    seeks = 0;
    [...document.querySelectorAll('button')].find(button => button.textContent === name).click();
  }, [number, name]);
  return {page, press, pressAt, log, shows, time};
}

/** What a pass showed from its first cut on. A later pass opens on the last frame of the one before. */
const opened = frames => frames.slice(frames.findIndex(frame => frame < 30));

/** Whether each `last` frame comes before its `first`, to within one frame. */
function joined(frames, joins) {
  return joins.every(([last, first]) => {
    const at = frames.findIndex(frame => frame > last + 1);
    return Math.abs(frames[at - 1] - last) < 2 && Math.abs(frames[at] - first) < 2;
  });
}

for (const engine of engines) {
  test(`${engine}: each cut follows the last one within a frame, and nothing seeks`, async () => {
    const {page, press, log} = await open(engine);
    const seen = [];
    // A busy machine can hold one pass up at a join. Players that seek never make a clean one.
    for (let passes = 0; ; passes++) {
      expect(passes, JSON.stringify(seen)).toBeLessThan(6);
      await page.evaluate(() => { frames.length = seeks = 0; audible.clear(); });
      await press('Play');
      await page.waitForFunction(() => /pause ended$/.test(document.querySelector('[data-testid=log]').textContent) && shown().paused);
      const pass = await page.evaluate(() => ({frames, seeks, audible: [...audible]}));
      pass.frames = opened(pass.frames);
      seen.push(pass);
      if (!passes) await log('playing 1 ended 3 ended pause ended');
      // The second pass begins with a move to the start.
      if (pass.seeks <= Math.min(passes, 1) && joined(pass.frames, [[29, 60], [89, 105]]) && String(pass.audible) === '1') break;
    }
    expect(seen.at(-1).frames.at(-1)).toBeGreaterThan(117);
    await page.close();
  }, 90000);

  test(`${engine}: a move is in seconds of the file, and one into a gap goes to the next cut`, async () => {
    const {page, press, log, shows, time} = await open(engine);
    await press('Gap');
    await shows(60);
    await log('seeked');
    expect(await time()).toBeCloseTo(2, 2);
    await press('Late');
    await shows(114);
    expect(await time()).toBeCloseTo(3.8, 2);
    await press('Past');
    await shows(119);
    expect(await time()).toBe(4);
    // As at the end of a file, Play starts the list again.
    await press('Play');
    await page.waitForFunction(() => frames.at(-1) < 30);
    await page.close();
  }, 60000);

  test(`${engine}: autoplay starts with the first cut`, async () => {
    const {page, press, log} = await open(engine);
    await press('Start');
    await log('ended ended');
    const frames = await page.evaluate(() => globalThis.frames.slice(1));
    expect(frames.length > 10 && frames.every(frame => frame > 28 && frame < 62 || frame > 87), JSON.stringify(frames)).toBe(true);
    await page.close();
  }, 60000);

  test(`${engine}: a changed list keeps the place`, async () => {
    const {page, press, pressAt, shows, time} = await open(engine);
    await press('Gap');
    await shows(60);
    await press('Play');
    await pressAt(65, 'Grown');
    // The new end counts, and the picture goes on to it.
    await page.waitForFunction(() => frames.some(frame => frame > 95 && frame < 102));
    expect(await page.evaluate(() => frames.slice(frames.indexOf(60)).every((frame, i, all) => !i || frame > all[i - 1]))).toBe(true);
    await page.waitForFunction(() => shown().paused);
    await press('Gap');
    await shows(60);
    // The place is now in a gap.
    await press('Other');
    await shows(90);
    expect(await time()).toBeCloseTo(3, 2);
    await page.close();
  }, 60000);

  test(`${engine}: a wrong list keeps the last one, and a file can be too short for its list`, async () => {
    const {page, press, log, shows} = await open(engine);
    await press('Wrong');
    await log('invalid-value');
    await press('Long');
    await log('invalid-value invalid-value');
    await press('Gap');
    // The file has no second cut in this list.
    await shows(29);
    await press('Hide');
    await page.waitForFunction(() => !videos().length);
    await press('Hide');
    await log('invalid-value invalid-value 1 seeked invalid-value');
    // What the file has of the list plays.
    await press('Play');
    await page.waitForFunction(() => / playing .*pause .*ended/.test(document.querySelector('[data-testid=log]').textContent));
    await shows(29);
    await page.close();
  }, 60000);

  test(`${engine}: a video that comes later has its settings, and its events are those of one player`, async () => {
    const {page, press, log, shows} = await open(engine, undefined, 'late/');
    const settings = () => page.evaluate(() => {
      const {muted, volume, playbackRate, preservesPitch} = shown();
      return [muted, volume, playbackRate, preservesPitch];
    });
    await shows(30);
    expect(await settings()).toEqual([true, 0.5, 2, false]);
    // The app asked for no move.
    await log('volumechange canplay');
    await press('Unmute');
    await log('volumechange canplay volumechange');
    await press('Play');
    await log('volumechange canplay volumechange playing 2 ended ended');
    expect(await settings()).toEqual([false, 0.5, 2, false]);
    // Another file keeps them.
    const file = await page.evaluate(() => shown().currentSrc);
    await press('Other');
    await page.waitForFunction(file => shown().currentSrc !== file && shown().readyState > 2, file);
    await shows(30);
    expect(await settings()).toEqual([false, 0.5, 2, false]);
    await page.close();
  }, 60000);

  test(`${engine}: a video without a usable list waits for one`, async () => {
    const {page, press, log, shows} = await open(engine, undefined, 'alone/', 'Wrong');
    await log('invalid-value');
    // The file ends before this list starts.
    await press('Beyond');
    await log('invalid-value invalid-value');
    await page.waitForTimeout(500);
    expect(await page.evaluate(() => shown().paused)).toBe(true);
    await log('invalid-value invalid-value');
    await press('Good');
    await log('invalid-value invalid-value playing');
    await shows(119);
    const frames = await page.evaluate(() => globalThis.frames.slice(1));
    expect(frames.every(frame => frame > 28 && frame < 62 || frame > 87), JSON.stringify(frames)).toBe(true);
    await page.close();
  }, 60000);

  test(`${engine}: another file starts by itself with autoplay`, async () => {
    const {page, press, log, shows} = await open(engine, undefined, 'alone/', 'Auto');
    await log('ended ended');
    await press('Other');
    await log('ended ended ended ended');
    await shows(119);
    // The list that comes with the next file is wrong.
    await press('Mistake');
    await log('ended ended ended ended invalid-value');
    await page.waitForFunction(() => shown().readyState > 2);
    await page.waitForTimeout(500);
    expect(await page.evaluate(() => shown().paused)).toBe(true);
    await press('Good');
    await log('ended ended ended ended invalid-value ended ended');
    await page.close();
  }, 60000);

  test(`${engine}: every element has disableremoteplayback`, async () => {
    const {page, press} = await open(engine, undefined, 'alone/', 'Auto');
    const all = local => page.waitForFunction(local => videos().length > 1 && videos().every(video => video.hasAttribute('disableremoteplayback') === local), local, {timeout: 5000});
    await all(true);
    await press('Cast');
    await all(false);
    await page.close();
  }, 60000);

  test(`${engine}: a longer list starts no video that nobody started`, async () => {
    const {page, press, log, time} = await open(engine, undefined, 'alone/', 'Still');
    await press('Past');
    await log('seeked');
    await press('Longer');
    await page.waitForTimeout(500);
    await log('seeked');
    expect(await page.evaluate(() => shown().paused)).toBe(true);
    expect(await time()).toBeCloseTo(3, 1);
    await page.close();
  }, 60000);

  test(`${engine}: a new speed starts the next element in time`, async () => {
    // A browser tells the time only four times a second. This one never does.
    const init = () => {
      const add = EventTarget.prototype.addEventListener, {play} = HTMLMediaElement.prototype;
      HTMLVideoElement.prototype.addEventListener = function (type) {
        if (type !== 'timeupdate') add.apply(this, arguments);
      };
      globalThis.starts = [];
      HTMLVideoElement.prototype.play = function () {
        if (globalThis.shown && this !== shown()) starts.push(shown().currentTime);
        return play.call(this);
      };
    };
    const seen = [];
    for (let passes = 0; ; passes++) {
      expect(passes, JSON.stringify(seen)).toBeLessThan(6);
      const {page, press, pressAt} = await open(engine, init, 'late/');
      await press('Slow');
      await press('Play');
      await pressAt(32, 'Fast');
      await page.waitForFunction(() => starts.length);
      seen.push(await page.evaluate(() => starts[0]));
      await page.close();
      // At the old speed, its time comes at 1.8.
      if (seen.at(-1) < 1.6) break;
    }
  }, 90000);

  test(`${engine}: where the next element gets no sound, the one that shows seeks`, async () => {
    const {page, press, log} = await open(engine, () => {
      const muted = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, 'muted');
      Object.defineProperty(HTMLMediaElement.prototype, 'muted', {
        ...muted,
        set(value) {
          muted.set.call(this, value);
          if (!value && this.previousSibling) this.pause();
        },
      });
    });
    await press('Play');
    await log('playing 1 ended 3 ended pause ended');
    const frames = await page.evaluate(() => globalThis.frames);
    expect(await page.evaluate(() => seeks)).toBeGreaterThan(1);
    expect(frames.some(frame => frame >= 60 && frame < 90) && frames.some(frame => frame > 104), JSON.stringify(frames)).toBe(true);
    // The moves of the player itself hide none that the app asks for.
    await press('Late');
    await log('playing 1 ended 3 ended pause ended seeked');
    await page.close();
  }, 60000);
}

test('chromium: the screen goes from one cut to the next with no other picture between them', async () => {
  const {page, press} = await open('chromium');
  const {x, y} = await page.locator('exact-video').boundingBox();
  const cdp = await page.context().newCDPSession(page);
  let shots = [];
  cdp.on('Page.screencastFrame', ({data, sessionId}) => {
    shots.push(data);
    cdp.send('Page.screencastFrameAck', {sessionId}).catch(() => {});
  });
  const seen = [];
  for (let passes = 0; ; passes++) {
    expect(passes, JSON.stringify(seen)).toBeLessThan(6);
    shots = [];
    await cdp.send('Page.startScreencast', {format: 'png'});
    await press('Play');
    await page.waitForFunction(() => !shown().paused);
    await page.waitForFunction(() => shown().paused);
    await cdp.send('Page.stopScreencast');
    const numbers = await page.evaluate(async ([shots, x, y]) => {
      const numbers = [];
      for (const shot of shots) {
        const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${shot}`)).blob());
        const context = new OffscreenCanvas(image.width, image.height).getContext('2d'), scale = image.width / innerWidth;
        context.drawImage(image, 0, 0);
        numbers.push(Array.from({length: 8}, (_, i) => context.getImageData((x + 8 + i * 16) * scale, (y + 16) * scale, 1, 1).data[0] > 127 ? 1 : 0).reduce((all, bit) => all * 2 + bit, 0) - 1);
      }
      return numbers;
    }, [shots, x, y]);
    const pass = opened(numbers).filter((number, i, all) => number !== all[i - 1]);
    seen.push(pass);
    if (joined(pass, [[29, 60], [89, 105]]) && pass.every(number => number < 31 || number > 58 && number < 91 || number > 103 && number < 120)) break;
  }
  await page.close();
}, 90000);

test('chromium: the sound goes on across a cut, and none of a gap is heard', async () => {
  const {page, press} = await open('chromium');
  await press('Hide');
  await page.evaluate(async () => {
    const context = new AudioContext({sampleRate: 48000});
    const source = `registerProcessor('record', class extends AudioWorkletProcessor {
      process([[samples]]) {
        this.port.postMessage(samples?.slice() ?? new Float32Array(128));
        return true;
      }
    })`;
    await context.resume();
    await context.audioWorklet.addModule(URL.createObjectURL(new Blob([source], {type: 'text/javascript'})));
    const record = new AudioWorkletNode(context, 'record', {channelCount: 1, channelCountMode: 'explicit'});
    globalThis.sound = [];
    record.port.onmessage = ({data}) => sound.push(...data);
    record.connect(context.destination);
    const make = document.createElement;
    document.createElement = function (name) {
      const element = make.apply(this, arguments);
      if (name === 'video') context.createMediaElementSource(element).connect(record);
      return element;
    };
  });
  await press('Hide');
  await page.waitForFunction(() => shown()?.readyState > 2);
  const seen = [];
  for (let passes = 0; ; passes++) {
    expect(passes, JSON.stringify(seen)).toBeLessThan(6);
    await page.evaluate(() => { sound.length = 0; });
    await press('Play');
    await page.waitForFunction(() => !shown().paused);
    await page.waitForFunction(() => shown().paused && !document.querySelector('exact-video').seeking);
    // The tone of each 10 ms, or 0 for silence.
    const tones = await page.evaluate(() => Array.from({length: Math.floor(sound.length / 480)}, (_, i) => {
      const part = sound.slice(i * 480, (i + 1) * 480), loud = Math.hypot(...part) > 0.1;
      return loud ? part.filter((sample, i) => i && sample >= 0 !== part[i - 1] >= 0).length * 50 : 0;
    }));
    const heard = tones.slice(tones.findIndex(Boolean), tones.findLastIndex(Boolean) + 1);
    const lasts = hertz => heard.filter(tone => Math.abs(tone - hertz) <= 50).length;
    seen.push([500, 700, 900, 1100, 0].map(lasts));
    const [first, gap, second, third] = seen.at(-1);
    if (heard.every(Boolean) && first > 85 && gap < 5 && second > 85 && third > 40) break;
  }
  await page.close();
}, 90000);
