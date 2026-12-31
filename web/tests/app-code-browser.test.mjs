// Real-Chrome end-to-end tests for Rust app code (`app.rs`) on the web host (LLP 1279).
import { expect, test } from 'bun:test';
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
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
  return `use exact_app::{http, Error};
use exact_types::Added;

#[derive(Default)]
struct Notes;

exact_app::export!(Notes: greeting, addNote, crash);

impl Notes {
    async fn greeting(&self) -> Result<String, Error> {
        let text = "${text}";
        http::post("${apiOrigin}/shown").body(text).send().await?;
        Ok(text.into())
    }

    async fn add_note(&self, title: String) -> Result<Added, Error> {
        let reply = http::post("${apiOrigin}/notes").body(title).send().await?;
        let body = String::from_utf8_lossy(&reply.body).into_owned();
        Ok(Added { status: reply.status.into(), body })
    }

    async fn crash(&self) -> Result<String, Error> {
        panic!("asked for")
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
      let rel = pathname === '/' ? 'index.html' : pathname.replace(/^\/+/, '');
      if (!rel.includes('.') && existsSync(join(siteDir, rel, 'index.html'))) {
        rel = `${rel}/index.html`;
      }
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
      `use exact_app::Error;
#[derive(Default)]
struct Coexist;
exact_app::export!(Coexist: rsHello);
impl Coexist {
    async fn rs_hello(&self) -> Result<String, Error> {
        Ok("rust says hi".into())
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

test('denied net.fetch origin and JSON decode error fail like app.ts in Chrome', async () => {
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
  resource bad = badJson() as shape number else empty()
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
      `use exact_app::{http, Error};
#[derive(Default)]
struct ErrApp;
exact_app::export!(ErrApp: selfPing, badJson, deniedNet);
impl ErrApp {
    async fn self_ping(&self) -> Result<String, Error> {
        let reply = http::get("/self-ping").send().await?;
        Ok(String::from_utf8_lossy(&reply.body).into_owned())
    }
    async fn bad_json(&self) -> Result<f64, Error> {
        http::get("/self-ping").send().await?.json()
    }
    async fn denied_net(&self) -> Result<String, Error> {
        let _ = http::get("http://127.0.0.1:${ungranted.port}/secret").send().await?;
        Ok("ok".into())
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
      await page.waitForFunction(() => document.querySelector('[data-testid="bad"]')?.textContent === 'E_JSON');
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

async function startDevWeb(app, port) {
  let log = '';
  const logWaiters = [];
  const waitForLog = (needle, ms = 60000) => {
    if (log.includes(needle)) return Promise.resolve();
    return new Promise((resolve, reject) => {
      const timer = setTimeout(
        () => reject(new Error(`timed out waiting for dev log ${JSON.stringify(needle)}; got:\n${log.slice(-1500)}`)),
        ms,
      );
      logWaiters.push({ needle, resolve: () => { clearTimeout(timer); resolve(); } });
    });
  };
  const onData = (chunk) => {
    log += chunk.toString();
    for (let i = logWaiters.length - 1; i >= 0; i--) {
      if (log.includes(logWaiters[i].needle)) logWaiters.splice(i, 1)[0].resolve();
    }
  };
  const dev = spawn(EXACT_BIN, ['dev', 'web', '--port', String(port)], {
    cwd: app,
    stdio: ['ignore', 'pipe', 'pipe'],
    env: { ...process.env, CARGO_INCREMENTAL: '0', CARGO_BUILD_JOBS: '6' },
  });
  dev.stdout.on('data', onData);
  dev.stderr.on('data', onData);
  const stop = async () => {
    if (!dev.pid) return;
    try { process.kill(dev.pid, 'SIGTERM'); } catch {}
    await new Promise((resolve) => {
      const timer = setTimeout(() => { try { process.kill(dev.pid, 'SIGKILL'); } catch {} resolve(); }, 3000);
      dev.once('exit', () => { clearTimeout(timer); resolve(); });
    });
  };
  await waitForLog(`http://127.0.0.1:${port}`);
  return { waitForLog, stop };
}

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

    dev = await startDevWeb(app, port);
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
      await dev.waitForLog('compile app.rs');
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
    await dev?.stop();
    api.stop();
    rmSync(work, { recursive: true, force: true });
  }
}, 90000);

const HAS_KOTLIN = Boolean(process.env.EXACT_JAVA_HOME && process.env.EXACT_KOTLIN_HOME);

const COEXIST_NOTES_CONTRACT = `type Added = { status: number, body: string }

component App:
  state draft = "milk"
  state count = 2
  resource greeting = greeting() as shape string
  resource fromTs = tsDouble(count) as shape number
  mutation added as shape Added
  mutation crashed as shape string
  action edit(v: string):
    draft = v
  action bump:
    count = count + 1
  action add:
    send added = addNote(draft)
  action end:
    send crashed = crash()
  view:
    column gap=8 padding=16:
      text greeting testId="greeting"
      text \`\${fromTs}\` testId="ts"
      button "Bump" press=bump testId="bump"
      input value=draft input=edit aria-label="Title" testId="title"
      button "Add" press=add testId="add"
      button "End" press=end testId="end"
      text match added { case some(a) => \`\${a.status} \${a.body}\`, case none => "nothing sent" } testId="reply"
`;

function notesAppC(apiOrigin, text = 'edit 0') {
  return `#include "exact_app.h"

#define API_ORIGIN "${apiOrigin}"
#define GREETING_TEXT "${text}"

typedef struct { uint8_t *data; size_t length, room; } out_t;
static void put(out_t *out, const void *bytes, size_t len) {
  if (out->length + len > out->room) {
    size_t next = (out->length + len) * 2;
    if (next < 64) next = 64;
    out->room = next;
    out->data = (uint8_t *)realloc(out->data, out->room);
    if (!out->data) abort();
  }
  if (len) memcpy(out->data + out->length, bytes, len);
  out->length += len;
}
static void put_tag(out_t *out, uint8_t tag) { put(out, &tag, 1); }
static void put_count(out_t *out, uint8_t tag, uint32_t c) { put_tag(out, tag); put(out, &c, 4); }
static void put_num(out_t *out, double n) { put_tag(out, EXACT_NUMBER); put(out, &n, 8); }
static void put_text(out_t *out, const void *s, size_t len) { put_count(out, EXACT_TEXT, (uint32_t)len); put(out, s, len); }
static void put_str(out_t *out, const char *s) { put_text(out, s, strlen(s)); }

typedef struct { const uint8_t *at, *end; bool wrong; } in_t;
static void take(in_t *in, void *to, size_t len) {
  if ((size_t)(in->end - in->at) < len) { in->wrong = true; memset(to, 0, len); return; }
  memcpy(to, in->at, len);
  in->at += len;
}
static void expect_tag(in_t *in, uint8_t tag) { uint8_t g = 0; take(in, &g, 1); in->wrong |= (g != tag); }
static uint32_t take_count(in_t *in, uint8_t tag) { uint32_t c = 0; expect_tag(in, tag); take(in, &c, 4); return in->wrong ? 0 : c; }
static double take_num(in_t *in) { double n = 0; expect_tag(in, EXACT_NUMBER); take(in, &n, 8); return n; }
static bool take_bool(in_t *in) { uint8_t v = 0; expect_tag(in, EXACT_BOOL); take(in, &v, 1); return v != 0; }
static exact_bytes take_text(in_t *in) {
  uint32_t len = take_count(in, EXACT_TEXT);
  exact_bytes b = {in->at, len};
  if ((size_t)(in->end - in->at) < len) { in->wrong = true; b.length = 0; return b; }
  in->at += len;
  return b;
}
static bool is_str(exact_bytes b, const char *s) {
  size_t len = strlen(s);
  return b.length == len && (len == 0 || memcmp(b.data, s, len) == 0);
}

typedef struct waiting { struct waiting *next; double call, request; bool is_greeting; } waiting_t;
typedef struct {
  waiting_t *waiting;
  double requests;
  out_t records;
  uint32_t record_count;
  uint8_t **bodies;
  exact_view *views;
  size_t view_count, view_cap;
} app_t;

static out_t *work_rec(app_t *app, uint8_t kind, uint32_t fields) {
  app->record_count++;
  put_count(&app->records, EXACT_LIST, fields + 1);
  put_num(&app->records, kind);
  return &app->records;
}
static void fail_call(app_t *app, double call, const char *code, const uint8_t *msg, size_t len) {
  out_t *out = work_rec(app, EXACT_FAIL, 3);
  put_num(out, call); put_str(out, code); put_text(out, msg, len);
}
static void free_views(app_t *app) {
  for (size_t i = 0; i < app->view_count; i++) free(app->bodies[i]);
  app->view_count = 0;
}
static size_t push_body(app_t *app, const uint8_t *data, size_t len) {
  if (app->view_count == app->view_cap) {
    size_t cap = app->view_cap ? app->view_cap * 2 : 4;
    app->bodies = (uint8_t **)realloc(app->bodies, cap * sizeof *app->bodies);
    app->views = (exact_view *)realloc(app->views, cap * sizeof *app->views);
    if (!app->bodies || !app->views) abort();
    app->view_cap = cap;
  }
  uint8_t *copy = NULL;
  if (len) { copy = (uint8_t *)malloc(len); if (!copy) abort(); memcpy(copy, data, len); }
  size_t idx = app->view_count++;
  app->bodies[idx] = copy;
  app->views[idx].handle = 0;
  app->views[idx].bytes.data = copy;
  app->views[idx].bytes.length = len;
  return idx;
}
static void send_post(app_t *app, double call, const char *url, const uint8_t *body, size_t len, bool is_greeting) {
  waiting_t *w = (waiting_t *)calloc(1, sizeof *w);
  if (!w) abort();
  w->call = call; w->request = ++app->requests; w->is_greeting = is_greeting;
  w->next = app->waiting; app->waiting = w;
  size_t idx = push_body(app, body, len);
  out_t *out = work_rec(app, EXACT_SEND, 7);
  put_num(out, call); put_num(out, w->request); put_str(out, "POST"); put_str(out, url);
  put_count(out, EXACT_LIST, 0); put_tag(out, EXACT_SOME); put_num(out, (double)idx); put_tag(out, EXACT_NONE);
}
static void forget(app_t *app, waiting_t *w) {
  waiting_t **at = &app->waiting;
  while (*at && *at != w) at = &(*at)->next;
  if (*at) { *at = w->next; free(w); }
}
static bool hear(app_t *app, in_t *in, const exact_batch *events) {
  uint32_t fields = take_count(in, EXACT_LIST);
  if (fields == 0) return false;
  switch ((int)take_num(in)) {
  case EXACT_OPENED: (void)take_bool(in); return !in->wrong;
  case EXACT_CALL: {
    double call = take_num(in);
    exact_bytes source = take_text(in);
    uint32_t argc = take_count(in, EXACT_LIST);
    exact_bytes arg0 = {NULL, 0};
    if (argc == 1) arg0 = take_text(in);
    uint32_t vc = take_count(in, EXACT_LIST);
    for (uint32_t i = 0; i < vc; i++) (void)take_num(in);
    if (in->wrong) return false;
    if (is_str(source, "greeting") && argc == 0) {
      send_post(app, call, API_ORIGIN "/shown", (const uint8_t *)GREETING_TEXT, strlen(GREETING_TEXT), true);
    } else if (is_str(source, "addNote") && argc == 1) {
      send_post(app, call, API_ORIGIN "/notes", arg0.data, arg0.length, false);
    } else if (is_str(source, "crash") && argc == 0) {
      return false;
    } else {
      fail_call(app, call, "E_ARGUMENTS", source.data, source.length);
    }
    return true;
  }
  case EXACT_DROPPED: {
    double call = take_num(in);
    for (waiting_t *w = app->waiting; w; w = w->next) { if (w->call == call) { forget(app, w); break; } }
    return !in->wrong;
  }
  case EXACT_REPLY: {
    double req = take_num(in);
    double status = take_num(in);
    uint32_t hc = take_count(in, EXACT_LIST);
    for (uint32_t i = 0; i < hc && !in->wrong; i++) {
      if (take_count(in, EXACT_LIST) != 2) { in->wrong = true; break; }
      (void)take_text(in); (void)take_text(in);
    }
    size_t place = (size_t)take_num(in);
    if (in->wrong || place >= events->view_count) return false;
    waiting_t *w = app->waiting;
    while (w && w->request != req) w = w->next;
    if (!w) return true;
    out_t *out = work_rec(app, EXACT_ANSWER, 2);
    put_num(out, w->call);
    if (w->is_greeting) {
      put_str(out, GREETING_TEXT);
    } else {
      size_t len = events->views[place].bytes.length;
      uint8_t *buf = len ? (uint8_t *)malloc(len) : NULL;
      if (len && !buf) return false;
      if (!exact_view_read(&events->views[place], 0, len, buf)) { free(buf); return false; }
      put_count(out, EXACT_RECORD, 2); put_num(out, status); put_text(out, buf, len);
      free(buf);
    }
    forget(app, w);
    return true;
  }
  case EXACT_REPLY_FAILED: {
    double req = take_num(in);
    exact_bytes reason = take_text(in);
    if (in->wrong) return false;
    waiting_t *w = app->waiting;
    while (w && w->request != req) w = w->next;
    if (!w) return true;
    fail_call(app, w->call, "E_NETWORK", reason.data, reason.length);
    forget(app, w);
    return true;
  }
  default: return false;
  }
}
static void *app_open(const exact_host *host) { (void)host; return calloc(1, sizeof(app_t)); }
static int32_t app_turn(void *open, const exact_batch *events, exact_batch *out) {
  app_t *app = (app_t *)open;
  free_views(app);
  app->records.length = 0; app->record_count = 0;
  put_count(&app->records, EXACT_LIST, 0);
  in_t in = {events->records.data, events->records.data + events->records.length, false};
  uint32_t count = take_count(&in, EXACT_LIST);
  for (uint32_t i = 0; i < count; i++) { if (!hear(app, &in, events)) return 3; }
  memcpy(app->records.data + 1, &app->record_count, 4);
  out->records.data = app->records.data; out->records.length = app->records.length;
  out->views = app->view_count ? app->views : NULL; out->view_count = app->view_count;
  return 0;
}
static void app_release(void *open) { free_views((app_t *)open); }
static void app_close(void *open) {
  app_t *app = (app_t *)open;
  while (app->waiting) forget(app, app->waiting);
  free_views(app); free(app->bodies); free(app->views); free(app->records.data); free(app);
}
EXACT_EXPORT(app_open, app_turn, app_release, app_close, "greeting", "addNote", "crash");
`;
}

function notesAppKt(apiOrigin, text = 'edit 0') {
  return `import exact.app.*

class Notes(private val afterFailure: Boolean) : App {
    override suspend fun call(source: String, args: List<Value>, tables: List<Table>): Value =
        when (source) {
            "greeting" -> {
                Http.post("${apiOrigin}/shown", "${text}").send()
                Value.Text("${text}")
            }
            "addNote" -> {
                val title = (args.firstOrNull() as? Value.Text)?.value
                    ?: throw ExactError.code("E_ARGUMENTS", "expected title")
                val reply = Http.post("${apiOrigin}/notes", title).send()
                Value.Record(listOf(
                    Value.Number(reply.status.toDouble()),
                    Value.Text(reply.body.decodeToString()),
                ))
            }
            "crash" -> throw RuntimeException("asked for")
            else -> throw ExactError.code("E_ARGUMENTS", source)
        }
}

val exactApp = exactExport(::Notes, "greeting", "addNote", "crash")
`;
}

async function runLanguageWebLifecycle(fileName, makeSource, brokenSource, expectedCompileNeedle, expectKotlinPreload) {
  const work = mkdtempSync(join(tmpdir(), `exact-appcode-${fileName.replace('.', '-')}-`));
  const app = join(work, 'app');
  const api = startApiServer();
  let browser;
  try {
    mkdirSync(app, { recursive: true });
    writeFileSync(join(app, 'app.json'), notesManifest(api.origin));
    writeFileSync(join(app, 'app.contract'), NOTES_CONTRACT);
    writeFileSync(join(app, fileName), makeSource(api.origin, 'edit 0'));

    browser = await suiteBrowser();
    // 1. Standalone dev and release.
    for (const mode of ['dev', 'release']) {
      const siteDir = join(work, `site-${mode}`);
      buildWeb(app, siteDir, mode === 'dev');
      if (mode === 'release') {
        const html = readFileSync(join(siteDir, 'index.html'), 'utf8');
        expect(html).toMatch(/<link rel="preload" as="fetch" href="\/assets\/app\.[0-9a-f]{12}\.wasm" crossorigin>/);
        if (expectKotlinPreload) {
          expect(html).toMatch(/<link rel="modulepreload" href="\/assets\/exact-kotlin\.[0-9a-f]{12}\.mjs">/);
        }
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

        // Mid-write crash: exactly 1 write, E_UNKNOWN, and clean recovery on next write.
        if (mode === 'dev') {
          const writesBefore = api.notes.length;
          api.setHoldNotes(true);
          await page.getByTestId('title').fill('crashed-write');
          await page.getByTestId('add').click();
          await api.waitForNoteCount(writesBefore + 1);
          await page.getByTestId('end').click();
          await page.waitForFunction(() => document.querySelector('[data-testid="said"]')?.textContent?.includes('E_UNKNOWN'));
          api.setHoldNotes(false);
          expect(api.notes.slice(writesBefore)).toEqual(['crashed-write']);
          await page.getByTestId('title').fill('after-crash');
          await page.getByTestId('add').click();
          await page.waitForFunction(() => document.querySelector('[data-testid="reply"]')?.textContent === '201 after-crash');

          // Reload while a write is in flight: still only 1 write, clean session after reload.
          const writesBeforeReload = api.notes.length;
          api.setHoldNotes(true);
          await page.getByTestId('title').fill('reloaded-write');
          await page.getByTestId('add').click();
          await api.waitForNoteCount(writesBeforeReload + 1);
          await page.reload();
          api.setHoldNotes(false);
          await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'edit 0');
          expect(api.notes.slice(writesBeforeReload)).toEqual(['reloaded-write']);
        }
        expect(errors).toEqual([]);
      } finally {
        await page.context().close();
        site.stop(true);
      }
    }

    // 2. Coexistence beside app.ts in dev and release.
    writeFileSync(join(app, 'app.contract'), COEXIST_NOTES_CONTRACT);
    writeFileSync(join(app, 'app.ts'), 'export function tsDouble(n: number): number { return n * 2; }\n');
    for (const mode of ['dev', 'release']) {
      const siteDir = join(work, `coexist-${mode}`);
      buildWeb(app, siteDir, mode === 'dev');
      const site = serveSite(siteDir);
      const page = await browser.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      try {
        await page.goto(site.url.href);
        await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'edit 0');
        await page.waitForFunction(() => document.querySelector('[data-testid="ts"]')?.textContent === '4');
        await page.getByTestId('bump').click();
        await page.waitForFunction(() => document.querySelector('[data-testid="ts"]')?.textContent === '6');
        await page.getByTestId('add').click();
        await page.waitForFunction(() => document.querySelector('[data-testid="reply"]')?.textContent === '201 milk');
        expect(errors).toEqual([]);
      } finally {
        await page.context().close();
        site.stop(true);
      }
    }

    // 3. exact dev web: edit reload + compile error leaves running app untouched + recovery.
    writeFileSync(join(app, 'app.contract'), NOTES_CONTRACT);
    rmSync(join(app, 'app.ts'), { force: true });
    const port = await freePort();
    const dev = await startDevWeb(app, port);
    try {
      const page = await browser.newPage();
      try {
        await page.goto(`http://127.0.0.1:${port}/`);
        await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'edit 0');

        writeFileSync(join(app, fileName), makeSource(api.origin, 'edit 1'));
        await api.waitForShown('edit 1', 30000);
        await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'edit 1');

        writeFileSync(join(app, fileName), brokenSource);
        await dev.waitForLog(expectedCompileNeedle);
        expect(await page.getByTestId('greeting').textContent()).toBe('edit 1');
        expect((await fetch(`http://127.0.0.1:${port}/`)).status).toBe(200);
        await page.getByTestId('add').click();
        await page.waitForFunction(() => document.querySelector('[data-testid="reply"]')?.textContent === '201 milk');

        writeFileSync(join(app, fileName), makeSource(api.origin, 'edit 2'));
        await api.waitForShown('edit 2', 30000);
        await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'edit 2');
      } finally {
        await page.context().close();
      }
    } finally {
      await dev.stop();
    }
  } finally {
    await browser?.close();
    api.stop();
    rmSync(work, { recursive: true, force: true });
  }
}

test('app.c works on the web in dev, release, coexistence with app.ts, and live edit/error recovery', async () => {
  await runLanguageWebLifecycle(
    'app.c',
    notesAppC,
    'EXACT_EXPORT(app_open, app_turn, app_release, app_close, "greeting", "addNote", "crash");\nint bad(void) { return missing; }\n',
    'compile app.c',
    false,
  );
}, 120000);

test('dropped calls cancel in-flight requests and several calls wait without blocking each other in Chrome', async () => {
  const work = mkdtempSync(join(tmpdir(), 'exact-app-code-web-conc-'));
  const app = join(work, 'app');
  mkdirSync(app, { recursive: true });
  let slowAborted = false;
  let releaseSlow = null;
  let slowRequests = 0;
  let slowArrived = null;
  const api = Bun.serve({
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
      if (pathname === '/slow') {
        slowRequests++;
        const notify = slowArrived;
        slowArrived = null;
        notify?.();
        await new Promise((resolve) => {
          request.signal.addEventListener('abort', () => {
            slowAborted = true;
            resolve();
          }, { once: true });
          releaseSlow = resolve;
        });
        if (request.signal.aborted) return new Response('aborted', { status: 499, headers: cors });
        return new Response('slow-ok', { status: 200, headers: cors });
      }
      return new Response('fast-ok', { status: 200, headers: cors });
    },
  });
  const origin = `http://127.0.0.1:${api.port}`;
  writeFileSync(
    join(app, 'app.json'),
    JSON.stringify({
      app: { id: 'dev.exact.appcode.webconc', name: 'AppCodeWebConc' },
      grants: [`net.fetch ${origin}`],
    }),
  );
  writeFileSync(
    join(app, 'app.contract'),
    `component App:
  state open = false
  state n = 0
  resource slow = slow() when open as shape string else empty()
  resource fast = fast(n) as shape string else empty()
  action toggle:
    open = !open
  action bump:
    n = n + 1
  view:
    column:
      text slow testId="slow"
      text fast testId="fast"
      button "Toggle" press=toggle testId="toggle"
      button "Bump" press=bump testId="bump"
`,
  );
  writeFileSync(
    join(app, 'app.rs'),
    `use exact_app::{http, Error, State};

#[derive(Default)]
struct Probe {
    dropped: State<u32>,
}

struct OnDrop<'a>(&'a State<u32>, bool);
impl Drop for OnDrop<'_> {
    fn drop(&mut self) {
        if !self.1 {
            self.0.set(self.0.get() + 1);
        }
    }
}

exact_app::export!(Probe: slow, fast);

impl Probe {
    async fn slow(&self) -> Result<String, Error> {
        let mut guard = OnDrop(&self.dropped, false);
        let reply = http::get("${origin}/slow").send().await?;
        guard.1 = true;
        Ok(String::from_utf8_lossy(&reply.body).into_owned())
    }

    async fn fast(&self, n: f64) -> Result<String, Error> {
        let reply = http::get("${origin}/fast").send().await?;
        let body = String::from_utf8_lossy(&reply.body);
        Ok(format!("{n}:{body}:dropped={}", self.dropped.get()))
    }
}
`,
  );
  const siteDir = join(work, 'site');
  let browser;
  try {
    buildWeb(app, siteDir, true);
    const site = serveSite(siteDir);
    browser = await suiteBrowser();
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(String(e)));
    try {
      await page.goto(site.url.href);
      await page.waitForFunction(() => document.querySelector('[data-testid="fast"]')?.textContent === '0:fast-ok:dropped=0');

      // 1. Slow server holds one call while another source answers immediately.
      const firstSlow = new Promise((r) => { slowArrived = r; });
      await page.getByTestId('toggle').click();
      await firstSlow;
      await page.getByTestId('bump').click();
      await page.waitForFunction(() => document.querySelector('[data-testid="fast"]')?.textContent === '1:fast-ok:dropped=0');
      expect(await page.getByTestId('slow').textContent()).toBe('');

      // 2. Dropping the waiting call cancels its in-flight HTTP request and runs Drop inside app.rs.
      await page.getByTestId('toggle').click();
      await page.waitForFunction(() => true);
      await page.getByTestId('bump').click();
      await page.waitForFunction(() => document.querySelector('[data-testid="fast"]')?.textContent === '2:fast-ok:dropped=1');
      expect(slowAborted).toBe(true);
      expect(slowRequests).toBe(1);

      // 3. Reopening completes cleanly once the slow server replies.
      slowAborted = false;
      const secondSlow = new Promise((r) => { slowArrived = r; });
      await page.getByTestId('toggle').click();
      await secondSlow;
      releaseSlow?.();
      await page.waitForFunction(() => document.querySelector('[data-testid="slow"]')?.textContent === 'slow-ok');
      expect(errors).toEqual([]);
    } finally {
      await page.context().close();
      site.stop(true);
    }
  } finally {
    await browser?.close();
    api.stop(true);
    rmSync(work, { recursive: true, force: true });
  }
}, 120000);

test.if(HAS_KOTLIN)('app.kt works on the web in dev, release, coexistence with app.ts, and live edit/error recovery', async () => {
  await runLanguageWebLifecycle(
    'app.kt',
    notesAppKt,
    'import exact.app.*\nclass Notes(a: Boolean) : App { override suspend fun call(s: String, a: List<Value>, t: List<Table>): Value = missing }\nval exactApp = exactExport(::Notes, "greeting", "addNote", "crash")\n',
    'compile app.kt',
    true,
  );
}, 180000);

test('app.rs combines with dataActor in app.ts, modules app-sources, and mixed build/client routes in Chrome', async () => {
  const work = mkdtempSync(join(tmpdir(), 'exact-appcode-combine-web-'));
  const api = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch(request) {
      const cors = { 'Access-Control-Allow-Origin': '*' };
      if (new URL(request.url).pathname === '/live-feed') {
        return new Response('live-from-http', { status: 200, headers: cors });
      }
      return new Response('not found', { status: 404, headers: cors });
    },
  });
  let browser;
  try {
    browser = await suiteBrowser();

    // 1. dataActor in app.ts beside app.rs + direct fn + navigation reset closing both.
    const actorApp = join(work, 'actor-app');
    const actorSite = join(work, 'actor-site');
    mkdirSync(actorApp, { recursive: true });
    writeFileSync(
      join(actorApp, 'app.json'),
      JSON.stringify({
        app: { id: 'dev.exact.combine.actor', name: 'CombineActor' },
        dataActor: { scope: 'session-reset', sources: ['nextScore'] },
      }),
    );
    writeFileSync(
      join(actorApp, 'app.contract'),
      `routes nav:
  tab home "/"
  tab account "/account"
    when signedIn else redirect signedOut
  signedOut "/out"
component App:
  state signedIn = true
  state step = 1
  resource banner = banner(step) as shape string
  resource score = nextScore(step) as shape number
  action bump:
    step = step + 1
  action leave:
    signedIn = false
  view:
    column:
      text \`\${top(nav).name}:\${banner}:\${score}\` testId="status"
      button "Bump" press=bump testId="bump"
      button "Leave" press=leave testId="leave"
`,
    );
    writeFileSync(
      join(actorApp, 'app.rs'),
      `use exact_app::Error;
use std::cell::Cell;
#[derive(Default)]
struct ActorRust { calls: Cell<u32> }
exact_app::export!(ActorRust: banner; scale);
impl ActorRust {
    async fn banner(&self, step: f64) -> Result<String, Error> {
        let next = self.calls.get() + 1;
        self.calls.set(next);
        Ok(format!("rs#{next}@{}", step as u32))
    }
}
fn scale(value: f64) -> f64 { value * 10.0 }
`,
    );
    writeFileSync(
      join(actorApp, 'app.ts'),
      `import { scale } from "exact:app";
let total = 0;
export function nextScore(step: number): number {
  total += scale(step);
  return total;
}
`,
    );
    buildWeb(actorApp, actorSite, false);
    const actorServer = serveSite(actorSite);
    try {
      const page = await browser.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      await page.goto(actorServer.url.href);
      await page.waitForFunction(() => document.querySelector('[data-testid="status"]')?.textContent === 'home:rs#1@1:10');
      await page.getByTestId('bump').click();
      await page.waitForFunction(() => document.querySelector('[data-testid="status"]')?.textContent === 'home:rs#2@2:30');
      await page.getByTestId('leave').click();
      await page.waitForFunction(() => document.querySelector('[data-testid="status"]')?.textContent?.startsWith('signedOut:'));
      await page.getByTestId('bump').click();
      await page.waitForFunction(() => document.querySelector('[data-testid="status"]')?.textContent === 'signedOut:rs#1@3:30');
      expect(errors).toEqual([]);
      await page.context().close();
    } finally {
      actorServer.stop(true);
    }

    // 2. modules: ["app-sources"] (modules/web/index.mjs) beside app.rs.
    const ownedApp = join(work, 'owned-app');
    const ownedSite = join(work, 'owned-site');
    mkdirSync(join(ownedApp, 'modules/web'), { recursive: true });
    writeFileSync(
      join(ownedApp, 'app.json'),
      JSON.stringify({
        app: { id: 'dev.exact.combine.owned', name: 'CombineOwned' },
        modules: ['app-sources'],
      }),
    );
    writeFileSync(
      join(ownedApp, 'app.contract'),
      `component App:
  resource greeting = greeting() as shape string
  resource extra = fromModule() as shape string
  view:
    column:
      text greeting testId="greeting"
      text extra testId="extra"
`,
    );
    writeFileSync(
      join(ownedApp, 'app.rs'),
      `use exact_app::Error;
#[derive(Default)]
struct OwnedRs;
exact_app::export!(OwnedRs: greeting);
impl OwnedRs {
    async fn greeting(&self) -> Result<String, Error> { Ok("rust-owned".into()) }
}
`,
    );
    writeFileSync(
      join(ownedApp, 'modules/web/index.mjs'),
      `export function implementation() { return { fromModule: () => "module-owned" }; }\n`,
    );
    buildWeb(ownedApp, ownedSite, false);
    const ownedServer = serveSite(ownedSite);
    try {
      const page = await browser.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      await page.goto(ownedServer.url.href);
      await page.waitForFunction(() => document.querySelector('[data-testid="greeting"]')?.textContent === 'rust-owned');
      await page.waitForFunction(() => document.querySelector('[data-testid="extra"]')?.textContent === 'module-owned');
      expect(errors).toEqual([]);
      await page.context().close();
    } finally {
      ownedServer.stop(true);
    }

    // 3. Mixed render=build (pure app.rs baked into HTML) + render=client (live HTTP app.rs).
    const mixedApp = join(work, 'mixed-app');
    const mixedSite = join(work, 'mixed-site');
    const apiOrigin = `http://127.0.0.1:${api.port}`;
    mkdirSync(mixedApp, { recursive: true });
    writeFileSync(
      join(mixedApp, 'app.json'),
      JSON.stringify({
        app: { id: 'dev.exact.combine.mixed', name: 'CombineMixed' },
        grants: [`net.fetch ${apiOrigin}`],
      }),
    );
    writeFileSync(
      join(mixedApp, 'app.contract'),
      `routes nav:
  home "/" render=build
  live "/live" render=client
type Feed = { body: string }
component App:
  resource banner = banner() as shape string
  resource feed = liveFeed() as shape Feed
  action goLive:
    nav = push(nav, "/live")
  view:
    column:
      if top(nav).name == "home":
        text banner testId="banner"
        button "Live" press=goLive testId="go-live"
      else:
        text feed.body testId="feed"
`,
    );
    writeFileSync(
      join(mixedApp, 'app.rs'),
      `use exact_app::{http, Error};
use exact_types::Feed;
#[derive(Default)]
struct Mixed;
exact_app::export!(Mixed: banner, liveFeed);
impl Mixed {
    async fn banner(&self) -> Result<String, Error> { Ok("baked-static".into()) }
    async fn live_feed(&self) -> Result<Feed, Error> {
        let reply = http::get("${apiOrigin}/live-feed").send().await?;
        Ok(Feed { body: String::from_utf8_lossy(&reply.body).into_owned() })
    }
}
`,
    );
    buildWeb(mixedApp, mixedSite, false);
    expect(readFileSync(join(mixedSite, 'index.html'), 'utf8')).toContain('baked-static');
    const mixedServer = serveSite(mixedSite);
    try {
      const page = await browser.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      await page.goto(mixedServer.url.href);
      expect(await page.getByTestId('banner').textContent()).toBe('baked-static');
      await page.getByTestId('go-live').click();
      await page.waitForFunction(() => document.querySelector('[data-testid="feed"]')?.textContent === 'live-from-http');
      await page.goto(`${mixedServer.url.href}live`);
      await page.waitForFunction(() => document.querySelector('[data-testid="feed"]')?.textContent === 'live-from-http');
      expect(errors).toEqual([]);
      await page.context().close();
    } finally {
      mixedServer.stop(true);
    }
  } finally {
    await browser?.close();
    api.stop(true);
    rmSync(work, { recursive: true, force: true });
  }
}, 180000);
