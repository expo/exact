import { expect, test } from 'bun:test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { suiteBrowser } from '../../tools/browser/launch.mjs';
import { staticPublication } from '../serve/static-publication.mjs';
import { webContentType } from '../serve/serve.mjs';
import { webPublisher, withBrowserApp } from './support/browser.mjs';

test('a stateless package starts fresh and only its reader fetches it', async () => {
  await withBrowserApp('stateless', async (app, chromium) => {
    const write = (name, text) => writeFileSync(join(app, name), text);
    write('app.json', '{"app":{"id":"example.words","name":"Words"}}');
    write('app.contract', `component App:
  state key = "first"
  resource label = plain() as shape string
  resource answer = lookup(key) when key != "first" as shape string else empty()
  action next:
    key = key == "first" ? "second" : "third"
  view:
    column:
      text label
      text answer
      button "Next" press=next
`);
    write('helper.ts', `import {read as lookup} from 'words'
export function read(key: string) { return lookup(key) }`);
    write('app.ts', `import {read} from './helper'
export function plain() { return "first" }
export function lookup(key: string) { return read(key) }`);
    mkdirSync(join(app, 'node_modules/words'), {recursive: true});
    write('node_modules/words/index.ts', `let calls = 0
class Details extends Error {
  constructor(name: string) { super(); this.name = name }
}
export function read(key: string) {
  if (typeof fetch !== "undefined" || typeof WebSocket !== "undefined"
    || typeof indexedDB !== "undefined") return "ambient"
  if (!Object.isFrozen(Object.prototype) || !Object.isFrozen(Error.prototype)) return "mutable"
  const words: Record<string, string> = {second: "Two", third: "Three"}
  const label = {}
  label.toString = () => new Details(words[key]).name
  return String(label) + ++calls
}`);
    for (const mode of ['release', 'dev']) {
      const out = join(app, mode);
      const build = Bun.spawnSync([webPublisher(process.env.EXACT_BIN), '--static-web', 'build', app,
        '--out', out, '--json', mode === 'dev' ? '--dev' : '--map']);
      expect(build.exitCode, build.stdout.toString() + build.stderr.toString()).toBe(0);
      if (mode === 'release') {
        const maps = JSON.parse(build.stdout).result.app_source_maps;
        const sources = prefix => Object.entries(maps)
          .filter(([path]) => path.startsWith('assets/' + prefix + '.'))
          .flatMap(([, {map}]) => map.sources);
        expect(sources('call')).toContain('app.ts');
        expect(sources('call')).toContain('helper.ts');
        expect(sources('npm')).toContain('node_modules/words/index.ts');
      }
      write(mode + '.json', build.stdout);
      const site = await staticPublication(out);
      const requests = [];
      let delayPackage;
      const server = Bun.serve({hostname: '127.0.0.1', port: 0, async fetch(request) {
        const path = new URL(request.url).pathname;
        requests.push(path);
        if (path.startsWith('/assets/npm.')) await delayPackage?.();
        const {found, status} = await site(path);
        if (!found) return new Response(null, {status});
        const headers = {'Content-Type': webContentType(found.route)};
        if (found.policy) headers['Content-Security-Policy'] = found.policy;
        return new Response(found.body, {headers, status});
      }});
      async function verify(browser) {
        requests.length = 0;
        const page = await browser.newPage();
        page.setDefaultTimeout(5000);
        try {
          await page.clock.install();
          await page.addInitScript(() => {
            window.starts = 0;
            window.Worker = class extends Worker {
              constructor(...args) { super(...args); window.starts++; }
            };
          });
          const response = await page.goto(server.url.href);
          const policy = await response.headerValue('Content-Security-Policy');
          expect(policy).toContain("worker-src 'self' blob:");
          expect(policy).not.toContain('unsafe-eval');
          await page.getByText('first').waitFor();
          const fetched = () => requests.some(path => path.startsWith('/assets/npm.'));
          expect(fetched()).toBe(false);
          expect(await page.evaluate(() => window.starts)).toBe(0);
          delayPackage = () => page.clock.fastForward(3000);
          await page.getByRole('button', {name: 'Next'}).click();
          await page.getByText('Two1').waitFor();
          delayPackage = undefined;
          expect(fetched()).toBe(true);
          await page.getByRole('button', {name: 'Next'}).click();
          await page.getByText('Three1').waitFor();
          expect(await page.evaluate(() => window.starts)).toBe(2);
        } finally {
          await page.context().close();
        }
      }
      try {
        await verify(chromium);
        for (const engine of ['firefox', 'webkit']) {
          const browser = await suiteBrowser(engine);
          try { await verify(browser); }
          finally { await browser.close(); }
        }
      } finally {
        server.stop(true);
      }
    }
  });
}, 60000);
