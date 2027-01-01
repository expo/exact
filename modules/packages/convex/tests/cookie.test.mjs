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

/** What the servers know. `deaf` refuses each sign-out with a 401. `held` has a promise for each path whose answer waits, and others take `delay` ms. */
const fresh = () => ({
  site: 'sibling', life: 3600, delay: 0, named: true, deaf: false, serial: 0, access: new Map(), sessions: new Map(), heard: [], revoked: [], running: 0, most: 0, held: {},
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
  else if (play.deaf) reply = json(401, null);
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
/** The requests for `path`, or all. */
const count = path => play.heard.filter(heard => !path || heard === path).length;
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

test('a sign-out of an unknown person ends before the next sign-in, or at the next start', async () => {
  const errors = await start();
  await elsewhere('kit');
  const offline = async page => {
    await context.route(REQUESTS, route => route.abort());
    await press(page, 'Leave');
    await shows(page, WARNING);
    expect(await entry(page)).toBe('-');
    await context.unroute(REQUESTS);
  };
  await context.route(REQUESTS, route => route.abort());
  const page = await tab();
  await offline(page);
  await signIn(page, 'robin');
  await shows(page, 'for robin');
  expect(play.revoked).toEqual(['kit']);
  await page.reload();
  await shows(page, 'for robin');
  expect(await entry(page)).toBe('+session-robin');

  // The page cannot know that it is somebody else, and ends the session that it finds.
  await page.evaluate(() => localStorage.clear());
  await context.route(REQUESTS, route => route.abort());
  await page.reload();
  await offline(page);
  await elsewhere('sam');
  await page.reload();
  await page.waitForFunction(name => localStorage.getItem(name) === null, ENTRY);
  await signedOut(page);
  expect(play.revoked).toEqual(['kit', 'sam']);
  expect(await owner()).toBe(undefined);
  expect(errors).toEqual([]);
}, 60_000);

test('a tab that has not heard of a sign-out does not undo it', async () => {
  const errors = await start();
  const first = await tab(), second = await context.newPage();
  await signIn(first, 'kit');
  await shows(first, 'for kit');
  // As if the events came after the answer.
  await second.addInitScript(() => {
    delete globalThis.BroadcastChannel;
    const add = globalThis.addEventListener;
    globalThis.addEventListener = (type, ...rest) => { if (type !== 'storage') add(type, ...rest); };
  });
  const wait = hold(TOKEN);
  await second.goto(page('sibling'));
  await wait.heard;
  delete play.held[TOKEN];
  await press(first, 'Sign out');
  await first.waitForFunction(name => localStorage.getItem(name) === '-session-kit', ENTRY);
  wait.release();
  await signedOut(first);
  await idle(first);
  expect(play.revoked).toEqual(['kit']);
  expect(await owner()).toBe(undefined);
  expect(await entry(first)).toBe(null);
  expect(errors).toEqual([]);
}, 60_000);

test('a sign-out that the server refuses stays unfinished', async () => {
  await start({ deaf: true });
  const page = await tab();
  await signIn(page, 'kit');
  await shows(page, 'for kit');
  await press(page, 'Sign out');
  await shows(page, WARNING);
  for (const times of [1, 2]) {
    await signedOut(page);
    expect(count(SIGN_OUT)).toBe(times);
    expect(await entry(page)).toBe('-session-kit');
    expect(await owner()).toBe('kit');
    await page.reload();
    await page.getByText('An earlier sign-out is not finished.').waitFor();
  }
  play.deaf = false;
  await page.reload();
  await page.waitForFunction(name => localStorage.getItem(name) === null, ENTRY);
  await signedOut(page);
  expect(play.revoked).toEqual(['kit']);
  expect(await owner()).toBe(undefined);
}, 60_000);

test('a browser without Web Locks refuses the sign-in', async () => {
  await start({}, () => Object.defineProperty(navigator, 'locks', { value: undefined }));
  await elsewhere('kit');
  const page = await tab(), reasons = page.getByText('This page has no Web Locks (`navigator.locks`)');
  await reasons.waitFor();
  await signIn(page, 'robin');
  await reasons.nth(1).waitFor();
  await signedOut(page);
  await press(page, 'Leave');
  await shows(page, WARNING);
  expect(play.heard).toEqual([]);
}, 60_000);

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
  const page = await tab(), reason = page.getByText('`sessionId` claim');
  await signedOut(page);
  await signIn(page, 'kit');
  await reason.waitFor();
  await signedOut(page);
  expect(play.revoked).toEqual(['kit']);
  expect(await entry(page)).toBe(null);

  // The page did not start this session, so only a sign-out ends it.
  await elsewhere('robin');
  const before = count(TOKEN);
  await page.reload();
  await reason.waitFor();
  await signedOut(page);
  expect(count(TOKEN)).toBe(before + 1);
  expect(await owner()).toBe('robin');
  await press(page, 'Leave');
  await heard(SIGN_OUT, 2);
  await idle(page);
  expect(play.revoked).toEqual(['kit', 'robin']);
  expect(await entry(page)).toBe(null);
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
 * - `leave`: the person leaves. Without a name in the entry, that is whoever owns the cookie.
 * - `cut`: the person leaves without a network, and the next start has one.
 * - `enter`: ROBIN signs in.
 *
 * A cell has who is shown, whose session the page ended, its entry, and the cookie's owner.
 */
const NOBODY = 'nobody | - | none | nobody', ROBIN = 'robin | - | +robin | robin', SAM = 'sam | - | +sam | sam';
const KIT = 'kit | - | +kit | kit', KIT_LEFT = 'nobody | kit | none | nobody', KIT_THEN_ROBIN = 'robin | kit | +robin | robin';
const SAM_LEFT = 'nobody | sam | none | nobody', SAM_THEN_ROBIN = 'robin | sam | +robin | robin';
const STATES = {
  'no entry': {
    nobody: { start: NOBODY, leave: NOBODY, cut: NOBODY, enter: ROBIN },
    kit: { start: KIT, leave: KIT_LEFT, cut: KIT_LEFT, enter: ROBIN },
    sam: { start: SAM, leave: SAM_LEFT, cut: SAM_LEFT, enter: ROBIN },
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
    kit: { start: KIT_LEFT, leave: KIT_LEFT, cut: KIT_LEFT, enter: KIT_THEN_ROBIN },
    sam: { start: SAM_LEFT, leave: SAM_LEFT, cut: SAM_LEFT, enter: SAM_THEN_ROBIN },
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
  // An unfinished sign-out without a name comes before every question.
  const question = stored === '-' ? SIGN_OUT : TOKEN, wait = hold(question), screen = await tab();
  await wait.heard;
  delete play.held[question];
  await during[step](screen);
  // The first answer is still held, so a second request is that of the step.
  if (step !== 'start') await heard('', 2);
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

/**
 * What runs while the person leaves, and whose session that must end. Each resolves once the server
 * has the request, whose answer waits.
 */
const MOMENTS = {
  'a sign-in without an answer': [undefined, async page => {
    const wait = hold(SIGN_IN);
    await press(page, 'Enter again');
    await wait.heard;
    expect(await owner()).toBe(undefined);
  }],
  'a sign-in without an answer on top of another': ['kit', async page => {
    await signIn(page, 'kit');
    await shows(page, 'for kit');
    const wait = hold(SIGN_IN);
    await press(page, 'Enter again');
    await wait.heard;
  }],
  'a sign-in between its cookie and its token': ['robin', async page => {
    const wait = hold(TOKEN);
    await press(page, 'Enter again');
    await wait.heard;
    expect(await owner()).toBe('robin');
  }],
  'the restore of an unknown person': ['kit', async page => {
    await elsewhere('kit');
    const wait = hold(TOKEN);
    await page.reload();
    await wait.heard;
  }],
  'a request for the next token': ['kit', async page => {
    play.life = 12;
    await signIn(page, 'kit');
    await shows(page, 'for kit');
    await hold(TOKEN).heard;
  }],
  'no request, and nobody is known': ['kit', () => elsewhere('kit')],
};
/** How the sign-out goes on. */
const ENDS = {
  async 'with a network'(page) {
    await press(page, 'Leave');
    await heard(SIGN_OUT, 1);
    await idle(page);
    expect(await page.getByText(WARNING).count()).toBe(0);
  },
  async 'without a network until the next start'(page) {
    await context.route(REQUESTS, route => route.abort());
    await press(page, 'Leave');
    await shows(page, WARNING);
    expect(await entry(page)).toStartWith('-');
    expect(play.revoked).toEqual([]);
    await context.unroute(REQUESTS);
    await page.reload();
  },
  async 'through a reload before the answer'(page) {
    const wait = hold(SIGN_OUT);
    await press(page, 'Leave');
    await wait.heard;
    expect(await entry(page)).toStartWith('-');
    await page.reload({ waitUntil: 'commit' });
    wait.release();
  },
};
for (const [moment, [person, begin]] of Object.entries(MOMENTS)) {
  test(`a sign-out during ${moment} ends the session`, async () => {
    for (const [how, end] of Object.entries(ENDS)) {
      const errors = await start();
      const page = await tab();
      await signedOut(page);
      await idle(page);
      await begin(page);
      // The first answer still waits. Later ones do not.
      const waiting = Object.values(play.held);
      play.held = {};
      await end(page);
      await page.waitForFunction(name => localStorage.getItem(name) === null, ENTRY);
      for (const wait of waiting) wait.release();
      await idle(page);
      const connections = [];
      page.on('websocket', socket => connections.push(socket.url()));
      await page.reload();
      await signedOut(page);
      await idle(page);
      expect([how, play.revoked, await owner(), await entry(page)]).toEqual([how, person ? [person] : [], undefined, null]);
      expect(count(SIGN_OUT)).toBeGreaterThan(0);
      expect(connections).toEqual([]);
      expect(errors).toEqual([]);
      await context.close();
    }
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
