// The guide's Convex apps (docs/site/pages/typescript.md) keep a sign-in across reloads and tabs.
// The test's server is the site, a Convex deployment and the routes of Better Auth. It needs
// SDK_MATRIX, a directory with `convex` in its node_modules.
import { afterAll, afterEach, beforeAll, expect, test } from 'bun:test';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { webPublisher } from '../../../../web/tests/support/browser.mjs';
import { suiteBrowser } from '../../../../tools/browser/launch.mjs';

const guide = readFileSync(join(import.meta.dir, '../../../../docs/site/pages/typescript.md'), 'utf8');
const between = (text, from, to) => {
  const start = text.indexOf(from);
  if (start < 0) throw Error('The guide has no ' + from);
  return text.slice(start + from.length, text.indexOf(to, start + from.length));
};
const section = heading => between(guide, `\n### ${heading}\n`, '\n### ');
const blocks = (heading, name) => section(heading).split('```' + name + '\n').slice(1).map(text => text.split('```\n')[0]);
const KEEP = 'Keep the Convex sign-in on the web';

const API = `import { anyApi, type FunctionReference as F } from "convex/server"
type Tokens = { accessToken: string; refreshToken: string }
type SignIn = { status: "complete"; tokens: Tokens } | { status: "error"; userError: { error: string } }
export const api = anyApi as unknown as {
  auth: {
    signInWithUsernamePassword: F<"mutation", "public", { username: string; password: string }, SignIn>
    refreshSession: F<"mutation", "public", { refreshToken: string }, { kind: "rotated"; tokens: Tokens } | { kind: "noSession" }>
    signOut: F<"mutation", "public", { refreshToken: string }, null>
  }
  messages: { list: F<"query", "public", { channel: string }, string[]> }
}
`;

const root = mkdtempSync(join(tmpdir(), 'exact-convex-'));
const sites = {};
let browser, server, context, play;

/** What the servers know and how they behave in one test. */
const fresh = () => ({
  life: 3600, serial: 0, access: new Map(), sessions: new Map(), exchanges: 0, twice: 0,
  // A test sets one to a promise, and the answer waits for it.
  signOut: null, refresh: null, down: false,
});

function access(user) {
  const iat = Math.floor(Date.now() / 1000), part = value => Buffer.from(JSON.stringify(value)).toString('base64url');
  const token = [part({ alg: 'none' }), part({ sub: user, iat, exp: iat + play.life, n: ++play.serial }), 'SIGNATURE'].join('.');
  play.access.set(token, user);
  return token;
}
function tokens(user, family = {}) {
  const refreshToken = 'REFRESH' + ++play.serial;
  play.sessions.set(refreshToken, { user, used: false, family });
  return { accessToken: access(user), refreshToken };
}

const functions = {
  'auth:signInWithUsernamePassword': ({ username, password }) => password === 'right'
    ? { status: 'complete', tokens: tokens(username) } : { status: 'error', userError: { error: 'INVALID_CREDENTIALS' } },
  async 'auth:refreshSession'({ refreshToken }) {
    const session = play.sessions.get(refreshToken);
    play.exchanges++;
    await play.refresh;
    // As in Convex Auth 2.1, a token whose reply was lost works again until a later one is used.
    if (!session || session.used && session.family.used !== session) return { kind: 'noSession' };
    if (session.used) play.twice++;
    session.used = true;
    session.family.used = session;
    return { kind: 'rotated', tokens: tokens(session.user, session.family) };
  },
  async 'auth:signOut'({ refreshToken }) { await play.signOut; play.sessions.delete(refreshToken); return null; },
};

async function betterAuth(request, path) {
  if (play.down) return new Response(null, { status: 503 });
  const id = /session=(\w+)/.exec(request.headers.get('cookie') ?? '')?.[1], user = play.sessions.get(id)?.user;
  if (path === 'sign-in/email') {
    const { email, password } = await request.json();
    if (password !== 'right') return new Response(null, { status: 401 });
    const next = 'SESSION' + ++play.serial;
    play.sessions.set(next, { user: email });
    return Response.json({ token: next }, { headers: { 'set-cookie': `session=${next}; HttpOnly; SameSite=Lax; Path=/` } });
  }
  if (path === 'sign-out') {
    await play.signOut;
    if (play.down) return new Response(null, { status: 503 });
    play.sessions.delete(id);
    return Response.json({}, { headers: { 'set-cookie': 'session=; Max-Age=0; HttpOnly; Path=/' } });
  }
  play.exchanges++;
  await play.refresh;
  return user ? Response.json({ token: access(user) }) : new Response(null, { status: 401 });
}

const stamp = n => { const bytes = Buffer.alloc(8); bytes.writeBigUInt64LE(BigInt(n)); return bytes.toString('base64'); };
function transition(socket, change) {
  const { data } = socket, wire = v => ({ ...v, ts: stamp(v.ts) }), startVersion = wire(data.version);
  data.version = { ...data.version, ...change, ts: data.version.ts + 1 };
  const modifications = !data.user ? [] : [...data.queries].map(queryId =>
    ({ type: 'QueryUpdated', queryId, value: ['for ' + data.user], logLines: [], journal: null }));
  socket.send(JSON.stringify({ type: 'Transition', startVersion, endVersion: wire(data.version), modifications }));
}
async function message(socket, text) {
  const m = JSON.parse(text), { data } = socket;
  if (m.type === 'Authenticate') {
    data.user = play.access.get(m.value);
    transition(socket, { identity: m.baseVersion + 1 });
  } else if (m.type === 'ModifyQuerySet') {
    for (const { type, queryId } of m.modifications) type === 'Add' ? data.queries.add(queryId) : data.queries.delete(queryId);
    transition(socket, { querySet: m.newVersion });
  } else if (m.type === 'Mutation') {
    const result = await functions[m.udfPath](m.args[0]);
    socket.send(JSON.stringify({ type: 'MutationResponse', requestId: m.requestId, success: true, result, ts: stamp(data.version.ts + 1), logLines: [] }));
    transition(socket, {});
  }
}

/** Publishes the guide's app with its `client` line and further files. */
function publish(name, client, imports, files = {}) {
  const app = join(root, name), [source] = blocks('Sign in to Convex', 'ts app.ts');
  const origin = 'ws://127.0.0.1:' + server.port;
  const manifest = JSON.parse(blocks('Use Convex', 'json')[0]);
  manifest.dataActor.sources = ['messages', 'connection', 'account', 'resume', 'signIn', 'signOut'];
  const swap = (text, from, to) => { if (!text.includes(from)) throw Error('The guide has no ' + from); return text.replace(from, to); };
  // The buttons do what the guide's screen has no control for: a sign-in during a sign-out, and a
  // reset without one.
  let contract = swap(blocks('Sign in to Convex', 'contract app.contract')[0], '    column gap=8 padding=16:\n',
    '    column gap=8 padding=16:\n      button "Enter again" press=again\n      button "Start over" press=leave\n      for row in list key=row:\n        text row\n');
  contract = swap(contract, '  action exit:\n', '  action again:\n    send entered = signIn("robin", "right")\n  action exit:\n');
  if (name === 'cookie') contract = swap(contract, '      elif pending(resumed):',
    '      elif pending(resumed):\n        button "Cancel" press=exit');
  if (name === 'memory') contract = swap(contract, ' then leave', '');
  mkdirSync(join(app, 'convex/_generated'), { recursive: true });
  cpSync(join(process.env.SDK_MATRIX, 'node_modules/convex'), join(app, 'node_modules/convex'), { recursive: true });
  const written = {
    'app.json': JSON.stringify(manifest), 'app.contract': contract, 'convex/_generated/api.ts': API,
    'app.ts': swap(swap(swap(source, 'wss://happy-animal-123.convex.cloud', origin),
      'const client = convexAccount(import.meta.env.CONVEX_URL, convexAuth(api.auth))', client),
    'import { convexAccount, convexAuth } from "@exact/convex"', imports),
    ...files,
  };
  for (const [file, text] of Object.entries(written)) writeFileSync(join(app, file), text);
  sites[name] = join(app, 'site');
  const run = Bun.spawnSync([webPublisher(process.env.EXACT_BIN), '--static-web', 'build', app, '--out', sites[name]],
    { env: { ...process.env, CONVEX_URL: 'http://127.0.0.1:' + server.port } });
  expect(run.exitCode, run.stdout.toString() + run.stderr.toString()).toBe(0);
}

beforeAll(async () => {
  // Exercise Kept directly in the browser as well as through the guide's screens.
  const entry = join(root, 'storage', 'package.ts');
  let bundle;
  server = Bun.serve({
    hostname: '127.0.0.1', port: 0,
    async fetch(request, server) {
      const { pathname } = new URL(request.url);
      if (pathname === '/package.mjs') return new Response(bundle);
      if (pathname === '/store') return new Response('<title>Kept</title>', { headers: { 'content-type': 'text/html' } });
      if (pathname.startsWith('/api/auth/')) return betterAuth(request, pathname.slice('/api/auth/'.length));
      if (pathname.startsWith('/api/')) {
        const data = { version: { querySet: 0, identity: 0, ts: 0 }, queries: new Set() };
        return server.upgrade(request, { data }) ? undefined : new Response(null, { status: 400 });
      }
      const file = Bun.file(join(sites[play.site], pathname));
      return new Response(await file.exists() ? file : Bun.file(join(sites[play.site], 'index.html')));
    },
    websocket: { message },
  });
  // The guide shows each client with its imports.
  const kept = blocks(KEEP, 'ts').map(text => ({ imports: text.split('\n\n')[0], client: text.split('\n\n')[1].trim() }));
  const [cookie, storage] = kept;
  const plain = 'const client = convexAccount(import.meta.env.CONVEX_URL, convexAuth(api.auth))';
  publish('memory', plain, 'import { convexAccount, convexAuth } from "@exact/convex"');
  publish('storage', storage.client, storage.imports);
  publish('cookie', cookie.client, cookie.imports, { 'better-auth.ts': blocks(KEEP, 'ts better-auth.ts')[0] });
  cpSync(join(import.meta.dir, '../index.ts'), entry);
  bundle = (await Bun.build({ entrypoints: [entry], target: 'browser' })).outputs[0];
  browser = await suiteBrowser();
}, 300_000);
afterEach(async () => {
  await context?.close();
  context = undefined;
});
afterAll(async () => {
  await browser?.close();
  server?.stop(true);
  rmSync(root, { recursive: true, force: true });
});

async function start(site, options) {
  play = Object.assign(fresh(), { site }, options);
  context = await browser.newContext();
  const errors = [];
  context.on('weberror', error => errors.push(error.error().message));
  return errors;
}
async function tab() {
  const page = await context.newPage();
  page.setDefaultTimeout(15_000);
  await page.goto(server.url.href);
  return page;
}
const press = (page, name) => page.getByRole('button', { name, exact: true }).click();
async function signIn(page, name, password = 'right') {
  await page.getByLabel('Name').fill(name);
  await page.getByLabel('Password').fill(password);
  await press(page, 'Sign in');
}
const shows = (page, text) => page.getByText(text, { exact: true }).waitFor();
const signedOut = page => page.getByRole('button', { name: 'Sign in', exact: true }).waitFor();
async function exchanged(count) {
  for (const end = Date.now() + 15_000; play.exchanges < count; await Bun.sleep(50)) {
    if (Date.now() > end) throw Error(`${play.exchanges} of ${count} exchanges`);
  }
}
const stored = page => page.evaluate(() => JSON.stringify({ ...localStorage }));

test('a sign-in during a slow sign-out stays', async () => {
  const errors = await start('memory');
  const answer = Promise.withResolvers();
  play.signOut = answer.promise;
  const page = await tab();
  await signIn(page, 'kit');
  await shows(page, 'for kit');
  await press(page, 'Sign out');
  await press(page, 'Enter again');
  await shows(page, 'for robin');
  answer.resolve();
  // The sign-out has ended once its button works again.
  await page.getByRole('button', { name: 'Sign out', exact: true, disabled: false }).waitFor();
  await shows(page, 'for robin');
  expect(errors).toEqual([]);
}, 60_000);

for (const site of ['cookie', 'storage']) {
  test(`the tabs of a browser share a sign-in that a reload keeps: ${site}`, async () => {
    const errors = await start(site);
    const first = await tab(), second = await tab();
    await signedOut(first);
    await signedOut(second);
    expect(play.exchanges).toBe(0);
    await signIn(first, 'kit', 'wrong');
    await shows(first, 'Check the name and the password.');
    await signIn(first, 'kit');
    await shows(first, 'for kit');
    await shows(second, 'for kit');

    await first.reload();
    await shows(first, 'for kit');
    expect(await first.evaluate(() => document.cookie)).toBe('');
    // Only the store that the guide warns about has a token for the page's scripts.
    expect(/REFRESH/.test(await stored(first))).toBe(site === 'storage');
    expect(await stored(first)).not.toMatch(/SESSION|SIGNATURE/);

    // A reset alone starts a new client, which finds the sign-in.
    const before = play.exchanges;
    await press(first, 'Start over');
    await exchanged(before + 1);
    await shows(first, 'for kit');

    await press(first, 'Sign out');
    await signedOut(first);
    await signedOut(second);
    expect(play.sessions.values().filter(session => !session.used).toArray()).toEqual([]);
    expect(await stored(first)).not.toContain('exact.convex');
    await first.reload();
    await signedOut(first);

    // Somebody else signs in, in the other tab.
    await signIn(second, 'robin');
    await shows(second, 'for robin');
    await shows(first, 'for robin');
    expect(await first.getByText('for kit').count()).toBe(0);
    expect(play.twice).toBe(0);
    expect(errors).toEqual([]);
  }, 60_000);
}

test('one tab at a time exchanges the token, also after a reset during an exchange', async () => {
  // The client asks for the next token ten seconds before this one expires.
  const errors = await start('storage', { life: 12 });
  const pages = [await tab(), await tab(), await tab()];
  await signIn(pages[0], 'kit');
  for (const page of pages) await shows(page, 'for kit');
  await exchanged(12);
  expect(play.twice).toBe(0);
  for (const page of pages) await shows(page, 'for kit');

  await pages[1].close();
  await pages[2].close();
  const [page] = pages, answer = Promise.withResolvers();
  play.refresh = answer.promise;
  const before = play.exchanges;
  await exchanged(before + 1);
  await press(page, 'Start over');
  // The new client has the lock although the exchange before it never ended on the page.
  await exchanged(before + 2);
  answer.resolve();
  await shows(page, 'for kit');
  await exchanged(before + 3);
  await page.reload();
  await shows(page, 'for kit');
  expect(errors).toEqual([]);
}, 60_000);

test('a sign-out ends the session whose token another tab has exchanged', async () => {
  await start('storage');
  const first = await tab();
  await signIn(first, 'kit');
  await shows(first, 'for kit');
  const second = await tab();
  await shows(second, 'for kit');
  expect(play.exchanges).toBe(1);
  await press(first, 'Sign out');
  await signedOut(first);
  await signedOut(second);
  expect(play.sessions.values().filter(session => !session.used).toArray()).toEqual([]);
}, 60_000);

for (const [password, person] of [['right', 'robin'], ['wrong', 'kit']]) {
  test(`two tabs that sign in at once agree on ${person}: the second password is ${password}`, async () => {
    await start('cookie');
    const first = await tab(), second = await tab(), answer = Promise.withResolvers(), later = Promise.withResolvers();
    play.refresh = answer.promise;
    await signIn(first, 'kit');
    await exchanged(1);
    play.refresh = later.promise;
    await signIn(second, 'robin', password);
    // Without the guide's lock, the second gets its cookie before the first has a token.
    const waits = () => second.evaluate(async () => (await navigator.locks.query()).pending.length);
    for (const end = Date.now() + 15_000; play.exchanges < 2 && !await waits(); await Bun.sleep(20)) {
      if (Date.now() > end) throw Error('The second sign-in did not start');
    }
    answer.resolve();
    await shows(first, 'for kit');
    later.resolve();
    await shows(first, 'for ' + person);
    await shows(second, 'for ' + person);
    const [{ value }] = await context.cookies();
    expect(play.sessions.get(value).user).toBe(person);
  }, 60_000);
}

test('a sign-out says when the browser still has the cookie', async () => {
  await start('cookie');
  const page = await tab();
  await signIn(page, 'kit');
  await shows(page, 'for kit');
  play.down = true;
  await press(page, 'Sign out');
  await shows(page, 'This device may still keep the sign-in.');
  await signedOut(page);
  play.down = false;
  await page.reload();
  await signedOut(page);
  expect(play.exchanges).toBe(1);
}, 60_000);

test('signing out during a reload ends the cookie on the server', async () => {
  await start('cookie');
  const page = await tab(), answer = Promise.withResolvers();
  await signIn(page, 'kit');
  await shows(page, 'for kit');
  play.refresh = answer.promise;
  await page.reload();
  await exchanged(2);
  await press(page, 'Cancel');
  await signedOut(page);
  answer.resolve();
  expect(play.sessions.size).toBe(0);
  expect(await context.cookies()).toEqual([]);
  expect(await page.getByRole('alert').count()).toBe(0);
});

test('a failed sign-out reports a remaining cookie even if another tab signed out locally', async () => {
  await start('cookie');
  const page = await tab(), other = await tab(), answer = Promise.withResolvers();
  await signIn(page, 'kit');
  await shows(other, 'for kit');
  play.signOut = answer.promise;
  const leaving = page.waitForRequest('**/api/auth/sign-out');
  await press(page, 'Sign out');
  await leaving;
  play.down = true;
  await press(other, 'Sign out');
  const warning = 'This device may still keep the sign-in.';
  await shows(other, warning);
  await signedOut(page);
  answer.resolve();
  await shows(page, warning);
  expect(play.sessions.size).toBe(1);
});

for (const where of ['the same tab', 'another tab']) {
  test(`a late cookie deletion cannot undo a sign-in in ${where}`, async () => {
    await start('cookie');
    const page = await tab(), answer = Promise.withResolvers();
    await signIn(page, 'kit');
    await shows(page, 'for kit');
    const next = where === 'the same tab' ? page : await tab();
    await shows(next, 'for kit');
    play.signOut = answer.promise;
    const leaving = page.waitForRequest('**/api/auth/sign-out');
    await press(page, 'Sign out');
    const request = await leaving;
    await press(next, 'Enter again');
    await shows(next, 'for robin');
    answer.resolve();
    await request.response();
    await next.reload();
    await shows(next, 'for robin');
  }, 60_000);
}

async function storePage() {
  const page = await context.newPage();
  await page.goto(new URL('/store', server.url).href);
  await page.evaluate(async () => {
    window.__exactLogin = new AbortController();
    window.pkg = await import('/package.mjs');
    window.store = pkg.keptInStorage('test');
  });
  return page;
}

test('retiring a tab cancels a queued exchange and refuses later ones', async () => {
  await start();
  const page = await storePage();
  expect(await page.evaluate(() => navigator.locks.request('exact.convex test', async () => {
    const exchange = () => store.alone('token', async () => 'ran').catch(() => 'rejected');
    const waiting = exchange();
    __exactLogin.abort();
    const queued = await waiting, later = await exchange();
    Object.defineProperty(navigator, 'locks', { value: undefined });
    return [queued, later, await exchange()];
  }))).toEqual([undefined, undefined, undefined]);
});

test('a stale refresh cannot overwrite or remove another sign-in', async () => {
  await start();
  const first = await storePage(), second = await storePage();
  await first.evaluate(() => store.write('kit'));
  await second.evaluate(() => store.write('robin'));
  await first.evaluate(async () => {
    await store.write('kit-rotated');
    await store.remove();
  });
  expect(await second.evaluate(() => store.read())).toBe('robin');
});

test('a sign-out before anything else removes the sign-in of an earlier visit', async () => {
  await start();
  const page = await storePage();
  expect(await page.evaluate(async () => {
    await store.write('token');
    await pkg.convexAccount(location.origin, {}, pkg.keptInStorage('test')).signOut();
    return pkg.keptInStorage('test').read();
  })).toBeNull();
});

test('a session always has a mark and keeps the whole refresh token', async () => {
  await start();
  const page = await storePage();
  expect(await page.evaluate(async () => {
    Math.random = () => 0;
    await store.write('a b');
    const token = await store.read();
    await store.remove();
    return [token, await store.read()];
  })).toEqual(['a b', null]);
});

test('a lock covers the asynchronous write of the next token', async () => {
  await start();
  const page = await storePage();
  expect(await page.evaluate(async () => {
    const log = [];
    const kept = {
      read: async () => 'first',
      async write(value) {
        await new Promise(done => setTimeout(done, 0));
        log.push(value);
      },
      async alone(token, exchange) {
        await exchange(token);
        log.push('released');
      },
    };
    const refresh = async () => ({ accessToken: 'jwt', refreshToken: 'second' });
    await pkg.convexAccount(location.origin, { refresh }, kept).resume();
    return log;
  })).toEqual(['second', 'released']);
});

test('blocked storage reports a token left behind but allows a revoked cookie', async () => {
  await start();
  const page = await storePage();
  expect(await page.evaluate(async () => {
    const cookie = pkg.keptInCookie('other');
    await cookie.write('');
    await store.write('token');
    Storage.prototype.removeItem = () => { throw new DOMException('blocked', 'SecurityError') };
    const remove = kept => kept.remove().then(() => 'removed', () => 'failed');
    const mark = await remove(cookie);
    Storage.prototype.getItem = Storage.prototype.removeItem;
    return [mark, await remove(store)];
  })).toEqual(['removed', 'failed']);
});

test('a failed rotation write does not offer a spent token to the next tab', async () => {
  await start();
  const page = await storePage();
  expect(await page.evaluate(async () => {
    await store.write('spent');
    Storage.prototype.setItem = () => { throw new DOMException('full', 'QuotaExceededError') };
    await store.write('new').catch(() => {});
    return pkg.keptInStorage('test').read();
  })).toBeNull();
});
