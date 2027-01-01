// The guide's Convex app keeps a sign-in in an HttpOnly cookie of an auth server, which is the page's
// own origin or a sibling on the same site. It needs SDK_MATRIX, a directory with `convex` in its
// node_modules.
import { afterAll, afterEach, beforeAll, expect, test } from 'bun:test';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { suiteBrowser } from '../../../../tools/browser/launch.mjs';
import { access, blocks, connect, message, publish, swap } from './support.mjs';

const KEEP = 'Keep the Convex sign-in in a cookie';
const COOKIE = 'better-auth.session_token';
const ENTRY = 'exact.convex messages';
const root = mkdtempSync(join(tmpdir(), 'exact-convex-cookie-'));
const places = ['own', 'sibling'];
// The server of 'sibling' can show a second app there, whose name begins like that of the first.
const sites = [...places, 'other'];
const host = place => place === 'own' ? 'own.site.localhost' : 'app.site.localhost';
const page = place => `http://${host(place)}:${server.port}`;
const auth = place => place === 'own' ? page(place) : `http://auth.site.localhost:${doors.port}`;
let browser, server, doors, context, play;

const TOKEN = 'convex/token', SIGN_IN = 'sign-in/email', SIGN_OUT = 'sign-out';

/** What the servers know. `held` has a promise for each path whose answer waits, and others take `delay` ms. */
const fresh = () => ({
  site: 'sibling', life: 3600, delay: 0, named: true, serial: 0, access: new Map(), sessions: new Map(), heard: [], revoked: [], running: 0, most: 0, held: {},
});

/** Starts a session and returns the value of its cookie. */
function session(user) {
  const secret = 'SECRET' + ++play.serial;
  play.sessions.set(secret, { id: 'session-' + user, user });
  return secret;
}

/** The routes of Better Auth. */
async function answer(request) {
  const path = new URL(request.url).pathname.slice('/api/auth/'.length);
  const headers = new Headers({
    'access-control-allow-origin': page('sibling'), 'access-control-allow-credentials': 'true',
    'access-control-allow-headers': 'content-type', 'access-control-allow-methods': 'GET, POST',
  });
  if (request.method === 'OPTIONS') return new Response(null, { status: 204, headers });
  const secret = new Bun.CookieMap(request.headers.get('cookie') ?? '').get(COOKIE), known = play.sessions.get(secret);
  const json = (status, body) => Response.json(body, { status, headers });
  play.heard.push(path);
  // The answer can come after the test, and must not count in the next one.
  const asked = play;
  asked.most = Math.max(asked.most, ++asked.running);
  const wait = play.held[path];
  const login = path === SIGN_IN && await request.json();
  let reply;
  if (path === TOKEN) {
    reply = known ? json(200, { token: access(play, known.user, play.named && { sessionId: known.id }) }) : json(401, null);
  } else if (path === SIGN_IN && login.password === 'right') {
    headers.append('set-cookie', `${COOKIE}=${session(login.email)}; Path=/; HttpOnly; SameSite=Lax`);
    reply = json(200, { user: { email: login.email } });
  } else if (path === SIGN_IN) reply = json(401, { code: 'INVALID_EMAIL_OR_PASSWORD' });
  else {
    if (known) play.revoked.push(known.user);
    play.sessions.delete(secret);
    headers.append('set-cookie', `${COOKIE}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax`);
    reply = json(200, { success: true });
  }
  wait?.asked();
  await (wait?.answer ?? Bun.sleep(play.delay));
  asked.running--;
  return reply;
}

beforeAll(async () => {
  doors = Bun.serve({ hostname: '127.0.0.1', port: 0, fetch: answer });
  server = Bun.serve({
    hostname: '127.0.0.1', port: 0,
    async fetch(request, server) {
      const { pathname, hostname } = new URL(request.url);
      if (pathname.startsWith('/api/auth/')) return answer(request);
      if (pathname.startsWith('/api/')) return connect(request, server);
      const site = join(root, hostname === host('own') ? 'own' : play.site, 'site'), file = Bun.file(join(site, pathname));
      return new Response(await file.exists() ? file : Bun.file(join(site, 'index.html')));
    },
    websocket: { message: (socket, text) => message(play, socket, text) },
  });
  const [source] = blocks(KEEP, 'ts app.ts'), [file] = blocks(KEEP, 'ts cookie-auth.ts');
  for (const place of sites) publish(join(root, place), join(root, place, 'site'), server, {
    'app.ts': place === 'other' ? swap(source, '"messages"', '"messages check"') : source,
    // A server can also reject without an error.
    'cookie-auth.ts': swap(file, 'https://auth.example.com', auth(place)) + `
const { refresh: fetched } = cookieAuth
cookieAuth.refresh = (init) => "refusals" in globalThis ? (Object(globalThis).refusals++, Promise.reject()) : fetched(init)
`,
  });
  browser = await suiteBrowser();
}, 300_000);
afterEach(async () => {
  for (const wait of Object.values(play?.held ?? {})) wait.release();
  await context?.close();
  context = undefined;
});
afterAll(async () => {
  await browser?.close();
  server?.stop(true);
  doors?.stop(true);
  rmSync(root, { recursive: true, force: true });
});

/** `init` runs in each page before its scripts. */
async function start(options, init) {
  play = Object.assign(fresh(), options);
  context = await browser.newContext();
  if (init) await context.addInitScript(init);
  const errors = [];
  context.on('weberror', error => errors.push(error.error().message));
  return errors;
}
async function tab(place = 'sibling') {
  const tab = await context.newPage();
  tab.setDefaultTimeout(15_000);
  await tab.goto(page(place));
  return tab;
}
const press = (tab, name) => tab.getByRole('button', { name, exact: true }).click();
async function signIn(tab, name) {
  await tab.getByLabel('Name').fill(name);
  await tab.getByLabel('Password').fill('right');
  await press(tab, 'Sign in');
}
const shows = (tab, text) => tab.getByText(text, { exact: true }).waitFor();
const signedOut = tab => tab.getByRole('button', { name: 'Sign in', exact: true }).waitFor();
const count = path => play.heard.filter(heard => heard === path).length;
async function heard(path, times) {
  for (const end = Date.now() + 30_000; count(path) < times; await Bun.sleep(50)) {
    if (Date.now() > end) throw Error(`${count(path)} of ${times} requests for ${path}`);
  }
}
/** Holds the answers to `path`. `asked` resolves once the server has one to hold. */
function hold(path) {
  const answer = Promise.withResolvers(), asked = Promise.withResolvers();
  const wait = play.held[path] = {
    answer: answer.promise, asked: asked.resolve, heard: asked.promise,
    release() { delete play.held[path]; answer.resolve(); },
  };
  return wait;
}
const entry = tab => tab.evaluate(name => localStorage.getItem(name), ENTRY);
/** The cookie's owner, as the server sees it. */
async function owner(place = 'sibling') {
  const cookie = (await context.cookies(auth(place))).find(({ name }) => name === COOKIE);
  return play.sessions.get(cookie?.value)?.user;
}
const cookieOf = user =>
  ({ name: COOKIE, value: session(user), domain: 'auth.site.localhost', path: '/', httpOnly: true, secure: false, sameSite: 'Lax', expires: -1 });
/** Signs somebody in on another site of the same auth server, which tells the app nothing. */
async function elsewhere(user) {
  await context.addCookies([cookieOf(user)]);
  expect(await owner()).toBe(user);
}
const REQUESTS = '**/api/auth/**';
const WARNING = 'This device may still keep the sign-in.', ENDED = 'The sign-in ended. Sign in again.';


for (const place of places) {
  test(`tabs share a cookie that no script can read (${place} origin)`, async () => {
    const errors = await start();
    const first = await tab(place), second = await tab(place);
    await signedOut(first);
    await signedOut(second);
    expect(await first.getByText(ENDED).count()).toBe(0);
    await signIn(first, 'kit');
    await shows(first, 'for kit');
    await shows(second, 'for kit');

    await first.reload();
    await shows(first, 'for kit');
    const [cookie] = await context.cookies(auth(place));
    expect(cookie).toMatchObject({ name: COOKIE, httpOnly: true });
    const seen = await first.evaluate(() => JSON.stringify([document.cookie, { ...localStorage }, { ...sessionStorage }, document.documentElement.outerHTML]));
    for (const secret of ['SECRET', 'SIGNATURE']) expect(seen).not.toContain(secret);
    expect(await entry(first)).toBe('+session-kit');

    // A reset starts a new client, which finds the sign-in.
    const before = count(TOKEN);
    await press(first, 'Start over');
    await heard(TOKEN, before + 1);
    await shows(first, 'for kit');

    await press(second, 'Sign out');
    await signedOut(second);
    await signedOut(first);
    expect(play.revoked).toEqual(['kit']);
    expect(await owner(place)).toBe(undefined);
    await first.reload();
    await signedOut(first);

    await signIn(second, 'robin');
    await shows(second, 'for robin');
    await shows(first, 'for robin');
    expect(play.revoked).toEqual(['kit']);
    expect(errors).toEqual([]);
  }, 60_000);

  test(`one tab at a time asks for the next token (${place} origin)`, async () => {
    // The client asks for the next token ten seconds before this one expires.
    const errors = await start({ life: 12, delay: 100 });
    const tabs = [await tab(place), await tab(place), await tab(place)];
    await signIn(tabs[0], 'kit');
    for (const tab of tabs) await shows(tab, 'for kit');
    await heard(TOKEN, count(TOKEN) + 9);
    expect(play.most).toBe(1);
    for (const tab of tabs) await shows(tab, 'for kit');
    expect(errors).toEqual([]);
  }, 60_000);
}

test('an old tab leaves the session of a newer person alone', async () => {
  const errors = await start();
  const page = await tab();
  await signIn(page, 'kit');
  await shows(page, 'for kit');
  await elsewhere('robin');
  await press(page, 'Sign out');
  await shows(page, 'for robin');
  expect(play.revoked).toEqual([]);
  expect(await owner()).toBe('robin');

  await elsewhere('sam');
  await page.reload();
  await shows(page, 'for sam');
  await press(page, 'Sign out');
  await signedOut(page);
  expect(play.revoked).toEqual(['sam']);
  expect(errors).toEqual([]);
}, 60_000);

test('the next token of somebody else replaces the account', async () => {
  const errors = await start({ life: 12 });
  const page = await tab();
  await signIn(page, 'kit');
  await shows(page, 'for kit');
  await elsewhere('robin');
  await shows(page, 'for robin');
  expect(errors).toEqual([]);
}, 60_000);

test('a sign-out during a restore ends the session', async () => {
  const errors = await start();
  const page = await tab();
  await signIn(page, 'kit');
  await shows(page, 'for kit');
  // Also without the entry, as after a sign-in on another site of the server.
  for (const known of [true, false]) {
    if (!known) {
      await elsewhere('kit');
      await page.evaluate(() => localStorage.clear());
    }
    play.revoked = [];
    const wait = hold(TOKEN);
    await page.reload();
    await wait.heard;
    delete play.held[TOKEN];
    await press(page, 'Leave');
    await signedOut(page);
    await page.waitForFunction(name => localStorage.getItem(name) === null, ENTRY);
    expect(play.revoked).toEqual(['kit']);
    wait.release();
    await page.reload();
    await signedOut(page);
    expect(await owner()).toBe(undefined);
  }
  expect(errors).toEqual([]);
}, 60_000);

test('a sign-out without an answer warns, and the next start completes it', async () => {
  await start();
  const page = await tab();
  await signIn(page, 'kit');
  await shows(page, 'for kit');
  await context.route(REQUESTS, route => route.abort());
  await press(page, 'Sign out');
  await shows(page, WARNING);
  await signedOut(page);
  expect(await entry(page)).toBe('-session-kit');
  expect(await owner()).toBe('kit');

  await context.unroute(REQUESTS);
  const connections = [];
  page.on('websocket', socket => connections.push(socket.url()));
  await page.reload();
  await signedOut(page);
  expect(play.revoked).toEqual(['kit']);
  expect(await owner()).toBe(undefined);
  expect(await entry(page)).toBe(null);
  expect(connections).toEqual([]);
}, 60_000);

test('the late answer to a sign-out leaves the cookie of the next sign-in', async () => {
  await start();
  const first = await tab(), second = await tab();
  await signIn(first, 'kit');
  await shows(first, 'for kit');
  await shows(second, 'for kit');
  const wait = hold(SIGN_OUT);
  await press(first, 'Sign out');
  await wait.heard;
  delete play.held[SIGN_OUT];
  await signedOut(second);
  await signIn(second, 'robin');
  await shows(second, 'for robin');
  wait.release();
  await shows(first, 'for robin');
  await second.reload();
  await shows(second, 'for robin');
  expect(await owner()).toBe('robin');
}, 60_000);

for (const next of ['nobody', 'somebody on another site', 'somebody here']) {
  test(`a sign-out before the page knew the person ends no other session: ${next} signs in next`, async () => {
    const errors = await start();
    await elsewhere('kit');
    await context.route(REQUESTS, route => route.abort());
    const page = await tab();
    await press(page, 'Leave');
    await shows(page, WARNING);
    expect(await entry(page)).toBe('-');
    await context.unroute(REQUESTS);

    const here = next === 'somebody here';
    if (here) {
      await signIn(page, 'robin');
      await shows(page, 'for robin');
    } else if (next !== 'nobody') await elsewhere('robin');
    const before = count(TOKEN), connections = [];
    page.on('websocket', socket => connections.push(socket.url()));
    await page.reload();
    await heard(TOKEN, before + 1);
    if (here) await shows(page, 'for robin');
    await page.waitForFunction(async () => !(await navigator.locks.query()).held.length);
    if (!here) {
      await signedOut(page);
      expect(connections).toEqual([]);
    }
    expect(play.revoked).toEqual([]);
    expect(await owner()).toBe(next === 'nobody' ? 'kit' : 'robin');
    expect(await entry(page)).toBe(here ? '+session-robin' : '-');
    expect(errors).toEqual([]);
  }, 60_000);
}

test('only a sign-in that succeeds replaces the one before', async () => {
  const errors = await start();
  const first = await tab(), second = await tab();
  await signIn(first, 'kit');
  await shows(second, 'for kit');
  await press(first, 'Enter wrongly');
  await shows(first, 'Check the name and the password.');
  expect(await owner()).toBe('kit');
  await shows(second, 'for kit');
  await first.reload();
  await shows(first, 'for kit');

  await elsewhere('sam');
  await press(first, 'Enter wrongly');
  await shows(first, 'Check the name and the password.');
  expect(await owner()).toBe('sam');
  await press(first, 'Enter again');
  for (const tab of [first, second]) await shows(tab, 'for robin');
  expect(await owner()).toBe('robin');
  expect(play.revoked).toEqual([]);
  expect(errors).toEqual([]);
}, 60_000);

const full = () => { Storage.prototype.setItem = () => { throw new DOMException('full', 'QuotaExceededError'); }; };

test('a sign-out reaches the other tab when the browser keeps no entry', async () => {
  const errors = await start({}, full);
  const first = await tab();
  await signIn(first, 'kit');
  await shows(first, 'for kit');
  const second = await tab();
  await shows(second, 'for kit');
  await press(first, 'Sign out');
  for (const tab of [first, second]) await signedOut(tab);
  expect(await owner()).toBe(undefined);
  await signIn(second, 'robin');
  for (const tab of [first, second]) await shows(tab, 'for robin');
  expect(errors).toEqual([]);
}, 60_000);

test('tabs that cannot reach each other do not share a sign-in', async () => {
  await start({}, `(${full})(); delete globalThis.BroadcastChannel`);
  await elsewhere('kit');
  const page = await tab(), reasons = page.getByText('a sign-out would not reach the other tabs');
  await reasons.waitFor();
  await signIn(page, 'robin');
  await reasons.nth(1).waitFor();
  await signedOut(page);
  expect(play.heard).toEqual([]);
}, 60_000);

test('a browser that keeps only short entries refuses a sign-in that the other tabs would not hear of', async () => {
  await start({}, () => {
    delete globalThis.BroadcastChannel;
    const set = Storage.prototype.setItem;
    Storage.prototype.setItem = function (name, text) {
      if (text.length > 8) throw new DOMException('full', 'QuotaExceededError');
      set.call(this, name, text);
    };
  });
  const page = await tab(), reason = page.getByText('a sign-out would not reach the other tabs');
  await signIn(page, 'robin');
  await reason.waitFor();
  await signedOut(page);
  expect(play.revoked).toEqual(['robin']);
  expect(await owner()).toBe(undefined);

  // The page did not start this session, so it leaves it alone.
  await elsewhere('kit');
  await page.reload();
  await reason.waitFor();
  await signedOut(page);
  expect(play.revoked).toEqual(['robin']);
  expect(await owner()).toBe('kit');
}, 60_000);

test('a token without a session identifier signs nobody in', async () => {
  await start({ named: false });
  const page = await tab();
  await signedOut(page);
  for (const again of [() => signIn(page, 'kit'), () => page.reload()]) {
    const before = count(TOKEN);
    await again();
    await page.getByText('`sessionId` claim').waitFor();
    await signedOut(page);
    expect(count(TOKEN)).toBe(before + 1);
    expect(await entry(page)).toBe(null);
  }
}, 60_000);

test('a session that the server has ended asks for the sign-in', async () => {
  const errors = await start();
  const page = await tab();
  await signIn(page, 'kit');
  await shows(page, 'for kit');
  play.sessions.clear();
  await page.reload();
  await shows(page, ENDED);
  expect(await entry(page)).toBe(null);
  expect(errors).toEqual([]);
}, 60_000);

/**
 * What a page does with the cookie. Each row starts with an entry of the page and an owner of the
 * cookie: KIT left the entry, and SAM signed in on another site of the server. The steps happen while
 * the page waits for the answer to its first question:
 *
 * - `start`: the answer comes, also after a reload or a reset.
 * - `leave`: the person leaves. Without an entry, that is whoever owns the cookie.
 * - `cut`: the person leaves without a network, and the next start has one.
 * - `enter`: ROBIN signs in.
 *
 * A cell has who is shown, whose session the page ended, its entry, and the cookie's owner.
 */
const NOBODY = 'nobody | - | none | nobody', ROBIN = 'robin | - | +robin | robin', SAM = 'sam | - | +sam | sam';
const KIT = 'kit | - | +kit | kit', KIT_LEFT = 'nobody | kit | none | nobody', KIT_THEN_ROBIN = 'robin | kit | +robin | robin';
const SAM_LEFT = 'nobody | sam | none | nobody', KIT_UNKNOWN = 'nobody | - | - | kit', SAM_UNKNOWN = 'nobody | - | - | sam';
const STATES = {
  'no entry': {
    nobody: { start: NOBODY, leave: NOBODY, cut: NOBODY, enter: ROBIN },
    kit: { start: KIT, leave: KIT_LEFT, cut: KIT_UNKNOWN, enter: ROBIN },
    sam: { start: SAM, leave: SAM_LEFT, cut: SAM_UNKNOWN, enter: ROBIN },
  },
  '+kit': {
    nobody: { start: NOBODY, leave: NOBODY, cut: NOBODY, enter: ROBIN },
    kit: { start: KIT, leave: KIT_LEFT, cut: KIT_LEFT, enter: ROBIN },
    sam: { start: SAM, leave: SAM, cut: SAM, enter: ROBIN },
  },
  '-kit': {
    nobody: { start: NOBODY, leave: NOBODY, cut: NOBODY, enter: ROBIN },
    kit: { start: KIT_LEFT, leave: KIT_LEFT, cut: KIT_LEFT, enter: KIT_THEN_ROBIN },
    sam: { start: SAM, leave: SAM, cut: SAM, enter: ROBIN },
  },
  '-': {
    nobody: { start: NOBODY, leave: NOBODY, cut: NOBODY, enter: ROBIN },
    kit: { start: KIT_UNKNOWN, leave: KIT_UNKNOWN, cut: KIT_UNKNOWN, enter: ROBIN },
    sam: { start: SAM_UNKNOWN, leave: SAM_UNKNOWN, cut: SAM_UNKNOWN, enter: ROBIN },
  },
};
/** No tab asks the server or waits to. */
const idle = tab => tab.waitForFunction(async () => {
  const { held, pending } = await navigator.locks.query();
  return !held.length && !pending.length;
});
const during = {
  async start() {},
  reload: page => page.reload({ waitUntil: 'commit' }),
  reset: page => press(page, 'Start over'),
  leave: page => press(page, 'Leave'),
  enter: page => press(page, 'Enter again'),
  async cut(page) {
    await context.route(REQUESTS, route => route.abort());
    await press(page, 'Leave');
    await shows(page, WARNING);
    await idle(page);
    await context.unroute(REQUESTS);
    await page.reload();
  },
};

/** Runs one cell in a browser of its own, and returns what it ends with. */
async function cell(stored, person, step) {
  play = fresh();
  const cookies = person === 'nobody' ? [] : [cookieOf(person)];
  const localStorage = stored === 'no entry' ? [] : [{ name: ENTRY, value: stored.replace('kit', 'session-kit') }];
  context = await browser.newContext({ storageState: { cookies, origins: [{ origin: page('sibling'), localStorage }] } });
  const wait = hold(TOKEN), screen = await tab();
  await wait.heard;
  delete play.held[TOKEN];
  await during[step](screen);
  // The first answer is still held, so a second request is that of the step.
  if (step !== 'start') await heard(TOKEN, 2);
  wait.release();
  await idle(screen);
  const expected = STATES[stored][person][step === 'reload' || step === 'reset' ? 'start' : step];
  const [shown] = expected.split(' | ');
  await (shown === 'nobody' ? signedOut(screen) : shows(screen, 'for ' + shown));
  await idle(screen);
  const text = await entry(screen), people = await screen.getByText(/^for /).allTextContents();
  const result = [people.join().replace('for ', '') || 'nobody', play.revoked.join() || '-', text?.replace('session-', '') ?? 'none', await owner() ?? 'nobody'];
  await context.close();
  return [result.join(' | '), expected].map(end => `${person}, ${step}: ${end}`);
}

for (const stored of Object.keys(STATES)) {
  test(`a page acts only on the person of its entry (${stored})`, async () => {
    const cells = [];
    for (const person of Object.keys(STATES[stored])) {
      for (const step of Object.keys(during)) cells.push(await cell(stored, person, step));
    }
    expect(cells.map(([result]) => result)).toEqual(cells.map(([, expected]) => expected));
  }, 60_000);
}

test('an app leaves the entry of one whose name begins like its own', async () => {
  const errors = await start({ site: 'other' }, () => { delete globalThis.BroadcastChannel; });
  const page = await tab();
  await signIn(page, 'kit');
  await shows(page, 'for kit');
  const kept = () => page.evaluate(() => localStorage.getItem('exact.convex messages check'));
  expect(await kept()).toBe('+session-kit');

  play.site = 'sibling';
  await page.reload();
  await shows(page, 'for kit');
  expect(await entry(page)).toBe('+session-kit');
  expect(await kept()).toBe('+session-kit');
  expect(errors).toEqual([]);
}, 60_000);

test('a request for a token that rejects without an error is tried again', async () => {
  const errors = await start({}, () => { globalThis.refusals = 0; });
  await elsewhere('kit');
  const page = await tab();
  await page.waitForFunction(() => refusals === 2);
  await page.evaluate(() => { delete globalThis.refusals; });
  await shows(page, 'for kit');
  expect(errors).toEqual([]);
}, 60_000);
