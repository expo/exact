// Serve the document and the cookie API on separate loopback ports.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
import {suiteBrowser} from '../../../tools/browser/launch.mjs';
import {policyOf} from '../route-loading/publication-host.mjs';
import {staticPublication} from '../../serve/static-publication.mjs';
import {login, session, withLogin} from './login.mjs';

export async function staticSite({publish, served, MANIFEST, until}) {
  const browser = await suiteBrowser('chromium', {});
  let html;
  const anonymous = [];
  const site = Bun.serve({hostname: '127.0.0.1', port: 0, fetch(request) {
    if (new URL(request.url).pathname.startsWith('/api/')) {
      anonymous.push([request.headers.get('Cookie'), request.headers.get('Exact-Login')]);
      return Response.json({subject: 'public'});
    }
    return new Response(html, {headers: {'Content-Type': 'text/html'}});
  }});
  const user = login('alice');
  const api = Bun.serve({hostname: '127.0.0.1', port: 0, async fetch(request) {
    const path = new URL(request.url).pathname;
    if (path === '/logout') return new Response(request.headers.get('referer') ?? 'No referrer');
    if (request.headers.get('Origin') !== site.url.origin) return new Response(null, {status: 403});
    const current = request.headers.get('Cookie')?.includes('session=active') ? user : null;
    const response = request.method === 'OPTIONS' ? new Response(null, {status: 204})
      : path === '/auth/session' ? session(current) : await withLogin(request, current, () => {
        const name = request.headers.get('X-Exact-Account');
        if (request.method !== 'POST' || !((path === '/auth/sign-in' && name === 'exactSignIn')
            || (path === '/auth/sign-out' && name === 'exactSignOut'))) return new Response(null, {status: 403});
        const value = name === 'exactSignIn' ? 'active' : 'expired';
        const location = name === 'exactSignOut' ? '/logout' : undefined;
        return Response.json({ok: true, code: '', message: '', retryable: false, location},
          {headers: {'Set-Cookie': `session=${value}; HttpOnly; SameSite=Strict; Path=/`}});
      });
    for (const [key, value] of Object.entries({
      'Allow-Origin': site.url.origin, 'Allow-Credentials': 'true', 'Allow-Methods': 'GET, POST',
      'Allow-Headers': 'Exact-Login, X-Exact-Account, Content-Type', 'Expose-Headers': 'Exact-Login',
    })) response.headers.set('Access-Control-' + key, value);
    return response;
  }});
  try {
    const manifest = structuredClone(MANIFEST);
    manifest.auth.web.origin = api.url.origin;
    const source = readFileSync(join(import.meta.dir, 'routed.contract'), 'utf8');
    html = await served(publish('static', source, manifest), '/profile');
    const context = await browser.newContext();
    const page = await context.newPage();
    await page.goto(site.url.origin + '/profile');
    await until(page, 'signed-out');
    await page.getByTestId('sign-in').click();
    await until(page, 'alice', 'subject');
    await page.reload();
    await until(page, 'alice', 'subject');
    await until(page, 'public', 'profile');
    assert.equal(await page.evaluate(() => document.cookie), '');
    assert.ok(anonymous.length > 0);
    for (const headers of anonymous) assert.deepEqual(headers, [null, null]);
    await page.getByTestId('sign-out').click();
    await page.waitForURL(api.url.origin + '/logout');
    assert.equal(await page.locator('body').innerText(), 'No referrer');
    await page.goBack();
    await until(page, 'signed-out');
  } finally {
    api.stop(true);
    site.stop(true);
    await browser.close();
  }
}

export function mountedGate({publish, MANIFEST, install, openTab, until, backend}) {
  const manifest = {...MANIFEST, web_mounted_references: true};
  const source = `routes nav:
  mounted "/" render=build

type Account = { state: string, subject: string, error: string }
type Profile = { subject: string }

source greeting() -> Profile:
  origin serving
  url "/api/greeting"

source profile() -> Profile:
  origin serving
  url "/api/me"

component App:
  resource account = exactAccount() as shape Account
  resource hello = greeting() as shape Profile
  view:
    column:
      text account.state testId="state"
      text hello.subject testId="greeting"
      for entry in stack(nav) key=entry.id:
        column navigationKey=entry.id.toString():
          PrivateProfile(signedIn=account.state == "signed-in")

component PrivateProfile(signedIn: bool):
  resource data = profile() when signedIn as shape Profile
  view:
    text data.subject testId="private-profile"
`;
  let publication;
  return async (context, violations) => {
    publication ??= staticPublication(publish('mounted-gate', source, manifest));
    const html = (await publication('/')).found.body.toString();
    const tab = await openTab(context, violations, '/', async page => {
      await page.route('**/', route =>
        route.fulfill({body: html, headers: {'Content-Type': 'text/html', 'Content-Security-Policy': policyOf(html)}}));
      await page.route(/\.m?js$/, async route => {
        const {found} = await publication(new URL(route.request().url()).pathname);
        await route.fulfill({body: found.body, contentType: 'text/javascript'});
      });
    });
    await until(tab, 'signed-out');
    await until(tab, 'anonymous', 'greeting');
    assert.equal(await tab.getByTestId('private-profile').textContent(), '');
    assert.ok(!backend.asked.some(call => call.path === '/api/me'));
    await install(context, 'alice');
    await tab.reload();
    await until(tab, 'alice', 'private-profile');
  };
}
