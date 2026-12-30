// Real-Chrome end-to-end tests for Rust app code (`app.rs`) on the web host (LLP 1279).
import { expect, test } from 'bun:test';
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { suiteBrowser } from '../../tools/browser/launch.mjs';
import { withPublicationHost } from './route-loading/publication-host.mjs';
import { webPublisher } from './support/browser.mjs';

const ROOT = resolve(fileURLToPath(new URL('../..', import.meta.url)));
const EXACT_BIN = webPublisher(process.env.EXACT_BIN);

const NOTES_CONTRACT = `type Added = { status: number, body: string }

component App:
  state draft = "milk"
  resource greeting = greeting() as shape string
  mutation added as shape Added
  mutation crashed as shape string
  action edit(v: string):
    draft = v
  action add:
    send added = addNote(draft)
  action end:
    send crashed = crash()
  derive said = match failure(added) { case some(f) => \`\${f.code}: \${f.message}\`, case none => "" }
  view:
    column gap=8 padding=16:
      text greeting testId="greeting"
      input value=draft input=edit aria-label="Title" testId="title"
      button "Add" press=add testId="add"
      button "End" press=end testId="end"
      text said testId="said"
      text match added { case some(a) => \`\${a.status} \${a.body}\`, case none => "nothing sent" } testId="reply"
`;

function notesAppRs(apiOrigin, text = 'edit 0') {
  return `use exact_app::{http, Answering, App, Error, Table, Value};
use std::rc::Rc;

struct Notes;

exact_app::export!(Notes: greeting, addNote, crash);

impl App for Notes {
    fn open(_: bool) -> Self {
        Notes
    }

    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, _: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match (source.as_str(), &args[..]) {
                ("greeting", []) => {
                    let text = "${text}";
                    http::post("${apiOrigin}/shown", text).send().await?;
                    Ok(Value::Text(text.into()))
                }
                ("addNote", [Value::Text(title)]) => {
                    let reply = http::post("${apiOrigin}/notes", title.as_str()).send().await?;
                    let body = String::from_utf8_lossy(&reply.body).into_owned();
                    Ok(Value::Record(vec![Value::Number(reply.status.into()), Value::Text(body)]))
                }
                ("crash", []) => panic!("asked for"),
                _ => Err(Error::code("E_ARGUMENTS", source)),
            }
        })
    }
}
`;
}

function notesManifest(apiOrigin) {
  return JSON.stringify({
    app: { id: 'dev.exact.appcode.webtest', name: 'AppCodeWebTest' },
    grants: [`net.fetch ${apiOrigin}`],
  });
}

function serveSite(siteDir) {
  return Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch(request) {
      const pathname = new URL(request.url).pathname;
      if (pathname === '/self-ping') {
        return new Response('pong', { status: 200, headers: { 'content-type': 'text/plain' } });
      }
      const rel = pathname === '/' ? 'index.html' : pathname.replace(/^\/+/, '');
      const file = join(siteDir, rel);
      const bunFile = Bun.file(file);
      const headers = {};
      if (rel.endsWith('.wasm')) headers['content-type'] = 'application/wasm';
      else if (rel.endsWith('.mjs') || rel.endsWith('.js')) headers['content-type'] = 'text/javascript; charset=utf-8';
      else if (rel.endsWith('.html')) headers['content-type'] = 'text/html; charset=utf-8';
      return new Response(bunFile, { headers });
    },
  });
}

function startApiServer() {
  const shown = [];
  const notes = [];
  let holdNotes = false;
  const heldWaiters = [];
  const noteArrivedWaiters = [];
  const shownWaiters = [];

  const server = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    async fetch(request) {
      const cors = {
        'Access-Control-Allow-Origin': '*',
        'Access-Control-Allow-Methods': 'GET, POST, OPTIONS',
        'Access-Control-Allow-Headers': '*',
      };
      if (request.method === 'OPTIONS') return new Response(null, { status: 204, headers: cors });
      const pathname = new URL(request.url).pathname;
      const body = await request.text();
      if (pathname === '/shown') {
        shown.push(body);
        for (let i = shownWaiters.length - 1; i >= 0; i--) {
          if (shownWaiters[i].want === body) {
            shownWaiters.splice(i, 1)[0].resolve(body);
          }
        }
        return new Response('ok', { status: 200, headers: cors });
      }
      if (pathname === '/notes') {
        notes.push(body);
        while (noteArrivedWaiters.length) noteArrivedWaiters.shift()(notes.length);
        if (holdNotes) {
          await new Promise((resolve) => {
            request.signal.addEventListener('abort', () => resolve(), { once: true });
            heldWaiters.push(resolve);
          });
          if (request.signal.aborted) {
            return new Response('aborted', { status: 499, headers: cors });
          }
        }
        return new Response(body, { status: 201, headers: cors });
      }
      return new Response('not found', { status: 404, headers: cors });
    },
  });

  return {
    server,
    origin: `http://127.0.0.1:${server.port}`,
    shown,
    notes,
    setHoldNotes(hold) {
      holdNotes = hold;
      if (!hold) {
        while (heldWaiters.length) heldWaiters.shift()();
      }
    },
    waitForNoteCount(count, ms = 10000) {
      if (notes.length >= count) return Promise.resolve(notes.length);
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error(`timed out waiting for ${count} notes (got ${notes.length})`)), ms);
        const onArrive = (n) => {
          if (n >= count) {
            clearTimeout(timer);
            resolve(n);
          } else {
            noteArrivedWaiters.push(onArrive);
          }
        };
        noteArrivedWaiters.push(onArrive);
      });
    },
    waitForShown(text, ms = 15000) {
      if (shown.includes(text)) return Promise.resolve(text);
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error(`timed out waiting for shown=${text} (saw ${JSON.stringify(shown)})`)), ms);
        shownWaiters.push({
          want: text,
          resolve: (val) => {
            clearTimeout(timer);
            resolve(val);
          },
        });
      });
    },
    stop() {
      while (heldWaiters.length) heldWaiters.shift()();
      server.stop(true);
    },
  };
}

function buildWeb(appDir, outDir, dev) {
  const args = ['--static-web', 'build', appDir, '--out', outDir];
  if (dev) args.push('--dev');
  const res = Bun.spawnSync([EXACT_BIN, ...args], { cwd: ROOT });
  expect(res.exitCode, res.stdout.toString() + res.stderr.toString()).toBe(0);
}

for (const screen of [true, false]) test(`app.rs runs beside a head script${screen ? ' and a server-driven view' : ''} under the recorded policy`, async () => {
  const work = mkdtempSync(join(tmpdir(), 'exact-appcode-screen-'));
  const app = join(work, 'app'), out = join(work, 'site');
  const api = startApiServer();
  let browser;
  try {
    mkdirSync(join(app, 'assets'), { recursive: true });
    const head = [{ script: { src: 'assets/setup.js' } }];
    writeFileSync(join(app, 'app.json'), JSON.stringify({ ...JSON.parse(notesManifest(api.origin)), host: { web: { head } } }));
    writeFileSync(join(app, 'assets/setup.js'), 'window.ready = true');
    writeFileSync(join(app, 'app.contract'), NOTES_CONTRACT + (screen ? '      remote-surface testId="slot":\n        text "Slot"\n' : ''));
    writeFileSync(join(app, 'app.rs'), notesAppRs(api.origin));
    const built = Bun.spawnSync([EXACT_BIN, '--static-web', 'build', app, '--out', out, '--json'], { cwd: ROOT });
    expect(built.exitCode, built.stdout.toString() + built.stderr.toString()).toBe(0);
    writeFileSync(out + '.json', built.stdout);
    browser = await suiteBrowser();
    await withPublicationHost(out, async (origin) => {
      const page = await browser.newPage(), errors = [];
      page.on('console', (message) => message.type() === 'error' && errors.push(message.text()));
      page.on('pageerror', (error) => errors.push(String(error)));
      const response = await page.goto(origin);
      expect(await response.headerValue('content-security-policy')).toContain(screen ? "'wasm-unsafe-eval'; style-src" : "'wasm-unsafe-eval'; worker-src");
      await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'edit 0');
      await page.getByTestId('add').click();
      await page.waitForFunction(() => document.querySelector('[data-testid="reply"]')?.textContent === '201 milk');
      if (screen) expect(await page.evaluate(() => import('exact-sdui/surface-host').then((library) => typeof library.mountRemoteSurface))).toBe('function');
      expect(errors.filter((text) => !text.includes('favicon'))).toEqual([]);
      expect((await page.goto(`${origin}absent`)).status()).toBe(404);
      expect(await page.evaluate(() => window.ready)).toBe(true);
    });
  } finally {
    await browser?.close();
    api.stop();
    rmSync(work, { recursive: true, force: true });
  }
}, 90000);

function freePort() {
  return new Promise((resolve, reject) => {
    const s = createServer();
    s.listen(0, '127.0.0.1', () => {
      const { port } = s.address();
      s.close(() => resolve(port));
    });
    s.on('error', reject);
  });
}

test('standalone app.rs works in dev and release: first screen, net.fetch write, reply', async () => {
  const work = mkdtempSync(join(tmpdir(), 'exact-appcode-standalone-'));
  const app = join(work, 'app');
  const api = startApiServer();
  let browser;
  try {
    mkdirSync(app, { recursive: true });
    writeFileSync(join(app, 'app.json'), notesManifest(api.origin));
    writeFileSync(join(app, 'app.contract'), NOTES_CONTRACT);
    writeFileSync(join(app, 'app.rs'), notesAppRs(api.origin, 'edit 0'));

    browser = await suiteBrowser();
    for (const mode of ['dev', 'release']) {
      const siteDir = join(work, `site-${mode}`);
      buildWeb(app, siteDir, mode === 'dev');
      if (mode === 'release') {
        const html = readFileSync(join(siteDir, 'index.html'), 'utf8');
        expect(html).toMatch(/<link rel="preload" as="fetch" href="\/assets\/app\.[0-9a-f]{12}\.wasm" crossorigin>/);
      }
      const site = serveSite(siteDir);
      const page = await browser.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      try {
        await page.goto(site.url.href);
        await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'edit 0');
        expect(api.shown).toContain('edit 0');

        await page.getByTestId('add').click();
        await page.waitForFunction(() => document.querySelector('[data-testid="reply"]')?.textContent === '201 milk');

        await page.getByTestId('title').fill('bread');
        await page.getByTestId('add').click();
        await page.waitForFunction(() => document.querySelector('[data-testid="reply"]')?.textContent === '201 bread');
        expect(errors).toEqual([]);
      } finally {
        await page.context().close();
        site.stop(true);
      }
    }
  } finally {
    await browser?.close();
    api.stop();
    rmSync(work, { recursive: true, force: true });
  }
}, 90000);

test('app.ts and app.rs coexist and answer their own sources in dev and release', async () => {
  const work = mkdtempSync(join(tmpdir(), 'exact-appcode-coexist-'));
  const app = join(work, 'app');
  let browser;
  try {
    mkdirSync(app, { recursive: true });
    writeFileSync(join(app, 'app.json'), JSON.stringify({ app: { id: 'dev.exact.coexist', name: 'Coexist' } }));
    writeFileSync(
      join(app, 'app.contract'),
      `component App:
  state count = 2
  resource fromRs = rsHello() as shape string
  resource fromTs = tsDouble(count) as shape number
  action bump:
    count = count + 1
  view:
    column:
      text fromRs testId="rs"
      text \`\${fromTs}\` testId="ts"
      button "Bump" press=bump testId="bump"
`,
    );
    writeFileSync(
      join(app, 'app.rs'),
      `use exact_app::{Answering, App, Error, Table, Value};
use std::rc::Rc;
struct Coexist;
exact_app::export!(Coexist: rsHello);
impl App for Coexist {
    fn open(_: bool) -> Self { Coexist }
    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, _: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match (source.as_str(), &args[..]) {
                ("rsHello", []) => Ok(Value::Text("rust says hi".into())),
                _ => Err(Error::code("E_ARGUMENTS", source)),
            }
        })
    }
}
`,
    );
    writeFileSync(join(app, 'app.ts'), 'export function tsDouble(n: number): number { return n * 2; }\n');

    browser = await suiteBrowser();
    for (const mode of ['dev', 'release']) {
      const siteDir = join(work, `site-${mode}`);
      buildWeb(app, siteDir, mode === 'dev');
      const site = serveSite(siteDir);
      const page = await browser.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      try {
        await page.goto(site.url.href);
        await page.waitForFunction(() => document.querySelector('[data-testid="rs"]')?.textContent === 'rust says hi');
        await page.waitForFunction(() => document.querySelector('[data-testid="ts"]')?.textContent === '4');
        await page.getByTestId('bump').click();
        await page.waitForFunction(() => document.querySelector('[data-testid="ts"]')?.textContent === '6');
        expect(errors).toEqual([]);
      } finally {
        await page.context().close();
        site.stop(true);
      }
    }
  } finally {
    await browser?.close();
    rmSync(work, { recursive: true, force: true });
  }
}, 90000);

test('panic during write gives E_UNKNOWN with 1 write and working next call; closing/reloading while working neither hangs nor crashes', async () => {
  const work = mkdtempSync(join(tmpdir(), 'exact-appcode-panic-'));
  const app = join(work, 'app');
  const api = startApiServer();
  let browser, site;
  try {
    mkdirSync(app, { recursive: true });
    writeFileSync(join(app, 'app.json'), notesManifest(api.origin));
    writeFileSync(join(app, 'app.contract'), NOTES_CONTRACT);
    writeFileSync(join(app, 'app.rs'), notesAppRs(api.origin, 'edit 0'));

    const siteDir = join(work, 'site');
    buildWeb(app, siteDir, true);
    site = serveSite(siteDir);
    browser = await suiteBrowser();
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(String(e)));
    try {
      await page.goto(site.url.href);
      await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'edit 0');

      // Hold the write in flight, then trigger panic via crash().
      api.setHoldNotes(true);
      await page.getByTestId('add').click();
      await api.waitForNoteCount(1);
      await page.getByTestId('end').click();

      await page.waitForFunction(() =>
        (document.querySelector('[data-testid="said"]')?.textContent || '').includes('E_UNKNOWN'),
      );
      expect(api.notes.length).toBe(1);

      // Next call after panic works cleanly.
      api.setHoldNotes(false);
      await page.getByTestId('add').click();
      await page.waitForFunction(() => document.querySelector('[data-testid="reply"]')?.textContent === '201 milk');
      expect(api.notes.length).toBe(2);

      // Reload while a write is in flight: completes cleanly without hanging or crashing.
      api.setHoldNotes(true);
      await page.getByTestId('add').click();
      await api.waitForNoteCount(3);
      await page.reload();
      await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'edit 0');

      // Leave the page while a write is in flight: completes cleanly without hanging or crashing.
      await page.getByTestId('add').click();
      await api.waitForNoteCount(4);
      await page.goto('about:blank');
      expect(errors).toEqual([]);
    } finally {
      await page.context().close();
    }
  } finally {
    await browser?.close();
    site?.stop(true);
    api.stop();
    rmSync(work, { recursive: true, force: true });
  }
}, 90000);

test('denied net.fetch origin and wrong-type answer fail like app.ts in Chrome', async () => {
  const work = mkdtempSync(join(tmpdir(), 'exact-appcode-errors-'));
  const app = join(work, 'app');
  let ungrantedHits = 0;
  const ungranted = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch() {
      ungrantedHits++;
      return new Response('secret', { status: 200, headers: { 'Access-Control-Allow-Origin': '*' } });
    },
  });
  let browser, site;
  try {
    mkdirSync(app, { recursive: true });
    writeFileSync(
      join(app, 'app.json'),
      JSON.stringify({ app: { id: 'dev.exact.errors', name: 'Errors' }, grants: ['net.fetch self'] }),
    );
    writeFileSync(
      join(app, 'app.contract'),
      `component App:
  resource ping = selfPing() as shape string
  resource bad = badShape() as shape number else empty()
  resource denied = deniedNet() as shape string else empty()
  derive badCode = match failure(bad) { case some(f) => f.code, case none => "" }
  derive netCode = match failure(denied) { case some(f) => f.code, case none => "" }
  view:
    column:
      text ping testId="ping"
      text badCode testId="bad"
      text netCode testId="net"
`,
    );
    writeFileSync(
      join(app, 'app.rs'),
      `use exact_app::{http, Answering, App, Error, Table, Value};
use std::rc::Rc;
struct ErrApp;
exact_app::export!(ErrApp: selfPing, badShape, deniedNet);
impl App for ErrApp {
    fn open(_: bool) -> Self { ErrApp }
    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, _: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move {
            match (source.as_str(), &args[..]) {
                ("selfPing", []) => {
                    let reply = http::get("/self-ping").send().await?;
                    Ok(Value::Text(String::from_utf8_lossy(&reply.body).into_owned()))
                }
                ("badShape", []) => Ok(Value::Text("not a number".into())),
                ("deniedNet", []) => {
                    let _ = http::get("http://127.0.0.1:${ungranted.port}/secret").send().await?;
                    Ok(Value::Text("ok".into()))
                }
                _ => Err(Error::code("E_ARGUMENTS", source)),
            }
        })
    }
}
`,
    );

    const siteDir = join(work, 'site');
    buildWeb(app, siteDir, true);
    site = serveSite(siteDir);
    browser = await suiteBrowser();
    const page = await browser.newPage();
    try {
      await page.goto(site.url.href);
      await page.waitForFunction(() => document.querySelector('[data-testid="ping"]')?.textContent === 'pong');
      await page.waitForFunction(() => document.querySelector('[data-testid="bad"]')?.textContent === 'shape');
      await page.waitForFunction(() => document.querySelector('[data-testid="net"]')?.textContent === 'E_NETWORK');
      expect(ungrantedHits).toBe(0);
    } finally {
      await page.context().close();
    }
  } finally {
    await browser?.close();
    site?.stop(true);
    ungranted.stop(true);
    rmSync(work, { recursive: true, force: true });
  }
}, 90000);

test('exact dev web reloads on app.rs edit and keeps running app on app.rs compile error', async () => {
  const work = mkdtempSync(join(tmpdir(), 'exact-appcode-devloop-'));
  const app = join(work, 'app');
  const api = startApiServer();
  const port = await freePort();
  let dev, browser;
  try {
    mkdirSync(app, { recursive: true });
    writeFileSync(join(app, 'app.json'), notesManifest(api.origin));
    writeFileSync(join(app, 'app.contract'), NOTES_CONTRACT);
    writeFileSync(join(app, 'app.rs'), notesAppRs(api.origin, 'edit 0'));

    let log = '';
    const logWaiters = [];
    const waitForLog = (needle, ms = 30000) => {
      if (log.includes(needle)) return Promise.resolve();
      return new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error(`timed out waiting for dev log ${JSON.stringify(needle)}; got:\n${log.slice(-1500)}`)), ms);
        logWaiters.push({
          needle,
          resolve: () => {
            clearTimeout(timer);
            resolve();
          },
        });
      });
    };
    const onData = (chunk) => {
      log += chunk.toString();
      for (let i = logWaiters.length - 1; i >= 0; i--) {
        if (log.includes(logWaiters[i].needle)) {
          logWaiters.splice(i, 1)[0].resolve();
        }
      }
    };

    dev = spawn(EXACT_BIN, ['dev', 'web', '--port', String(port)], {
      cwd: app,
      stdio: ['ignore', 'pipe', 'pipe'],
      env: { ...process.env, CARGO_INCREMENTAL: '0', CARGO_BUILD_JOBS: '6' },
    });
    dev.stdout.on('data', onData);
    dev.stderr.on('data', onData);

    await waitForLog(`http://127.0.0.1:${port}`);

    browser = await suiteBrowser();
    const page = await browser.newPage();
    try {
      await page.goto(`http://127.0.0.1:${port}/`);
      await api.waitForShown('edit 0');
      await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'edit 0');

      // Edit app.rs -> reloads and shows edit 1.
      writeFileSync(join(app, 'app.rs'), notesAppRs(api.origin, 'edit 1'));
      await api.waitForShown('edit 1');
      await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'edit 1');

      // Break app.rs -> dev server logs compile error, running app remains untouched and interactive.
      writeFileSync(
        join(app, 'app.rs'),
        'exact_app::export!(Notes: greeting, addNote, crash);\nfn broken() { let x: u32 = "nope"; }\n',
      );
      await waitForLog('compile app.rs');
      expect(await page.getByTestId('greeting').textContent()).toBe('edit 1');
      const res = await fetch(`http://127.0.0.1:${port}/`);
      expect(res.status).toBe(200);
      await page.getByTestId('add').click();
      await page.waitForFunction(() => document.querySelector('[data-testid="reply"]')?.textContent === '201 milk');

      // Fix app.rs -> recovers and reloads to edit 2.
      writeFileSync(join(app, 'app.rs'), notesAppRs(api.origin, 'edit 2'));
      await api.waitForShown('edit 2');
      await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'edit 2');
    } finally {
      await page.context().close();
    }
  } finally {
    await browser?.close();
    if (dev?.pid) {
      try { process.kill(dev.pid, 'SIGTERM'); } catch {}
      await new Promise((resolve) => {
        const timer = setTimeout(() => {
          try { process.kill(dev.pid, 'SIGKILL'); } catch {}
          resolve();
        }, 3000);
        dev.once('exit', () => {
          clearTimeout(timer);
          resolve();
        });
      });
    }
    api.stop();
    rmSync(work, { recursive: true, force: true });
  }
}, 90000);
