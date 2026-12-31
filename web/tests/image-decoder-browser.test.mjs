/** Pictures in a format that only a module of the app reads. */
import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {staticPublication} from '../serve/static-publication.mjs';
import {scriptIn, until, webPublisher} from './support/browser.mjs';

// `DOT`, a colour, the decoded size and the original size. A file that ends early is damaged.
const dot = (rgb, size = [2, 1], natural = size) => Buffer.from([...Buffer.from('DOT'), ...rgb, ...size, ...natural]);
const BLUE = [0, 0, 255], GREEN = [0, 128, 0];
const decoder = `import address from './noop.wasm';
const ready = WebAssembly.instantiateStreaming(fetch(new URL(address, import.meta.url)));
export async function decode(file) {
  if (String.fromCharCode(...file.subarray(0, 3)) !== 'DOT') return null;
  await ready;
  if (file.length < 10) throw new Error('the dot ends early');
  const [r, g, b, width, height, across, down] = file.subarray(3);
  const data = new Uint8Array(width * height * 4).map((_, i) => [r, g, b, 255][i % 4]);
  const natural = {width: across, height: down};
  // A green picture comes as an ImageBitmap.
  if (g) return Object.assign(await createImageBitmap(new ImageData(new Uint8ClampedArray(data), width, height)), {natural});
  return {width, height, data, natural};
}`;
const contract = `use name from "local/dots"
component App:
  resource label = name() as shape string else empty()
  state source = "/photos/blue.dot"
  state log = ""
  action loaded(e: ImageLoadEvent):
    log = \`\${log}\${e.naturalWidth}x\${e.naturalHeight} \`
  action failed(reason: string):
    log = \`\${log}\${reason} \`
  action change(to: string):
    source = to
  action receive(files: Picked[]):
    match first(files)
      case some(file)
        source = file.path
      case none
  view:
    column align-items="start":
      image source alt="Blue dot" width=100 height=100 object-fit="contain" load=loaded error=failed testId="photo"
      image "assets/green.dot" alt="Packaged" testId="packaged"
      input id="files" aria-label="Files" type="file" change=receive
      button "Damaged" press=change("/photos/damaged.dot")
      button "Unknown" press=change("/photos/unknown.dot")
      button "Missing" press=change("/photos/missing.dot")
      button "Large" press=change("/photos/large.dot")
      button "Reduced" press=change("/photos/reduced.dot")
      button "Plain" press=change("/photos/plain.svg")
      text log testId="log"
      text label
`;
const files = {
  'app.json': JSON.stringify({app: {name: 'Dots', id: 'org.example.dots'}, modules: ['app-sources'], packages: ['local/dots'],
    host: {web: {csp: {'connect-src': ['https://api.example'], 'img-src': ['https://photos.example']}}}}),
  'app.contract': contract,
  'app.ts': `export const pickFiles = (files: File[]) => files.map(f => ({path: URL.createObjectURL(f), name: f.name, type: f.type, size: f.size}));`,
  'assets/green.dot': dot(GREEN, [2, 2], [40, 40]),
  'modules/dots/module.contract': 'module:\n  read name() -> string\n',
  'modules/dots/web/index.mjs': `export const name = () => 'Dots';`,
  'modules/dots/web/image-decoder.mjs': decoder,
  'modules/dots/web/noop.wasm': Buffer.from([0, 97, 115, 109, 1, 0, 0, 0]),
};
const photos = {
  blue: dot(BLUE), damaged: Buffer.from('DOT'), unknown: Buffer.from('????'), reduced: dot(BLUE, [2, 1], [80, 40]),
  large: Buffer.alloc((8 << 20) + 1, 'DOT'),
  plain: Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="8" height="4"><path fill="red" d="M0 0h8v4H0z"/></svg>'),
};
const engine = process.env.EXACT_WINDOW_BROWSER ?? 'chromium';
let root, browser;
beforeAll(async () => {
  root = mkdtempSync(join(tmpdir(), 'exact-image-decoder-'));
  browser = await suiteBrowser(engine);
}, 120_000);
afterAll(async () => {
  await browser?.close();
  if (root) rmSync(root, {recursive: true, force: true});
});

function publish(name, changes = {}, ...flags) {
  const app = join(root, name), site = join(root, name + '-site' + flags.join(''));
  for (const [file, bytes] of Object.entries({...files, ...changes})) {
    if (bytes == null) continue;
    mkdirSync(dirname(join(app, file)), {recursive: true});
    writeFileSync(join(app, file), bytes);
  }
  const build = Bun.spawnSync([webPublisher(process.env.EXACT_BIN), '--static-web', 'build', app, '--out', site, '--json', ...flags]);
  if (build.exitCode !== 0) throw new Error(build.stdout.toString() + build.stderr.toString());
  writeFileSync(site + '.json', build.stdout);
  return site;
}

/** Serves the site under its own policy, and the photos beside it. */
async function open(site) {
  const serve = staticPublication(site), asked = [], {found: {policy}} = await serve('/');
  const server = Bun.serve({hostname: '127.0.0.1', port: 0, async fetch(request) {
    const {pathname} = new URL(request.url);
    asked.push(pathname);
    const [, photo] = /^\/photos\/(\w+)\./.exec(pathname) ?? [];
    if (!photo) {
      const {found} = await serve(pathname);
      if (!found) return new Response(null, {status: 404});
      const headers = {'content-type': pathname === '/' ? 'text/html; charset=utf-8' : Bun.file(pathname).type};
      if (found.policy) headers['content-security-policy'] = found.policy;
      return new Response(found.body, {headers});
    }
    const type = photo === 'plain' ? 'image/svg+xml' : 'application/octet-stream';
    return new Response(photos[photo], {status: photos[photo] ? 200 : 404, headers: {'content-type': type}});
  }});
  const page = await browser.newPage(), logs = [];
  page.setDefaultTimeout(10_000);
  page.on('console', message => logs.push(message.text()));
  page.on('pageerror', error => logs.push('pageerror ' + error.message));
  await page.goto(server.url.href);
  const log = async wanted => {
    let seen;
    await until(async () => (seen = await page.getByTestId('log').textContent()).trim() === wanted, 'log').catch(() => {});
    // An event that came twice adds to the text by the next frames.
    await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
    seen = await page.getByTestId('log').textContent();
    expect(seen.trim()).toBe(wanted);
  };
  /** The colours at these points of the photo's box. */
  const colours = async (id, points) => {
    const source = (await page.getByTestId(id).screenshot()).toString('base64');
    return page.evaluate(async ({source, points}) => {
      const shot = new Image();
      shot.src = 'data:image/png;base64,' + source;
      await shot.decode();
      const canvas = document.createElement('canvas');
      [canvas.width, canvas.height] = [shot.width, shot.height];
      const pen = canvas.getContext('2d');
      pen.drawImage(shot, 0, 0);
      return points.map(([x, y]) => [...pen.getImageData(x, y, 1, 1).data].slice(0, 3));
    }, {source, points});
  };
  const press = name => page.getByRole('button', {name}).click();
  return {page, policy, logs, asked, log, colours, press, async close() { await page.context().close(); server.stop(true); }};
}

test.each([['release'], ['development', '--dev']])('a module decodes the pictures that the browser cannot read, in %s', async (name, ...flags) => {
  const site = publish(name, {}, ...flags);
  const {page, policy, logs, asked, log, colours, press, close} = await open(site);
  expect(policy).toContain("worker-src 'self'");
  expect(policy).toContain("connect-src 'self' https://api.example https://photos.example blob:");
  try {
    await log('2x1');
    // `contain` leaves the box above and below a picture of two by one white.
    expect(await colours('photo', [[50, 50], [2, 50], [50, 10]])).toEqual([BLUE, BLUE, [255, 255, 255]]);
    await page.getByRole('img', {name: 'Blue dot'}).waitFor();
    // The packaged one has the size of its original.
    await until(async () => page.getByTestId('packaged').evaluate(image => image.srcset && image.complete), 'packaged picture');
    expect(await page.getByTestId('packaged').evaluate(image => [image.naturalWidth, image.naturalHeight, image.clientWidth, image.clientHeight])).toEqual([40, 40, 40, 40]);
    expect(await colours('packaged', [[20, 20]])).toEqual([GREEN]);

    await press('Reduced');
    await log('2x1 80x40');
    // The old picture leaves with its address, and a picture that the browser reads needs no decoder.
    await press('Plain');
    await log('2x1 80x40 8x4');
    expect(await colours('photo', [[50, 50]])).toEqual([[255, 0, 0]]);

    await page.getByLabel('Files').setInputFiles({name: 'mine.dot', mimeType: '', buffer: dot(BLUE, [4, 4])});
    await log('2x1 80x40 8x4 4x4');
    expect(await colours('photo', [[50, 10]])).toEqual([BLUE]);
    expect(asked.filter(path => path.startsWith('/exact-pkg/image-decoder/') && path.endsWith('.mjs'))).toHaveLength(1);

    let told = '2x1 80x40 8x4 4x4';
    for (const [button, reason] of [['Damaged', 'the dot ends early'], ['Unknown', 'no decoder of the app reads this format'],
      ['Missing', 'HTTP 404'], ['Large', 'the file is larger than 8 MiB']]) {
      await press(button);
      await log(told += ' error');
      expect(logs.filter(line => line.startsWith('exact: ')).at(-1)).toEndWith(reason);
    }
    // A failure does not stop the decoder.
    await press('Reduced');
    await log(told + ' 80x40');
    expect(logs.filter(line => line.startsWith('pageerror') || /security policy/i.test(line))).toEqual([]);
  } finally {
    await close();
  }
}, 60_000);

test('a stand-in waits for the decoder and fades to its picture', async () => {
  const source = contract.replace(/(image source.*) testId/, '$1 placeholder="/photos/plain.svg" fadeDuration=100 testId');
  const {page, log, colours, close} = await open(publish('stand-in', {'app.contract': source}));
  try {
    await log('2x1');
    await page.waitForFunction(() => !document.querySelector('[data-testid=photo]').getAnimations().length);
    expect(await colours('photo', [[50, 50], [50, 10]])).toEqual([BLUE, [255, 255, 255]]);
  } finally {
    await close();
  }
}, 60_000);

test('only a page with a picture that needs the decoder loads it', async () => {
  const readable = contract.replace('/photos/blue.dot', '/photos/plain.svg').replace(/.*green\.dot.*\n/, '');
  const {asked, log, close} = await open(publish('readable', {'app.contract': readable}));
  try {
    await log('8x4');
    expect(asked.filter(path => path.includes('image-decoder') || path.endsWith('.wasm'))).toEqual([]);
  } finally {
    await close();
  }
  // Without the decoder, and without an image, a page keeps its bytes.
  const html = site => readFileSync(join(site, 'index.html'), 'utf8');
  const without = publish('without', {'app.contract': readable, 'modules/dots/web/image-decoder.mjs': null});
  expect(html(without)).not.toContain('FinalizationRegistry');
  const refused = await open(publish('refused', {'modules/dots/web/image-decoder.mjs': null}));
  try {
    await refused.log('error');
    expect(refused.policy).toContain("worker-src 'none'");
  } finally {
    await refused.close();
  }
  const bare = publish('bare', {'app.contract': readable.replace(/.*image source.*\n/, '').replace(/  action loaded[^]*?\n  action failed/, '  action failed')});
  expect(html(bare)).not.toContain('FinalizationRegistry');
  expect(scriptIn(bare, 'exact-pkg/image-decoder/**')).toBeUndefined();
}, 60_000);

test('an embedded module finds the decoder beside itself', async () => {
  const site = publish('embed', {}, '--embed'), asked = [];
  const server = Bun.serve({hostname: '127.0.0.1', port: 0, fetch(request) {
    const {pathname} = new URL(request.url);
    asked.push(pathname);
    if (pathname === '/embed/') return new Response('<!doctype html><main></main>', {headers: {'content-type': 'text/html'}});
    if (pathname.startsWith('/photos/')) return new Response(photos.blue);
    if (!pathname.startsWith('/embed/')) return new Response(null, {status: 404});
    return new Response(Bun.file(join(site, pathname.slice('/embed'.length))));
  }});
  const page = await browser.newPage();
  page.setDefaultTimeout(10_000);
  try {
    await page.goto(server.url.href + 'embed/');
    await page.evaluate(async () => { window.app = (await import('./index.js')).mount(document.querySelector('main')); });
    await page.waitForFunction(() => window.app && [...document.querySelectorAll('*')].map(n => n.shadowRoot ?? n)
      .some(n => n.querySelector?.('[data-testid=photo]')?.naturalWidth === 2));
    expect(asked.some(path => path.startsWith('/embed/exact-pkg/image-decoder/'))).toBe(true);
  } finally {
    await page.context().close();
    server.stop(true);
  }
}, 60_000);

test('a decoder without `decode` stops the build', () => {
  expect(() => publish('unnamed', {'modules/dots/web/image-decoder.mjs': 'export const read = 1;'})).toThrow(/image-decoder\.mjs.*No matching export.*decode/);
});
