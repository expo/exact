import { test, expect, beforeAll, afterAll } from 'bun:test';
import { readFileSync } from 'node:fs';
import { suiteBrowser } from '../../../scripts/agent-launch.mjs';
import { glueDeclarations } from './glue-fixture.mjs';

// The wasm host's theme sync (document-glue.js) told a native shell's exactHostBridge nothing, where the JS target's
// (web-js/theme-color.js) reports each colour (web-host-shell-bridge.patch).
const sync = `(() => { let themeBaseline = null, activeHeadTheme = null, watchingThemeScheme = false, themeInk = null; ${glueDeclarations(readFileSync(new URL('../document-glue.js', import.meta.url), 'utf8'), ['syncThemeColor', 'decideThemeColor', 'reportThemeColor'])}; return syncThemeColor; })()`;
let server;
beforeAll(() => {
  server = Bun.serve({ hostname: '127.0.0.1', port: 0, fetch(request) {
    if (new URL(request.url).pathname !== '/') return new Response(null, { status: 404 });
    return new Response(`<!doctype html><html style="background: rgb(1, 2, 3)"><head></head><body><script>window.sync = ${sync};</script>`, { headers: { 'Content-Type': 'text/html' } });
  } });
});
afterAll(() => server?.stop(true));

test('the wasm host reports each theme colour to a host bridge', async () => {
  const browser = await suiteBrowser();
  try {
    const page = await browser.newPage();
    await page.goto(server.url.href);
    const heard = await page.evaluate(() => {
      const heard = [];
      globalThis.exactHostBridge = { themeColor: color => heard.push(color) };
      sync(null);
      sync('rgb(10, 20, 30)');
      return heard;
    });
    expect(heard).toEqual(['rgb(1, 2, 3)', 'rgb(10, 20, 30)']);
  } finally { await browser.close(); }
}, 60000);
