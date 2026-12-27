import {expect, test} from 'bun:test';
import {mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {webPublisher} from './support/browser.mjs';

const source = (gate, write) => `routes nav:
  home "/" render=client
  about "/about/:id" render=client
component App:
  state opened = false
  resource label = load() as shape string${gate}
${write ? '  mutation saved as shape string\n  action keep:\n    send saved = save()\n' : ''}  action open:
    opened = true
  view:
    column navigationKey=\`\${top(nav).id}\`:
      if top(nav).name == "home":
        column:
          text "Home"
          text label testId="label"
          button "Open" press=open
${write ? '          button "Keep" press=keep\n' : ''}          link "About" href=path("about", "us")
      if top(nav).name == "about":
        text "About"
`;
/** A file starts the first publication. An app that writes data starts through an import map. */
const kinds = {
  shell: [{web_routes: {client_shell: true}}, /\/assets\/session\.[^/]*\.js$/],
  split: [{}, /^\/regions\//, true],
};

/** Publishes the app and opens it with its startup scripts held. */
async function held(kind, gate, check) {
  const [config, startup, write] = kinds[kind];
  const root = mkdtempSync(join(tmpdir(), 'exact-startup-modules-')), app = join(root, 'app'), site = join(root, 'site');
  const requests = [], waiting = [], release = Promise.withResolvers(), started = Promise.withResolvers();
  let browser, server;
  try {
    mkdirSync(app);
    writeFileSync(join(app, 'app.json'), JSON.stringify({name: 'Labels', app: {id: 'dev.exact.labels', name: 'Labels'}, ...config}));
    writeFileSync(join(app, 'label.ts'), 'export const label = "Written by the app";');
    writeFileSync(join(app, 'app.ts'), "import {label} from './label'; export function load() { return label; } export async function save() { return label; }");
    writeFileSync(join(app, 'app.contract'), source(gate, write));
    const built = Bun.spawnSync([webPublisher(process.env.EXACT_BIN), '--static-web', 'build', app, '--out', site]);
    expect(built.exitCode, built.stdout.toString() + built.stderr.toString()).toBe(0);
    server = Bun.serve({hostname: '127.0.0.1', port: 0, async fetch(request) {
      const {pathname} = new URL(request.url);
      requests.push(pathname);
      waiting.splice(0).forEach(resolve => resolve());
      if (startup.test(pathname)) {
        started.resolve();
        await release.promise;
      }
      const file = Bun.file(join(site, pathname === '/' ? 'index.html' : pathname));
      return await file.exists() ? new Response(file) : new Response(null, {status: 404});
    }});
    browser = await suiteBrowser();
    const page = await browser.newPage(), errors = [];
    page.setDefaultTimeout(5000);
    page.on('pageerror', error => errors.push(error.message));
    await page.goto(server.url.href, {waitUntil: 'commit'});
    await started.promise;
    const modules = () => requests.filter(path => /^\/assets\/app\..*\.mjs$/.test(path)).sort();
    const arrival = () => new Promise(resolve => waiting.push(resolve));
    await check({page, modules, arrival, release: release.resolve});
    expect(errors).toEqual([]);
  } finally {
    release.resolve();
    await browser?.close();
    server?.stop(true);
    rmSync(root, {recursive: true, force: true});
  }
}

for (const kind of Object.keys(kinds)) {
  test(`the modules of app.ts are requested before the startup script arrives: ${kind}`, () =>
    held(kind, '', async ({page, modules, arrival, release}) => {
      while (modules().length < 2) await arrival();
      const early = modules();
      release();
      await page.getByTestId('label').filter({hasText: 'Written by the app'}).waitFor();
      expect(modules()).toEqual(early);
    }), 30000);

  test(`a module that waits for a press is not requested before it: ${kind}`, () =>
    held(kind, ' when opened', async ({page, modules, release}) => {
      await page.getByText('Home', {exact: true}).waitFor();
      release();
      await page.waitForLoadState('networkidle');
      expect(modules()).toEqual([]);
      await page.getByRole('button', {name: 'Open'}).click();
      await page.getByTestId('label').filter({hasText: 'Written by the app'}).waitFor();
      expect(modules()).toHaveLength(2);
    }), 30000);
}
