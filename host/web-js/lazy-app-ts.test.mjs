// Authored dynamic import() of action-only app TypeScript modules with host.web.idlePreload:
// - Split chunks are never preloaded in <head> or at boot.
// - After first paint, idlePreload appends low-priority <link rel="modulepreload"> for matched chunks.
// - A failed dynamic import() rejects cleanly and does not poison retries once the chunk is served.
import { afterAll, expect, test } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { suiteBrowser } from '../../scripts/agent-launch.mjs';
import { builtFile } from './content-names.mjs';

const ROOT = resolve(import.meta.dir, '../..');
const dirs = [];
let browser = null;
const servers = [];

afterAll(async () => {
  await browser?.close();
  for (const s of servers) s.stop(true);
  for (const d of dirs) rmSync(d, { recursive: true, force: true });
});

test('host.web.idlePreload defers action-only app TS chunks until idle after first paint and recovers cleanly after a failed import', async () => {
  const dir = mkdtempSync(resolve(ROOT, 'target/lazy-app-ts-'));
  dirs.push(dir);
  writeFileSync(join(dir, 'app.json'), JSON.stringify({
    name: 'LazyTs',
    app: { id: 'test.lazy-ts', name: 'LazyTs' },
    host: { web: { idlePreload: ['data/action-only'] } },
  }));
  writeFileSync(join(dir, 'app.contract'), `component LazyTs
  state count = 0
  state status = "idle"
  mutation act as shape string then done
  action go
    send act = doAction(count)
  action done(reply: string)
    status = reply
    count = count + 1
  view
    column
      text status testId="status"
      button "Go" press=go testId="go"
`);
  const dataDir = join(dir, 'data');
  mkdirSync(dataDir);
  writeFileSync(join(dataDir, 'action-only.ts'), `export const runAction = async (n: number) => 'ACTION_OK_' + n + '_' + 'xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx';
`);
  writeFileSync(join(dataDir, 'rare-only.ts'), `export const runRare = async () => 'RARE_OK_' + 'yyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyyy';
`);
  writeFileSync(join(dir, 'app.ts'), `export const grants = '';
const lazy = <T,>(load: () => Promise<T>) => {
  let cached: Promise<T> | null = null;
  return () => (cached ??= load().catch((error) => { cached = null; throw error; }));
};
const loadAction = lazy(() => import('./data/action-only'));
const loadRare = lazy(() => import('./data/rare-only'));
export const answer = async (source: string, args: unknown[]) => {
  if (source === 'doAction') return (await loadAction()).runAction(args[0] as number);
  return (await loadRare()).runRare();
};
`);
  const out = join(dir, 'dist');
  const built = spawnSync(process.execPath, ['host/web-js/build.mjs', 'lazy-ts', '--production', '--out', out, '--render', 'none'], {
    cwd: ROOT, env: { ...process.env, EXACT_APP_DIR: dir }, encoding: 'utf8',
  });
  expect(built.status, built.stdout + built.stderr).toBe(0);

  const files = readdirSync(out);
  const actionChunk = files.find(f => /^action-only-.*\.js$/.test(f));
  const rareChunk = files.find(f => /^rare-only-.*\.js$/.test(f));
  expect(actionChunk).toBeDefined();
  expect(rareChunk).toBeDefined();

  const shellHtml = readFileSync(join(out, 'shell.html'), 'utf8');
  expect(shellHtml).not.toContain(actionChunk);
  expect(shellHtml).not.toContain(rareChunk);

  const entryCode = readFileSync(join(out, builtFile(out, 'app.js')), 'utf8');
  expect(entryCode).not.toContain('ACTION_OK_');
  expect(entryCode).not.toContain('RARE_OK_');
  expect(entryCode).toContain(actionChunk);
  expect(entryCode).not.toContain(`["${rareChunk}"]`);

  // 1. Verify idle preload lands after first paint for action-only, not for rare-only.
  let failAction = false;
  const server = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch(req) {
      const p = new URL(req.url).pathname.slice(1) || 'index.html';
      if (failAction && p === actionChunk) return new Response('gone', { status: 503 });
      return new Response(Bun.file(join(out, p)), { headers: { 'cache-control': 'no-store' } });
    },
  });
  servers.push(server);
  browser = await suiteBrowser();

  const ctx1 = await browser.newContext();
  const page1 = await ctx1.newPage();
  const errors1 = [];
  page1.on('pageerror', e => errors1.push(e.message));
  await page1.goto(server.url.href);
  await page1.getByTestId('status').filter({ hasText: 'idle' }).waitFor();
  // Wait for idle preload to append modulepreload link for actionChunk
  await page1.waitForFunction(
    chunk => [...document.querySelectorAll('link[rel="modulepreload"]')].some(l => l.href.endsWith('/' + chunk)),
    actionChunk,
    { timeout: 5000 }
  );
  const preloaded = await page1.evaluate(() => [...document.querySelectorAll('link[rel="modulepreload"]')].map(l => new URL(l.href).pathname.slice(1)));
  expect(preloaded).toContain(actionChunk);
  expect(preloaded).not.toContain(rareChunk);
  await page1.getByTestId('go').click();
  await page1.getByTestId('status').filter({ hasText: /^ACTION_OK_0_/ }).waitFor();
  expect(errors1).toEqual([]);
  await ctx1.close();

  // 2. Verify a failed dynamic import() refuses cleanly without hanging or poisoning retries.
  failAction = true;
  const ctx2 = await browser.newContext();
  const page2 = await ctx2.newPage();
  await page2.goto(server.url.href);
  await page2.getByTestId('status').filter({ hasText: 'idle' }).waitFor();
  await page2.getByTestId('go').click();
  await page2.waitForTimeout(300);
  expect(await page2.getByTestId('status').textContent()).toBe('idle');
  // Now restore the chunk and retry: must succeed (no poisoned rejected promise).
  failAction = false;
  await page2.getByTestId('go').click();
  await page2.getByTestId('status').filter({ hasText: /^ACTION_OK_0_/ }).waitFor();
  await ctx2.close();
}, 120000);
