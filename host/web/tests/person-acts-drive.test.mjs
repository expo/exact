// The person's acts on the web's wasm target, driven through a built module (LLP 1123 D6): a page that marks acts keeps
// one budget of geometry corrections, which a script's clicks never renew and the browser's own click does. A plan runs
// here as resize-boot.test.mjs runs one: on a wasm Caltrain dist, by `exact.reload`, outside the agent's mode, so the
// page marks the person's acts.
import { expect } from 'bun:test';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { extname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { assertWebDistApp } from '../../../scripts/agent.mjs';
import { chromium, refuseStale, suiteBrowser, webChanges } from '../../../scripts/agent-launch.mjs';
import { resolveApp } from '../../../scripts/app.mjs';
import { jsTargetBuild } from '../serve.mjs';
import { need } from '../../../scripts/coverage.mjs';

const ROOT = resolve(fileURLToPath(new URL('../../..', import.meta.url)));
const wasmDist = resolve(process.env.EXACT_WEB_DIST ?? resolve(ROOT, 'host/web/dist'));
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.wasm': 'application/wasm' };
const BUILD = 'EXACT_WEB_LINK=all bun host/web/build.mjs caltrain-web --wasm';

async function prerequisite() {
  const { unavailable } = chromium();
  if (unavailable) return ['chrome', unavailable];
  try {
    const app = resolveApp('caltrain');
    await assertWebDistApp(wasmDist, app);
    if (jsTargetBuild(wasmDist)) return ['fixture', `${wasmDist} is a JS-target build; this test reads the wasm target (${BUILD})`];
    // Without every capability linked the module imports no geometry, and the fact never answers.
    let receipt;
    try { receipt = JSON.parse(readFileSync(resolve(wasmDist, 'bake.json'), 'utf8')); } catch { return ['fixture', `${wasmDist} has no readable bake receipt`]; }
    if (receipt.binary?.configuration?.flags?.EXACT_WEB_LINK !== 'all') return ['fixture', `${wasmDist} was not built with EXACT_WEB_LINK=all`];
    refuseStale('web', resolve(wasmDist, '.exact-build.json'), webChanges(wasmDist, app).all, BUILD);
  } catch (error) { return ['fixture', error.message]; }
  return null;
}
const missing = await prerequisite();
const check = need(...(missing ?? ['chrome', null]));

// `hero` is one wider than it last read, so each delivery moves it again and the budget's eight corrections are spent
// with no input; `last` shows what the fact published.
const APP = [
  'shape Rect',
  '  x: number',
  '  y: number',
  '  width: number',
  '  height: number',
  'shape G',
  '  frame: option<Rect>',
  'component App',
  '  state presses = 0',
  '  action press',
  '    presses = presses + 1',
  '  resource g = exactGeometry("hero") as shape G',
  '  derive last = match g.frame { case some(f) => f.width, case none => 0 }',
  '  view',
  '    column',
  '      column id="hero" width=(last + 1) height=10',
  '      text `${last}` testId="last"',
  '      button "Press" press=press testId="press"',
  '',
].join('\n');

function serve(plan) {
  return Bun.serve({ port: 0, hostname: '127.0.0.1', async fetch(req) {
    let path = new URL(req.url).pathname;
    if (path === '/__plan') return new Response(Bun.file(plan));
    if (path.endsWith('/')) path += 'index.html';
    const file = Bun.file(resolve(wasmDist, '.' + path));
    if (!(await file.exists())) return new Response('', { status: 404 });
    return new Response(file, { headers: { 'content-type': TYPES[extname(path)] ?? 'application/octet-stream', 'cache-control': 'no-store' } });
  } });
}

check('the wasm host keeps the budget: a script\'s clicks hold the fact, and the browser\'s own click delivers it', async () => {
  const tmp = mkdtempSync(resolve(tmpdir(), 'exact-wasm-person-acts-')), plan = resolve(tmp, 'app.plan');
  let browser, server;
  try {
    writeFileSync(resolve(tmp, 'app.contract'), APP);
    const c = spawnSync('cargo', ['run', '-q', '-p', 'contract', '--', 'build', resolve(tmp, 'app.contract'), '-o', plan], { cwd: ROOT, encoding: 'utf8' });
    expect(c.status, c.stderr).toBe(0);
    browser = await suiteBrowser();
    server = serve(plan);
    const page = await browser.newPage();
    await page.goto(server.url.href);
    await page.waitForFunction(() => document.getElementById('exact-root')?.dataset.bootMs != null, null, { timeout: 30000 });
    await page.evaluate(async () => {
      await globalThis.exact.ready;
      const bytes = await fetch('/__plan').then((r) => r.arrayBuffer());
      await globalThis.exact.reload(new Uint8Array(bytes), true);
    });
    // What the fact shows once nothing more is delivered: the same over a few frames
    const settled = () => page.evaluate(async () => {
      const read = () => document.querySelector('[data-testid="last"]')?.textContent;
      const frames = (n) => new Promise((done) => { const step = () => (n-- ? requestAnimationFrame(step) : done()); step(); });
      for (let seen = read(); ; seen = read()) {
        await frames(6);
        if (read() === seen) return Number(seen);
      }
    });
    const spent = await settled();
    expect(spent).toBeGreaterThan(0);
    // A script's clicks press the button and renew nothing
    await page.evaluate(() => { for (let i = 0; i < 9; i++) document.querySelector('[data-testid="press"]').click(); });
    expect(await settled()).toBe(spent);
    // The browser's own click is the person's act: its end renews the budget, and the delivery corrects eight more times
    await page.click('[data-testid="press"]');
    expect(await settled()).toBe(spent + 8);
    await page.close();
  } finally {
    await browser?.close();
    server?.stop(true);
    rmSync(tmp, { recursive: true, force: true });
  }
}, 120000);
