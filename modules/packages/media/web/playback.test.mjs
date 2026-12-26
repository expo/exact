import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {extname, join} from 'node:path';
import {suiteBrowser} from '../../../../tools/browser/launch.mjs';
import {webContentType} from '../../../../web/serve/serve.mjs';
import {policyOf} from '../../../../web/tests/route-loading/publication-host.mjs';
import {webPublisher} from '../../../../web/tests/support/browser.mjs';

const cli = webPublisher(process.env.EXACT_WEB_PUBLISHER);
const engines = ['chromium', ...(process.platform === 'darwin' ? ['webkit', 'firefox'] : [])];
const manifest = {app: {id: 'dev.exact.level', name: 'Level'}, packages: ['@exact/media']};
/** The level of each second of a test sound. */
const loudness = [0.5, 0.5, 0.1, 0.1, 0.8, 0.8];

/** A tone of 440 Hz whose level changes by the second, as 16-bit PCM. */
function wav(rate, levels) {
  const samples = rate * levels.length, out = Buffer.alloc(44 + samples * 2);
  out.write('RIFF', 0);
  out.writeUInt32LE(36 + samples * 2, 4);
  out.write('WAVEfmt ', 8);
  [16, 1 | 1 << 16, rate, rate * 2, 2 | 16 << 16].forEach((word, i) => out.writeUInt32LE(word, 16 + i * 4));
  out.write('data', 36);
  out.writeUInt32LE(samples * 2, 40);
  for (let i = 0; i < samples; i++) {
    const level = levels[Math.floor(i / rate)];
    out.writeInt16LE(Math.round(32767 * level * Math.sin(2 * Math.PI * 440 * i / rate)), 44 + i * 2);
  }
  return out;
}

const sounds = {
  'note.wav': wav(44100, loudness),
  'phone.wav': wav(8000, loudness),
  'next.wav': wav(44100, [0.3, 0.3, 0.3, 0.3, 0.3, 0.3]),
  'long.wav': wav(8000, Array(601).fill(0.5)),
};

const player = names => `use playbackLevel from "@exact/media"

component App:
  resource level = playbackLevel(id="note") as shape number
  state paused = true
  state at = 0
  state volume = 1
  state muted = false
  state reading = true
  action toggle:
    paused = !paused
  action halted:
    paused = true
  action next:
    at = at + 1
  action quiet:
    volume = 0.5
  action mute:
    muted = true
  view:
    column gap=12:
      audio [${names.map(name => `"${name}"`).join(', ')}].at(at) ?? "" id="note" paused=paused volume=volume muted=muted ended=halted
      button "Play" press=toggle
      button "Next" press=next
      button "Quiet" press=quiet
      button "Mute" press=mute
      text level.toString() testId="level"
      text (failed(level) ? "failed" : "") testId="failed"
`;

let work, own, other, asked = [];
/** Serves the sounds, and `site` if this is the page's own origin. */
const serve = site => Bun.serve({
  hostname: '127.0.0.1', port: 0,
  async fetch(request) {
    const {pathname} = new URL(request.url), sound = sounds[pathname.split('/').at(-1)];
    if (sound) {
      asked.push(request.headers.get('sec-fetch-dest') || 'unknown');
      const range = /bytes=(\d+)-(\d*)/.exec(request.headers.get('range') ?? '');
      const from = Number(range?.[1] ?? 0), to = Math.min(sound.length - 1, Number(range?.[2] || sound.length - 1));
      return new Response(sound.subarray(from, to + 1), {
        status: range ? 206 : 200,
        headers: {
          'content-type': 'audio/wav', 'accept-ranges': 'bytes',
          ...(range && {'content-range': `bytes ${from}-${to}/${sound.length}`}),
        },
      });
    }
    const file = site && Bun.file(join(site(), pathname.endsWith('/') ? pathname + 'index.html' : pathname));
    if (!file || !await file.exists()) return new Response('', {status: 404});
    const headers = {'content-type': webContentType(pathname.endsWith('/') ? 'index.html' : pathname)};
    if (headers['content-type'].startsWith('text/html'))
      headers['content-security-policy'] = policyOf(await file.text());
    return new Response(file, {headers});
  },
});

beforeAll(() => {
  work = mkdtempSync(join(tmpdir(), 'exact-level-'));
  own = serve(() => work);
  other = serve();
});
afterAll(() => {
  own?.stop(true);
  other?.stop(true);
  rmSync(work, {recursive: true, force: true});
});

function build(name, text, settings = manifest) {
  const app = join(work, name + '-app'), out = join(work, name);
  mkdirSync(app, {recursive: true});
  writeFileSync(join(app, 'app.json'), JSON.stringify(settings));
  writeFileSync(join(app, 'app.contract'), text);
  const built = Bun.spawnSync([cli, '--static-web', 'build', app, '--out', out, '--json']);
  return {out, code: built.exitCode, text: built.stdout.toString()};
}

async function open(engine, name) {
  const page = await (await suiteBrowser(engine)).newPage();
  page.setDefaultTimeout(20000);
  asked = [];
  await page.addInitScript(() => {
    globalThis.contexts = 0;
    for (const name of ['AudioContext', 'webkitAudioContext']) if (globalThis[name])
      globalThis[name] = class extends globalThis[name] { constructor(...args) { super(...args); globalThis.contexts++; } };
  });
  await page.goto(new URL(`${name}/`, own.url).href);
  await page.locator('audio').waitFor({state: 'attached'});
  const press = name => page.getByRole('button', {name}).click();
  /** `[seconds, level]` pairs, read together until the player reaches `until`. */
  const follow = until => page.evaluate(async until => {
    const sound = document.querySelector('audio'), level = document.querySelector('[data-testid=level]'), out = [];
    while (sound.currentTime < until && !sound.paused) {
      out.push([sound.currentTime, Number(level.textContent)]);
      await new Promise(done => setTimeout(done, 25));
    }
    return out;
  }, until);
  const level = value => page.waitForFunction(value => {
    const now = Number(document.querySelector('[data-testid=level]').textContent);
    return Math.abs(now - value) < 0.02;
  }, value);
  return {page, press, follow, level};
}

/** Each reading of the inner part of a second is the level of that second in the file. */
function matches(read, levels = loudness) {
  const inner = read.filter(([at]) => at > 0.6 && at % 1 > 0.3 && at % 1 < 0.95);
  expect(inner.length).toBeGreaterThan(10);
  for (const [at, level] of inner) expect(Math.abs(level - levels[Math.floor(at)]), `${level} at ${at}`).toBeLessThan(0.02);
}

for (const engine of engines) {
  test(`${engine}: the level is that of the file at the player's time`, async () => {
    expect(build('note', player(['assets/note.wav', 'assets/next.wav', 'assets/phone.wav'])).code).toBe(0);
    const app = await open(engine, 'note');
    await app.page.waitForFunction(() => document.querySelector('audio').readyState > 0);
    await app.level(0);
    expect(asked.filter(kind => kind === 'empty')).toEqual([]);
    await app.press('Play');
    matches(await app.follow(5));
    expect(asked.filter(kind => kind === 'empty')).toEqual(['empty']);
    await app.press('Quiet');
    await app.level(0.4);
    await app.level(0);
    expect(await app.page.evaluate(() => document.querySelector('audio').ended)).toBe(true);
    // The next file, and its level at once after a start.
    await app.press('Next');
    await app.press('Play');
    await app.level(0.15);
    await app.press('Mute');
    await app.level(0);
    await app.press('Play');
    expect(await app.page.evaluate(() => document.querySelector('audio').paused)).toBe(true);
    // The player's own output never passes through Web Audio.
    expect(await app.page.evaluate(() => contexts)).toBe(0);
    await app.page.close();
  }, 60000);

  test(`${engine}: a file of 8 kHz has a level, and a pause has none`, async () => {
    expect(build('phone', player(['assets/phone.wav'])).code).toBe(0);
    const app = await open(engine, 'phone');
    await app.press('Play');
    matches(await app.follow(2));
    await app.press('Play');
    await app.level(0);
    await app.press('Play');
    await app.level(0.1);
    await app.page.close();
  }, 60000);

  test(`${engine}: a sound that cannot be read plays on`, async () => {
    const far = new URL('note.wav', other.url).href;
    for (const [name, file] of [['far', far], ['long', 'assets/long.wav']]) {
      expect(build(name, player([file])).code).toBe(0);
      const app = await open(engine, name);
      await app.press('Play');
      await app.page.waitForFunction(() => document.querySelector('[data-testid=failed]').textContent === 'failed');
      const before = await app.page.evaluate(() => document.querySelector('audio').currentTime);
      await app.page.waitForFunction(before => document.querySelector('audio').currentTime > before + 0.5, before);
      if (name === 'long') expect(asked.filter(kind => kind === 'empty')).toEqual([]);
      await app.page.close();
    }
  }, 60000);
}

test('a page carries only the half of the package that it reads', () => {
  const files = name => readdirSync(join(work, name, 'exact-pkg/media')).sort();
  expect(build('only', player(['assets/note.wav'])).code).toBe(0);
  expect(files('only')).toEqual(['playback.mjs']);
  const recorder = `use audioLevel, startAudioRecording from "@exact/media"
component App:
  resource level = audioLevel() as shape number
  action record:
    startAudioRecording()
  view:
    column:
      button "Record" press=record
      text level.toString()
`;
  const microphone = {...manifest, grants: ['media.microphone']};
  expect(build('recorder', recorder, microphone).code).toBe(0);
  expect(files('recorder')).toEqual(['audio.mjs']);
  const runtime = name => readdirSync(join(work, name)).filter(file => file.startsWith('exact-modules.'))
    .map(file => readFileSync(join(work, name, file), 'utf8')).join('');
  expect(runtime('only')).toContain('signal, options');
  expect(runtime('recorder')).not.toContain('signal, options');
});

test('the build names an id that no audio has', () => {
  const source = player(['assets/note.wav']);
  for (const [text, reason] of [
    [source.replace('id="note" paused', 'id="other" paused'), 'playbackLevel needs a sound. Pass the id of an audio.'],
    [source.replace('testId="level"', 'id="title"').replace('id="note")', 'id="title")'), 'The id `title` belongs to'],
  ]) {
    const built = build('wrong', text);
    expect(built.code).not.toBe(0);
    expect(built.text).toContain(reason);
  }
});
