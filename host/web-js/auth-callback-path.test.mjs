// app.json's `host.web.authCallback`: the JS web build writes the sign-in callback page and its script at the path,
// names the path in routes.json, and serve answers both there as it answers Exact's own; a route at the path is refused.
import { test, expect } from 'bun:test';
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { createServer } from 'node:http';
import { serveBuildTree } from '../web/serve.mjs';
import { sitePages } from './render.mjs';

const root = resolve(import.meta.dir, '../..');
const save = (dir, name, text) => writeFileSync(resolve(dir, name), text);
const manifest = web => ({ name: 'Signed', app: { id: 'test.signed', name: 'Signed', origin: 'https://app.example' }, host: { web } });
const source = 'routes nav\n  home "/" render=build\n\ncomponent App\n  view\n    text "home"\n';
const grants = path => `export const grants = 'auth.session https://login.example.com\\nauth.callback https://app.example${path}';\nexport const answer = () => { throw new Error("no sources"); };\n`;
async function build(dir) {
  const child = Bun.spawn([process.execPath, 'host/web-js/build.mjs', dir, '--out', resolve(dir, 'dist'), '--render', 'js'], { cwd: root, stdout: 'pipe', stderr: 'pipe' });
  const [status, out, err] = await Promise.all([child.exited, new Response(child.stdout).text(), new Response(child.stderr).text()]);
  return { status, output: out + err };
}
async function serving(dist, run) {
  const server = createServer((req, res) => serveBuildTree(dist, req, res, { pages: sitePages(dist) }));
  await new Promise(ok => server.listen(0, '127.0.0.1', ok));
  try { await run(`http://127.0.0.1:${server.address().port}`); }
  finally { server.closeAllConnections(); await new Promise(ok => server.close(ok)); }
}

test('the callback page and its script land at host.web.authCallback and are served there with no referrer and no store', async () => {
  const dir = mkdtempSync(resolve(root, 'target/auth-callback-path-'));
  try {
    save(dir, 'app.json', JSON.stringify(manifest({ authCallback: '/oauth/return' }))); save(dir, 'app.contract', source); save(dir, 'app.ts', grants('/oauth/return'));
    const made = await build(dir);
    expect(made.status, made.output).toBe(0);
    const dist = resolve(dir, 'dist');
    expect(readFileSync(resolve(dist, 'oauth/return'), 'utf8')).toContain('<script src="./return.js">');
    expect(readFileSync(resolve(dist, 'oauth/return.js'), 'utf8')).toContain("type: 'exact-auth'");
    // Only the client metadata, which names the moved page, stays under Exact's path.
    expect(readdirSync(resolve(dist, '.exact/auth'))).toEqual(['client-metadata.web.json']);
    expect(JSON.parse(readFileSync(resolve(dist, '.exact/auth/client-metadata.web.json'), 'utf8')).redirect_uris).toEqual(['https://app.example/oauth/return']);
    expect(JSON.parse(readFileSync(resolve(dist, 'routes.json'), 'utf8')).authCallback).toBe('/oauth/return');
    expect(readFileSync(resolve(dist, '.gen/ts-data.js'), 'utf8')).toContain('authCall, "/oauth/return");');
    await serving(dist, async origin => {
      for (const [path, type] of [['/oauth/return', 'text/html'], ['/oauth/return.js', 'text/javascript']]) {
        const r = await fetch(origin + path + '?code=c&state=s', { headers: { accept: 'text/html' } });
        expect(r.status, path).toBe(200);
        expect(r.headers.get('content-type'), path).toStartWith(type);
        expect(r.headers.get('cache-control'), path).toBe('no-store');
        expect(r.headers.get('referrer-policy'), path).toBe('no-referrer');
      }
    });
    // With no client metadata to write, the build leaves no empty .exact/auth behind.
    save(dir, 'app.json', JSON.stringify({ ...manifest({ authCallback: '/oauth/return' }), app: { id: 'test.signed', name: 'Signed' } }));
    const bare = await build(dir);
    expect(bare.status, bare.output).toBe(0);
    expect(existsSync(resolve(dist, '.exact/auth'))).toBe(false);
  } finally { rmSync(dir, { recursive: true, force: true }); }
}, 120000);

test("without host.web.authCallback the page stays at Exact's path and routes.json names none", async () => {
  const dir = mkdtempSync(resolve(root, 'target/auth-callback-path-'));
  try {
    save(dir, 'app.json', JSON.stringify(manifest({}))); save(dir, 'app.contract', source); save(dir, 'app.ts', grants('/.exact/auth/callback'));
    const made = await build(dir);
    expect(made.status, made.output).toBe(0);
    const dist = resolve(dir, 'dist');
    expect(readFileSync(resolve(dist, '.exact/auth/callback'))).toEqual(readFileSync(resolve(root, 'host/web/auth-callback.html')));
    expect(existsSync(resolve(dist, '.exact/auth/callback.js'))).toBe(true);
    expect(JSON.parse(readFileSync(resolve(dist, 'routes.json'), 'utf8'))).not.toHaveProperty('authCallback');
  } finally { rmSync(dir, { recursive: true, force: true }); }
}, 120000);

test('a callback path an app route matches, or one that is no plain path, is refused', async () => {
  const dir = mkdtempSync(resolve(root, 'target/auth-callback-path-'));
  try {
    save(dir, 'app.ts', grants('/oauth/return'));
    save(dir, 'app.json', JSON.stringify(manifest({ authCallback: '/oauth/return' })));
    save(dir, 'app.contract', source.replace('  home "/" render=build\n', '  home "/" render=build\n  oauth "/oauth/:step"\n'));
    const routed = await build(dir);
    expect(routed.status).not.toBe(0);
    expect(routed.output).toContain('host.web.authCallback: route oauth ("/oauth/:step") matches /oauth/return');
    save(dir, 'app.contract', source);
    // A file extension types and caches the page by its name, and Exact's own trees are cached or hidden as theirs.
    for (const path of ['oauth/callback', '/oauth/return/', '/oauth/return?x=1', '/oauth/../callback', '/oauth//callback', '/oauth/return.html', '/oauth/return.js',
      '/assets/return', '/deck/return', '/.exact/auth/callback', '/.exact/return']) {
      save(dir, 'app.json', JSON.stringify(manifest({ authCallback: path })));
      const made = await build(dir);
      expect(made.status, path).not.toBe(0);
      expect(made.output, path).toContain('host.web.authCallback');
    }
  } finally { rmSync(dir, { recursive: true, force: true }); }
}, 120000);
