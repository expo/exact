// Follows docs/site/pages/server-driven-ui.md in Chrome: the guide's own files, commands and server.
import {expect, test} from 'bun:test';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync} from 'node:fs';
import {connect, createServer} from 'node:net';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {suiteBrowser} from '../../../tools/browser/launch.mjs';
import {publicationCLI} from './literal-browser.mjs';

const root = resolve(import.meta.dir, '../../..');
const guide = readFileSync(join(root, 'docs/site/pages/server-driven-ui.md'), 'utf8');

/** The guide's one code block in `language` that contains `mark`. */
function block(language, mark) {
  const found = [...guide.matchAll(/^```(\w+)\n([\s\S]*?)^```$/gm)]
    .filter(([, name, text]) => name === language && text.includes(mark));
  expect(found.length, `${language} blocks with ${mark}`).toBe(1);
  return found[0][2];
}

async function freePort() {
  const server = createServer().listen(0, '127.0.0.1');
  await once(server, 'listening');
  const {port} = server.address();
  server.close();
  await once(server, 'close');
  return port;
}

/** Starts a command and waits up to 30 s until it accepts connections on `port`. */
async function listening(command, args, cwd, port) {
  const child = spawn(command, args, {cwd, stdio: ['ignore', 'inherit', 'inherit']});
  let failed;
  child.once('error', error => failed = error);
  for (const end = Date.now() + 30000; Date.now() < end;) {
    if (failed) throw failed;
    if (child.exitCode !== null || child.signalCode !== null) throw new Error(`${command} exited before it listened`);
    const socket = connect(port, '127.0.0.1');
    const open = await new Promise(done => socket.once('connect', () => done(true)).once('error', () => done(false)));
    socket.destroy();
    if (open) return child;
    await Bun.sleep(50);
  }
  child.kill();
  throw new Error(`${command} did not listen on port ${port} within 30 s`);
}

async function stop(child) {
  if (!child || child.exitCode !== null || child.signalCode !== null) return;
  child.kill();
  await once(child, 'exit');
}

export const registerGuide = () => test('the guide for server-driven screens works as written', async () => {
  const work = mkdtempSync(join(tmpdir(), 'exact-newsroom-'));
  const app = join(work, 'newsroom'), service = join(work, 'newsroom-server');
  const ports = {8790: await freePort(), 8791: await freePort()};
  const write = (path, text) => {
    mkdirSync(dirname(path), {recursive: true});
    writeFileSync(path, text.replace(/\b879[01]\b/g, port => ports[port]));
  };
  let browser, site, screens;
  try {
    symlinkSync(root, join(work, 'exact'));
    write(join(app, 'app.contract'), block('contract', 'remote-surface'));
    write(join(app, 'app.json'), block('json', 'com.example.newsroom'));
    write(join(app, 'assets/surfaces.js'), block('js', 'observeSduiSurfaces'));
    write(join(app, 'serve.mjs'), block('js', 'createServer'));
    write(join(service, 'Cargo.toml'), block('toml', 'newsroom-server'));
    write(join(service, 'src/main.rs'), block('rust', 'fn main'));
    copyFileSync(join(root, 'rust-toolchain.toml'), join(service, 'rust-toolchain.toml'));
    // The repository's versions are the ones that an offline build has.
    copyFileSync(join(root, 'Cargo.lock'), join(service, 'Cargo.lock'));

    const target = join(root, 'target/newsroom');
    const cargo = Bun.spawnSync(['cargo', 'build', '--offline', '--target-dir', target, '--message-format=json'], {cwd: service});
    expect(cargo.exitCode, cargo.stderr.toString()).toBe(0);
    const messages = cargo.stdout.toString().trim().split('\n').map(line => JSON.parse(line));
    const {executable} = messages.find(message => message.target?.name === 'newsroom-server');
    const [command] = block('sh', '--static-web build').match(/^exact .*/m);
    const build = Bun.spawnSync(['sh', '-c', command.replace(/^exact/, '"$EXACT"')], {cwd: app, env: {...process.env, EXACT: await publicationCLI()}});
    expect(build.exitCode, build.stderr.toString() + readFileSync(join(app, 'dist.json'), 'utf8')).toBe(0);

    screens = await listening(executable, [], service, ports[8790]);
    site = await listening('node', ['serve.mjs'], app, ports[8791]);
    browser = await suiteBrowser();
    const page = await browser.newPage(), errors = [];
    page.setDefaultTimeout(10000);
    page.on('console', message => message.type() === 'error' && errors.push(message.text()));
    page.on('pageerror', error => errors.push(String(error)));
    const response = await page.goto(`http://127.0.0.1:${ports[8791]}/`);
    expect(await response.headerValue('content-security-policy')).toStartWith("script-src 'self' 'sha256-");

    await page.getByText('Rain clears by noon').waitFor();
    expect(await page.getByTestId('placeholder').isVisible()).toBe(false);
    const note = page.getByLabel('Your note');
    await note.fill('Bring boots');
    await page.getByRole('button', {name: 'Save story'}).click();
    await page.getByText('1', {exact: true}).waitFor();
    await page.getByRole('link', {name: 'Sport'}).click();
    await page.waitForURL('**/section/sport');
    await note.waitFor();
    expect(await note.inputValue()).toBe('Bring boots');
    // The page of the section also draws the screen when it is the first one a reader opens.
    await page.reload();
    await page.getByText('Rain clears by noon').waitFor();
    expect(errors.filter(text => !text.includes('favicon'))).toEqual([]);

    await stop(screens);
    await page.reload();
    await page.getByTestId('placeholder').waitFor();
    expect(await page.getByText('Rain clears by noon').count()).toBe(0);
  } finally {
    await browser?.close();
    await stop(site);
    await stop(screens);
    rmSync(work, {recursive: true, force: true});
  }
}, 300000);
