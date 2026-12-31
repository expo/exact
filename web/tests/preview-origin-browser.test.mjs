import {expect, test} from 'bun:test';
import {copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import {publishedPage, scriptIn, webPublisher} from './support/browser.mjs';

const root = resolve(import.meta.dir, '../..');
// The computer's address on a private network, as a second device opens it.
const lan = [192, 168, 1, 20].join('.');

const gallery = `font "Extra" = "assets/fonts/Extra-Regular.ttf"

routes nav:
  gallery "/" ?theme: string = "light" & locale: string = "en" Gallery
  story "/story" ?theme: string = "light" & locale: string = "en" Story

component App:
  view:
    main:
      outlet

component Gallery(theme: string, locale: string):
  action dark:
    nav = replace(nav, path("gallery", theme="dark", locale=locale))
  action german:
    nav = replace(nav, path("gallery", theme=theme, locale="de"))
  view:
    column:
      button "Dark" press=dark
      button "Deutsch" press=german
      for width in [360, 745] key=width:
        iframe src=path("story", theme=theme, locale=locale) title=\`Preview \${width}\` sandbox="allow-scripts allow-same-origin" width=width height=300

component Story(theme: string, locale: string):
  state n = 0
  action add:
    n = n + 1
  action speak:
    setLocale(locale)
  task language key=locale:
    after(1, speak)
  view:
    column background-color=(theme == "dark" ? "#000000" : "#ffffff"):
      text(t("hello"), testId="hello", font-family="Extra, system-ui")
      text "First edition" testId="edition"
      button \`count \${n}\` testId="count" press=add
`;

function writeGallery(app, paths) {
  mkdirSync(join(app, 'assets/fonts'), {recursive:true});
  mkdirSync(join(app, 'strings'));
  copyFileSync(join(root, 'fonts/extra/Extra-Regular.ttf'), join(app, 'assets/fonts/Extra-Regular.ttf'));
  writeFileSync(join(app, 'strings/en.json'), '{"hello":"Hello"}');
  writeFileSync(join(app, 'strings/de.json'), '{"hello":"Hallo"}');
  writeFileSync(join(app, 'app.contract'), gallery);
  writeFileSync(join(app, 'app.json'), JSON.stringify({
    name:'Gallery', app:{id:'dev.exact.gallery', name:'Gallery'}, web_previews:{paths},
  }));
}

/** The frames of both widths, once each shows a story that \`ready\` accepts. */
async function stories(page, ready) {
  const deadline = Date.now() + 20_000;
  for (;;) {
    const frames = page.frames().filter(frame => frame !== page.mainFrame());
    const shown = await Promise.all(frames.map(frame => frame.evaluate(() => ({
      width: innerWidth,
      origin,
      hello: document.querySelector('[data-testid=hello]')?.textContent,
      edition: document.querySelector('[data-testid=edition]')?.textContent,
      ground: getComputedStyle(document.querySelector('[data-testid=hello]').parentElement).backgroundColor,
      font: [...document.fonts].some(face => face.family.includes('Extra') && face.status === 'loaded'),
      parent: (() => { try { return parent.document.title; } catch (error) { return error.name; } })(),
    })).catch(() => null)));
    if (shown.length === 2 && shown.every(story => story && ready(story))) return {frames, shown};
    if (Date.now() > deadline) throw new Error('stories: ' + JSON.stringify(shown));
    await Bun.sleep(50);
  }
}

/** `exact dev` for `app`, and a wait for the port that a line of its log names. */
function serve(app, args, env = {}) {
  const dev = Bun.spawn([webPublisher(process.env.EXACT_BIN), 'dev', ...args, '--port', '0', '--no-interactive'],
    {cwd:app, stdin:'ignore', stdout:'ignore', stderr:'pipe', env:{...process.env, ...env}});
  let log = '';
  (async () => { for await (const chunk of dev.stderr) log += new TextDecoder().decode(chunk); })();
  const port = async pattern => {
    for (const end = Date.now() + 20_000; !pattern.test(log); await Bun.sleep(20)) {
      if (Date.now() > end || dev.exitCode !== null) throw new Error(log);
    }
    return pattern.exec(log)[1];
  };
  return {dev, port};
}

test('exact dev serves previews from an origin of their own on every address', async () => {
  const app = mkdtempSync(join(tmpdir(), 'exact-gallery-'));
  let dev, browser;
  try {
    writeGallery(app, 'dev');
    let port;
    ({dev, port} = serve(app, ['--lan']));
    const previews = await port(/serving previews on port (\d+)/);
    const main = await port(/serving http:\/\/127\.0\.0\.1:(\d+)/);
    browser = await suiteBrowser('chromium', {args:[`--host-resolver-rules=MAP ${lan} 127.0.0.1`]});
    for (const host of ['127.0.0.1', 'localhost', lan]) {
      const page = await browser.newPage();
      await page.goto(`http://${host}:${main}/`);
      const origin = `http://${host}:${previews}`;
      const {frames, shown} = await stories(page, story => story.font && story.hello === 'Hello');
      expect(shown.map(story => story.width)).toEqual([360, 745]);
      for (const story of shown) {
        expect(story).toMatchObject({origin, ground:'rgb(255, 255, 255)', parent:'SecurityError'});
      }
      expect(await page.locator('meta[http-equiv="Content-Security-Policy"]').getAttribute('content'))
        .toBe('frame-src ' + origin);
      await frames[0].locator('[data-testid=count]').click();
      await frames[0].getByText('count 1').waitFor({timeout:5000});
      await page.close();
    }

    const page = await browser.newPage();
    await page.goto(`http://127.0.0.1:${main}/`);
    await page.getByText('Dark').click();
    await page.getByText('Deutsch').click();
    const chosen = story => story.hello === 'Hallo' && story.ground === 'rgb(0, 0, 0)';
    await stories(page, story => chosen(story) && story.edition === 'First edition');
    writeFileSync(join(app, 'app.contract'), gallery.replace('First edition', 'Second edition'));
    await stories(page, story => chosen(story) && story.edition === 'Second edition');

    await page.goto(`http://127.0.0.1:${main}/story?theme=dark`);
    await page.getByText('Second edition').waitFor({timeout:5000});
  } finally {
    await browser?.close();
    dev?.kill();
    await dev?.exited;
    rmSync(app, {recursive:true, force:true});
  }
}, 90_000);

test('behind a proxy, exact dev writes the preview origin that the environment names', async () => {
  const app = mkdtempSync(join(tmpdir(), 'exact-gallery-proxy-'));
  let dev;
  try {
    writeGallery(app, 'dev');
    let port;
    ({dev, port} = serve(app, [], {EXACT_DEV_PREVIEW_URL:'https://stories.example/'}));
    const main = await port(/serving http:\/\/127\.0\.0\.1:(\d+)/);
    const html = await (await fetch(`http://127.0.0.1:${main}/`)).text();
    expect(html).toContain('content="frame-src https://stories.example"');
    expect(html).toContain('data-preview-paths="https://stories.example"');
  } finally {
    dev?.kill();
    await dev?.exited;
    rmSync(app, {recursive:true, force:true});
  }
}, 30_000);

test('a bound path stays out of a frame without an origin of its own', async () => {
  const app = mkdtempSync(join(tmpdir(), 'exact-gallery-opaque-'));
  let browser;
  try {
    const other = 'https://other.example';
    writeFileSync(join(app, 'app.json'), JSON.stringify({
      name:'Gallery', app:{id:'dev.exact.gallery', name:'Gallery'},
      web_previews:{paths:'https://stories.example', origin:other},
    }));
    writeFileSync(join(app, 'app.contract'), `component App:
  state path = "/story"
  state other = "${other}/card"
  view:
    column:
      iframe src=path sandbox="allow-scripts" title="Opaque path"
      iframe src=path sandbox="allow-scripts allow-same-origin" title="Isolated path"
      iframe src=other sandbox="allow-scripts" title="Opaque address"
`);
    browser = await suiteBrowser('chromium');
    const page = await publishedPage(app, join(app, 'site'), browser);
    // The three mount in one pass, in document order.
    await page.waitForFunction(() => [...document.querySelectorAll('exact-preview')].at(-1)?.shadowRoot?.querySelector('iframe'));
    const mounted = await page.evaluate(() => [...document.querySelectorAll('exact-preview')]
      .map(host => host.shadowRoot?.querySelector('iframe')?.src ?? null));
    expect(mounted).toEqual([null, 'https://stories.example/story', other + '/card']);
  } finally {
    await browser?.close();
    rmSync(app, {recursive:true, force:true});
  }
}, 30_000);

test('a publication loads preview paths only from the origin that app.json names', () => {
  const app = mkdtempSync(join(tmpdir(), 'exact-gallery-policy-'));
  try {
    const stories = 'https://stories.example';
    const isolated = 'sandbox="allow-scripts allow-same-origin"';
    const cases = [
      [`src=url ${isolated}`, {paths:stories}, null],
      [`src="/story" ${isolated}`, {paths:stories}, null],
      [`src="/story" ${isolated}`, {paths:stories, origin:'https://other.example'}, null],
      ['src="https://other.example/" sandbox=""', {paths:'dev', origin:'https://other.example'}, null, false],
      [`src=url ${isolated}`, {paths:'dev'}, 'no origin for its previews'],
      ['src=url sandbox="allow-scripts"', {paths:stories}, 'Add allow-same-origin'],
      ['src="/story" sandbox=""', {paths:stories}, 'Add allow-same-origin'],
      [`src=url ${isolated}`, {paths:stories, origin:"'self'"}, 'Remove one of them'],
      [`src=url ${isolated}`, {paths:'*'}, 'canonical HTTPS'],
      [`src=url ${isolated}`, {paths:`http://${lan}:8766`}, 'canonical HTTPS'],
      [`src=url ${isolated}`, {paths:stories + '/v1'}, 'canonical HTTPS'],
    ];
    const run = (...args) => {
      const result = Bun.spawnSync([webPublisher(process.env.EXACT_BIN), ...args], {cwd:app});
      return {passed:result.exitCode === 0, text:result.stdout.toString()};
    };
    for (const [index, [attributes, web_previews, refusal, separate = true]] of cases.entries()) {
      const site = join(app, 'out-' + index);
      writeFileSync(join(app, 'app.json'),
        JSON.stringify({name:'Gallery', app:{id:'dev.exact.gallery', name:'Gallery'}, web_previews}));
      writeFileSync(join(app, 'app.contract'),
        `component App:\n  state url = "/story"\n  view:\n    iframe ${attributes} title="Story"\n`);
      const {passed, text} = run('--static-web', 'build', app, '--out', site, '--json');
      expect(passed, text).toBe(!refusal);
      if (refusal) {
        expect(JSON.parse(text).findings[0].message).toContain(refusal);
        // A check cannot know where a site will be served, so it leaves that fault to the build.
        if (web_previews.paths === 'dev') expect(run('check', 'web').passed).toBe(true);
        continue;
      }
      const html = readFileSync(join(site, 'index.html'), 'utf8');
      expect(html.includes('data-preview-paths')).toBe(separate);
      if (!separate) continue;
      expect(html).toContain(`data-preview-paths="${stories}"`);
      expect(/frame-src ([^"]*)"/.exec(html)[1].split(' ')).toContain(stories);
      expect(html).toContain('<exact-preview');
      expect(scriptIn(site, 'exact-preview.*.mjs')).toBeTruthy();
    }
  } finally {
    rmSync(app, {recursive:true, force:true});
  }
});
