import { beforeAll, test, expect } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { webCompiler } from './module.mjs';
import { compilerCargo } from '../../scripts/tools.mjs';

import { suiteBrowser } from '../../scripts/agent-launch.mjs';

const ROOT = resolve(import.meta.dir, '../..');
beforeAll(() => {
  mkdirSync(resolve(ROOT, 'target'), { recursive: true });
  const compiler = webCompiler();
  if (compiler.cmd === 'cargo') {
    const cargo = compilerCargo('build', process.env, process.env.CARGO_TARGET_DIR, { pkg: 'exact-web-js' });
    const built = spawnSync(cargo.cmd, cargo.pre, { cwd: ROOT, env: cargo.env, encoding: 'utf8' });
    if (built.status !== 0) throw new Error(built.stderr || built.error?.message || 'cargo build -p exact-web-js failed');
    compiler.done?.();
  }
}, 300_000);

// A page embedding the app in a native shell takes the haptics and the theme colour.
test('a host bridge plays the haptic command and hears each theme colour in place of the browser', async () => {
  if (webCompiler().cmd === 'cargo') throw new Error('build the compiler first: cargo build -p exact-web-js');
  const root = resolve(import.meta.dir, '../..'), dir = mkdtempSync(resolve(root, 'target/host-bridge-'));
  const dist = resolve(dir, 'dist');
  let browser, server;
  try {
    writeFileSync(resolve(dir, 'app.json'), JSON.stringify({ name: 'Bridge', app: { id: 'test.host-bridge', name: 'Bridge' } }));
    writeFileSync(resolve(dir, 'app.contract'), `component Bridge
  action apply
    haptic("selection")
    haptic("impact-light")
    setScheme("dark")
  view
    column background-color="light-dark(white, black)"
      button "Apply" press=apply testId="apply"
`);
    const built = spawnSync(process.execPath, ['host/web-js/build.mjs', 'bridge', '--out', dist, '--render', 'none'],
      { cwd: root, env: { ...process.env, EXACT_APP_DIR: dir }, encoding: 'utf8' });
    expect(built.status, built.stdout + built.stderr).toBe(0);
    server = Bun.serve({ hostname: '127.0.0.1', port: 0, fetch(request) {
      const path = new URL(request.url).pathname;
      return new Response(Bun.file(resolve(dist, path === '/' ? 'index.html' : path.slice(1))));
    } });
    browser = await suiteBrowser();
    const page = await browser.newPage();
    await page.addInitScript(() => {
      globalThis.vibrated = [];
      globalThis.bridged = [];
      Object.defineProperty(navigator, 'vibrate', { value: ms => vibrated.push(ms) });
      globalThis.exactHostBridge = { haptic: kind => bridged.push(kind), themeColor: color => bridged.push('color ' + color) };
    });
    await page.goto(server.url.href);
    await page.getByTestId('apply').waitFor();
    await page.evaluate(() => { bridged.length = 0; });
    await page.getByTestId('apply').dispatchEvent('click');
    await page.waitForFunction(() => bridged.some(x => x.startsWith('color ')));
    const [vibrated, bridged] = await page.evaluate(() => [vibrated, bridged]);
    expect(vibrated).toEqual([]);
    expect(bridged.slice(0, 2)).toEqual(['selection', 'impact-light']);
    expect(bridged.filter(x => x.startsWith('color ')).length).toBeGreaterThan(0);
  } finally {
    await browser?.close();
    server?.stop(true);
    rmSync(dir, { recursive: true, force: true });
  }
}, 60000);
