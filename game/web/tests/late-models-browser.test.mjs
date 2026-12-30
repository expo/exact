// A Contract app loads converted uploads into a running world (LLP 1183.007 L6): the page, the game
// and the converter are the ones that ship.
import { afterAll, beforeAll, expect, setDefaultTimeout, test } from 'bun:test';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { crc32, deflateSync } from 'node:zlib';
import { suiteBrowser } from '../../../tools/browser/launch.mjs';
import { decodePng } from '../../../tools/browser/png.mjs';
import { serveStatic, staticPublication } from '../../../web/serve/serve.mjs';
import { serve } from '../build.mjs';
import { assertMessagesRun, ownedCases } from './messages.mjs';
import { webPublisher } from '../../../web/tests/support/browser.mjs';
import { createServer } from 'node:http';

setDefaultTimeout(60_000);
const root = resolve(import.meta.dir, '../../..');
// The headless shell presents a WebGPU canvas only when Skia draws with Vulkan too.
const SOFTWARE = ['--enable-unsafe-webgpu', '--use-webgpu-adapter=swiftshader', '--use-angle=swiftshader', '--enable-features=Vulkan', '--use-vulkan=swiftshader', '--disable-vulkan-surface'];
// The page can lose the worker's device, and hears of each one it asks for.
const LOSING = `const ask = GPUAdapter.prototype.requestDevice, devices = new BroadcastChannel('devices');
GPUAdapter.prototype.requestDevice = async function(...args) {
  const device = await ask.apply(this, args);
  new BroadcastChannel('lose').onmessage = () => device.destroy();
  devices.postMessage(1);
  return device;
};
`;
const APP = `component App:
  mutation shown as shape bool
  state file = ""
  action load(url: string):
    send shown = loadModel("world", "stage", url)
  action elsewhere:
    send shown = loadModel("world", "attic", "/models/red.model")
  action clear:
    send shown = unloadModel("world", "stage")
  action name(value: string):
    file = value
  view:
    column:
      canvas surface=world(allowFallback=true) width=240 height=240
${['red', 'blue', 'green', 'large', 'missing'].map(name => `      button "${name}" press=load("/models/${name}.model") testId="${name}"\n`).join('')}      input value=file input=name testId="file" aria-label="File"
      button "Picked" press=load(file) testId="picked"
      button "Elsewhere" press=elsewhere testId="elsewhere"
      button "Clear" press=clear testId="clear"
      text (failed(shown) ? "refused" : pending(shown) ? "loading" : (shown ?? false) ? "shown" : "empty") testId="answer"
      text match failure(shown) { case some(why) => why.message, case none => "" } testId="why"
`;

/** A `.glb` with one flat grid of `cells` by `cells`, two units wide, that faces the camera. */
function grid(cells, { colour = [1, 1, 1, 1], picture } = {}) {
  const side = cells + 1, positions = [], normals = [], uvs = [], indices = [];
  for (let y = 0; y < side; y++) for (let x = 0; x < side; x++) {
    positions.push(x / cells * 2 - 1, y / cells * 2 - 1, 0);
    normals.push(0, 0, 1);
    uvs.push(x / cells, y / cells);
  }
  for (let y = 0; y < cells; y++) for (let x = 0; x < cells; x++) {
    const at = y * side + x;
    indices.push(at, at + 1, at + side, at + 1, at + side + 1, at + side);
  }
  const views = [], parts = [];
  let length = 0;
  const view = bytes => {
    const padded = Buffer.concat([bytes, Buffer.alloc(-bytes.length & 3)]);
    views.push({ buffer: 0, byteOffset: length, byteLength: bytes.length });
    parts.push(padded);
    length += padded.length;
    return views.length - 1;
  };
  const floats = values => view(Buffer.from(new Float32Array(values).buffer));
  const accessors = [
    { bufferView: floats(positions), componentType: 5126, count: side * side, type: 'VEC3', min: [-1, -1, 0], max: [1, 1, 0] },
    { bufferView: floats(normals), componentType: 5126, count: side * side, type: 'VEC3' },
    { bufferView: floats(uvs), componentType: 5126, count: side * side, type: 'VEC2' },
    { bufferView: view(Buffer.from(new Uint32Array(indices).buffer)), componentType: 5125, count: indices.length, type: 'SCALAR' },
  ];
  const pbrMetallicRoughness = { baseColorFactor: colour, metallicFactor: 0, roughnessFactor: 1 };
  const json = {
    asset: { version: '2.0' }, scene: 0, scenes: [{ nodes: [0] }], nodes: [{ mesh: 0 }], accessors, bufferViews: views,
    meshes: [{ primitives: [{ attributes: { POSITION: 0, NORMAL: 1, TEXCOORD_0: 2 }, indices: 3, material: 0 }] }],
    materials: [{ pbrMetallicRoughness }],
  };
  if (picture) {
    json.images = [{ bufferView: view(picture), mimeType: 'image/png' }];
    json.textures = [{ source: 0 }];
    pbrMetallicRoughness.baseColorTexture = { index: 0 };
  }
  json.buffers = [{ byteLength: length }];
  const text = Buffer.from(JSON.stringify(json)), padded = Buffer.concat([text, Buffer.alloc(-text.length & 3, ' ')]);
  const words = (...values) => Buffer.from(new Uint32Array(values).buffer);
  return Buffer.concat([
    words(0x46546c67, 2, 28 + padded.length + length), words(padded.length, 0x4e4f534a), padded, words(length, 0x004e4942), ...parts,
  ]);
}
/** A square PNG of one colour. */
function png(side, colour) {
  const chunk = (kind, data) => {
    const body = Buffer.concat([Buffer.from(kind), data]), out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length);
    body.copy(out, 4);
    out.writeUInt32BE(crc32(body), body.length + 4);
    return out;
  };
  const head = Buffer.alloc(13), row = Buffer.concat([Buffer.alloc(1), ...Array(side).fill(Buffer.from(colour))]);
  head.writeUInt32BE(side);
  head.writeUInt32BE(side, 4);
  head.set([8, 2], 8);
  return Buffer.concat([Buffer.from('\x89PNG\r\n\x1a\n', 'latin1'), chunk('IHDR', head), chunk('IDAT', deflateSync(Buffer.concat(Array(side).fill(row)))), chunk('IEND', Buffer.alloc(0))]);
}

let dir, browser;
function run(command, env = {}) {
  const ran = Bun.spawnSync(command, { cwd: root, env: { ...process.env, ...env }, stdout: 'pipe', stderr: 'pipe' });
  expect(ran.exitCode, `${command.join(' ')}\n${ran.stdout}${ran.stderr}`).toBe(0);
}
function publish(name, manifest = {}) {
  const home = join(dir, 'app'), site = join(dir, name);
  writeFileSync(join(home, 'app.contract'), APP);
  writeFileSync(join(home, 'app.json'), JSON.stringify({
    name: 'Previewer', app: { id: 'dev.exact.previewer', name: 'Previewer' }, web_worlds: { world: { dir: 'preview' } }, ...manifest,
  }));
  const built = Bun.spawnSync([webPublisher(process.env.EXACT_WEB_PUBLISHER), '--static-web', 'build', home, '--out', site, '--json'], { stdout: 'pipe', stderr: 'pipe' });
  writeFileSync(`${site}.json`, built.stdout);
  return { site, passed: built.exitCode === 0, text: `${built.stdout}${built.stderr}` };
}
beforeAll(async () => {
  dir = mkdtempSync(join(tmpdir(), 'exact-late-models-'));
  const models = join(dir, 'models');
  mkdirSync(models);
  const files = {
    red: grid(1, { colour: [1, 0, 0, 1] }), blue: grid(1, { colour: [0, 0, 1, 1] }),
    green: grid(1, { picture: png(256, [0, 255, 0]) }), large: grid(64),
  };
  for (const [name, bytes] of Object.entries(files)) writeFileSync(join(models, `${name}.glb`), bytes);
  run(['cargo', 'run', '-q', '--manifest-path', 'game/Cargo.toml', '-p', 'exact-game-model-preview', '--example', 'convert', '--', ...Object.keys(files).map(name => join(models, `${name}.glb`))]);
  run([process.execPath, 'game/web/build.mjs', '--game', 'model-preview'], { GAME_WEB_DIST: join(dir, 'app/preview') });
  browser = await suiteBrowser('chromium', { args: SOFTWARE });
}, 600_000);
afterAll(async () => {
  await browser?.close();
  rmSync(dir, { recursive: true, force: true });
});

/** Opens a published app whose server also has the converted uploads. */
async function opened({ site }, check) {
  const publication = staticPublication(site);
  const server = createServer((request, response) => {
    const name = /^\/models\/(\w+\.model)$/.exec(request.url)?.[1];
    if (name === 'missing.model') return void response.writeHead(404).end();
    if (name) return void response.end(readFileSync(join(dir, 'models', name)));
    return serveStatic(site, request, response, null, null, publication);
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const context = await browser.newContext(), page = await context.newPage(), errors = [];
  page.setDefaultTimeout(20_000);
  page.on('pageerror', error => errors.push(error.message));
  await page.route('**/worker.mjs', async route => {
    const response = await route.fetch();
    await route.fulfill({ response, body: LOSING + await response.text() });
  });
  await page.addInitScript(() => {
    window.devices = 0;
    new BroadcastChannel('devices').onmessage = () => { window.devices++; };
  });
  try {
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    await page.waitForFunction(() => window.devices === 1 && !document.querySelector('canvas').closest('[inert]'));
    await check({
      page,
      press: id => page.getByTestId(id).click(),
      async answers(answer, why = '') {
        await page.waitForFunction(answer => document.querySelector('[data-testid=answer]').textContent === answer, answer);
        expect(await page.getByTestId('why').textContent()).toBe(why);
      },
      /** Waits until the middle of the canvas has this colour, by the names of its bright channels. */
      async draws(colour) {
        let now;
        for (const end = Date.now() + 15_000; Date.now() < end && now !== colour; await Bun.sleep(50)) {
          const { width, height, data } = decodePng(await page.locator('canvas').screenshot());
          const at = (Math.floor(height / 2) * width + Math.floor(width / 2)) * 4;
          now = ['red', 'green', 'blue'].filter((_, i) => data[at + i] > 60).join(' ') || 'empty';
        }
        expect(now).toBe(colour);
      },
    });
    expect(errors).toEqual([]);
  } finally {
    await context.close();
    await new Promise(done => server.close(done));
  }
}

test('an app fills, replaces and empties a place, and hears each refusal in words', async () => {
  const built = publish('site');
  expect(built.passed, built.text).toBe(true);
  await opened(built, async ({ press, answers, draws }) => {
    await draws('empty');
    await press('red');
    await answers('shown');
    await draws('red');
    await press('large');
    await answers('refused', 'the model needs 4225 vertices, and its place has 4096; fix: load a smaller model, or reserve more in `LateModels`');
    await draws('red');
    await press('green');
    await answers('shown');
    await draws('green');
    await press('elsewhere');
    await answers('refused', 'the game reserves no place of this name; fix: add the name to `LateModels::places`, or use one that is there');
    await press('missing');
    await answers('refused', "the model's file answered 404");
    await draws('green');
    await press('clear');
    await answers('empty');
    await draws('empty');
  });
});

test('a lost device has its model again without the app', async () => {
  await opened({ site: join(dir, 'site') }, async ({ page, press, answers, draws }) => {
    await press('blue');
    await answers('shown');
    await draws('blue');
    await page.evaluate(() => new BroadcastChannel('lose').postMessage(1));
    await page.waitForFunction(() => window.devices === 2);
    await draws('blue');
    await answers('shown');
    await press('red');
    await answers('shown');
    await draws('red');
  });
});

test('a picked file loads by its blob: URL under a content policy', async () => {
  const built = publish('strict', { host: { web: { csp: { 'connect-src': ['https://api.example.com'] } } } });
  expect(built.passed, built.text).toBe(true);
  await opened(built, async ({ page, press, answers, draws }) => {
    const bytes = readFileSync(join(dir, 'models/red.model')).toString('base64');
    const url = await page.evaluate(bytes => URL.createObjectURL(new Blob([Uint8Array.fromBase64?.(bytes) ?? Uint8Array.from(atob(bytes), c => c.charCodeAt(0))])), bytes);
    await page.getByTestId('file').fill(url);
    await press('picked');
    await answers('shown');
    await draws('red');
  });
});

test("a page's own script loads into a held world", async () => {
  const messages = JSON.parse(readFileSync(join(root, 'game/web/messages.json')));
  const server = serve(0, join(dir, 'app/preview')), page = await browser.newPage();
  try {
    await page.goto(`http://127.0.0.1:${server.port}/index.html?held&allow-fallback`);
    const model = readFileSync(join(dir, 'models/green.model'));
    const ran = await ownedCases({ page, model }, messages, 'models');
    const owned = Object.fromEntries(Object.entries(messages).filter(([, message]) => message['@capability'] === 'models'));
    assertMessagesRun(owned, { models: Object.keys(ran) });
  } finally {
    await page.close();
    server.stop(true);
  }
});

test('a game without a place refuses the call when the app is built', () => {
  const bridge = join(dir, 'app/preview/bridge.json'), { models, ...rest } = JSON.parse(readFileSync(bridge));
  expect(models).toBe(true);
  writeFileSync(bridge, JSON.stringify(rest));
  try {
    const built = publish('without');
    expect(built.passed).toBe(false);
    expect(built.text).toContain('The game `world` reserves no place for a model.');
  } finally {
    writeFileSync(bridge, JSON.stringify({ models, ...rest }));
  }
});
