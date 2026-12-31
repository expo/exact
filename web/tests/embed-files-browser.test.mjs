/** The files of an app that stands in another folder than the page, or on another origin. */
import {afterAll, beforeAll, expect, test} from 'bun:test';
import {mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join} from 'node:path';
import {suiteBrowser} from '../../tools/browser/launch.mjs';
import clips from './fixtures/clear-clip.json';
import {until, webPublisher} from './support/browser.mjs';

const contract = `routes nav:
  home "/" Home:
    detail "/detail/:name" Detail
  notfound render=build

sound "assets/tick.wav"

component App:
  action follow(url: string):
    nav = go(nav, url)
  view:
    main navigationKey=\`\${top(nav).id}\` navigate=follow:
      outlet

component Home:
  resource said = label("app") as shape string else empty()
  state other = false
  action swap:
    other = !other
  action play:
    playSound("assets/tick.wav")
  action open:
    nav = push(nav, path("detail", "row"))
  view:
    column:
      image "assets/hero.svg" alt="Hero" width=40 height=40 testId="hero"
      image (other ? "assets/next.svg" : "assets/hero.svg") alt="Choice" width=40 height=40 testId="choice"
      image "badge" alt="Badge" width=40 height=40 -exact-tint-color="#ff00ff" testId="badge"
      image "symbol:icon.leaf" alt="Leaf" width=40 height=40 color="#00ffff" testId="leaf"
      image "https://photos.example/assets/hero.svg" alt="Full" width=40 height=40 testId="full"
      image "/photos/slow.svg" placeholder="assets/stand.svg" alt="Slow" width=40 height=40 testId="slow"
      for name in ["assets/row.svg", "assets/next.svg"] key=name:
        image name alt="Row" width=40 height=40 testId="row"
      video "assets/clip.webm" poster="assets/poster.svg" muted=true width=40 height=40 testId="clip"
      video muted=true width=40 height=40 testId="film":
        source "assets/film.webm" type="video/webm"
      text said
      button "Swap" press=swap
      button "Play" press=play
      button "Open" press=open

component Detail(name: string):
  action home:
    nav = back(nav)
  view:
    column:
      image (name == "row" ? "assets/detail.svg" : "assets/next.svg") alt="Detail" width=40 height=40 testId="detail"
      button "Back" press=home
`;
const square = fill => `<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40" viewBox="0 0 40 40"><path fill="${fill}" d="M0 0h40v40H0z"/></svg>`;
const pictures = ['next', 'row', 'detail', 'stand', 'badge', 'poster', 'icons/leaf'];
const files = hero => ({
  'app.json': JSON.stringify({app: {name: 'Files', id: 'org.example.files'}, web_image_templates: {badge: 'assets/badge.svg'}}),
  'app.contract': contract,
  'app.ts': 'export async function label(name: string): Promise<string> { return name + " code"; }',
  'app.forma': 'forma files\n\nicons\n  icon.leaf = icon(sf "leaf.fill", svg "icons/leaf.svg")\n',
  'assets/hero.svg': square(hero),
  ...Object.fromEntries(pictures.map(name => [`assets/${name}.svg`, square('black')])),
  'assets/clip.webm': Buffer.from(clips.webm, 'base64'),
  'assets/film.webm': Buffer.from(clips.webm, 'base64'),
  'assets/tick.wav': readFileSync(join(import.meta.dir, '../../semantics/corpus/actions/assets/tick.wav')),
});
// Each "i" is as wide as its size in the first font, and 0.6 of it in the second.
const brand = (colour, font, more = '') => ({
  'app.json': JSON.stringify({app: {name: 'Brand', id: 'org.example.brand'}}),
  'app.contract': `font "Brand" = "assets/Brand.ttf"

style Body:
  font-family="Brand, sans-serif"  font-size=20
  :hover:
    color="${colour}"

component App:
  state own = false
  action swap:
    own = true
  view:
    column:
      text "iiii" class=Body testId="fixed"
      text "iiii" font-size=20 font-family="Installed, serif" testId="installed"
      text "iiii" font-size=20 font-family=(own ? "Brand, sans-serif" : "serif") testId="chosen"
      button "Swap" press=swap
${more}`,
  'assets/Brand.ttf': readFileSync(join(import.meta.dir, '../..', font)),
});
const FITTED = `      text "iiii" font-size=20 font-family="Brand, sans-serif" width=40 text-fit="shrink 25%" testId="fitted"
`;
const MONO = 'fonts/exchequer-mono/ExchequerMono-Regular.ttf';
// The second folder has every character that HTML or CSS could read as its own.
const FIRST = '/apps/files/v1/', SECOND = "/apps/it's (v2)&copy/";
const engine = process.env.EXACT_WINDOW_BROWSER ?? 'chromium';
let root, browser, sites, brands;
beforeAll(async () => {
  root = mkdtempSync(join(tmpdir(), 'exact-embed-files-'));
  browser = await suiteBrowser(engine);
  sites = {[FIRST]: publish('red', files('red')), [SECOND]: publish('blue', files('blue'))};
  brands = {
    [FIRST]: publish('square', brand('red', 'layout/corpus/data/flow-square.ttf')),
    [SECOND]: publish('mono', brand('blue', MONO, FITTED)),
  };
}, 120_000);
/** Builds the embedded app `name` from its files, and returns the folder of its output. */
function publish(name, sources) {
  const app = join(root, name), site = join(root, name + '-site');
  for (const [file, bytes] of Object.entries(sources)) {
    mkdirSync(dirname(join(app, file)), {recursive: true});
    writeFileSync(join(app, file), bytes);
  }
  const build = Bun.spawnSync([webPublisher(process.env.EXACT_BIN), '--static-web', 'build', app, '--out', site, '--embed']);
  if (build.exitCode !== 0) throw new Error(build.stdout.toString() + build.stderr.toString());
  return site;
}
afterAll(async () => {
  await browser?.close();
  if (root) rmSync(root, {recursive: true, force: true});
});

/** Serves each site from its folder and records every address that a page asks for. */
function serve(folders, asked) {
  return Bun.serve({hostname: '127.0.0.1', port: 0, idleTimeout: 60, fetch(request) {
    const path = decodeURIComponent(new URL(request.url).pathname);
    if (path === '/shop/item') return new Response('<!doctype html><main></main><main></main>', {headers: {'content-type': 'text/html'}});
    // The stand-in stays, because this picture never comes.
    if (path === '/photos/slow.svg') return new Promise(() => {});
    asked.push(path);
    const folder = Object.keys(folders).find(folder => path.startsWith(folder));
    const headers = {'access-control-allow-origin': '*'};
    return folder ? new Response(Bun.file(join(folders[folder], path.slice(folder.length))), {headers}) : new Response(null, {status: 404});
  }});
}

async function open(server) {
  const page = await browser.newPage(), errors = [];
  page.setDefaultTimeout(10_000);
  page.on('pageerror', error => errors.push(error.message));
  await page.route('https://photos.example/**', route => route.fulfill({contentType: 'image/svg+xml', body: square('lime')}));
  await page.goto(server.url.href + 'shop/item');
  const colour = async item => {
    const shot = (await item.screenshot()).toString('base64');
    return page.evaluate(async shot => {
      const image = new Image();
      image.src = 'data:image/png;base64,' + shot;
      await image.decode();
      const canvas = new OffscreenCanvas(1, 1).getContext('2d');
      canvas.drawImage(image, -20, -20);
      return [...canvas.getImageData(0, 0, 1, 1).data].slice(0, 3).join();
    }, shot);
  };
  /** Waits until the middle of `item` has the colour. */
  const shows = async (item, wanted) => {
    let seen;
    await until(async () => (seen = await colour(item)) === wanted, 'colour').catch(() => {});
    expect(seen).toBe(wanted);
  };
  return {page, errors, shows};
}

const width = item => item.evaluate(node => {
  const text = node.ownerDocument.createRange();
  text.selectNodeContents(node);
  return Math.round(text.getBoundingClientRect().width);
});
/** Waits until the text of `item` has the width. */
const draws = async (item, wanted) => {
  let seen;
  await until(async () => (seen = await width(item)) === wanted, 'width').catch(() => {});
  expect(seen).toBe(wanted);
};

test.each(['its own origin', 'another origin'])('two apps from folders of %s show their own files', async place => {
  const asked = [], stray = [];
  const store = serve(sites, asked), host = place === 'another origin' ? serve({}, stray) : store;
  const {page, errors, shows} = await open(host);
  try {
    await page.evaluate(async addresses => {
      const hosts = document.querySelectorAll('main');
      window.apps = [];
      for (const [i, address] of addresses.entries()) apps.push((await import(address)).mount(hosts[i], {shadow: i === 0}));
    }, [FIRST, SECOND].map(folder => new URL(encodeURI(folder) + 'index.js', store.url).href));
    for (const [i, [folder, hero]] of [[FIRST, '255,0,0'], [SECOND, '0,0,255']].entries()) {
      const app = page.locator('main').nth(i), at = id => app.getByTestId(id);
      const own = name => asked.some(path => path.startsWith(`${folder}assets/${name}.`));
      await app.getByText('app code', {exact: true}).waitFor();
      for (const id of ['hero', 'choice']) await shows(at(id), hero);
      await shows(at('badge'), '255,0,255');
      await shows(at('leaf'), '0,255,255');
      await shows(at('slow'), '0,0,0');
      for (const row of await at('row').all()) await shows(row, '0,0,0');
      await shows(at('full'), '0,255,0');
      expect(await at('full').getAttribute('src')).toBe('https://photos.example/assets/hero.svg');
      expect(await at('clip').getAttribute('poster')).toContain('/assets/poster.');
      await until(() => ['poster', 'clip', 'film'].every(own), 'poster and videos');

      await app.getByRole('button', {name: 'Swap'}).click();
      await shows(at('choice'), '0,0,0');
      await app.getByRole('button', {name: 'Play'}).click();
      await until(() => own('tick'), 'sound');
      await app.getByRole('button', {name: 'Open'}).click();
      await shows(at('detail'), '0,0,0');
      await app.getByRole('button', {name: 'Back'}).click();
      await shows(at('hero'), hero);
    }
    expect([...asked, ...stray].filter(path => ![FIRST, SECOND].some(folder => path.startsWith(folder)) && path !== '/favicon.ico')).toEqual([]);
    expect(errors).toEqual([]);
  } finally {
    await page.context().close();
    store.stop(true);
    host.stop(true);
  }
}, 60_000);

test('two versions of an app draw with their own font and sheet', async () => {
  const asked = [], stray = [], store = serve(brands, asked), host = serve({}, stray);
  const {page, errors} = await open(host);
  try {
    // The page has a family of that name too, which it draws with a system font. Its other font
    // stands for one that is installed on the machine.
    const none = await page.evaluate(async mono => {
      document.fonts.add(await new FontFace('Installed', `url(data:font/ttf;base64,${mono})`).load());
      const own = Object.assign(document.createElement('p'), {id: 'page', textContent: 'iiii'});
      own.style.font = '20px Brand,sans-serif';
      document.body.append(own);
      return document.fonts.size;
    }, readFileSync(join(import.meta.dir, '../..', MONO)).toString('base64'));
    const before = await width(page.locator('#page'));
    for (const shadow of [true, false]) {
      await page.evaluate(async ([addresses, shadow]) => {
        window.apps = [];
        // The first version stands on the page twice.
        for (const address of [addresses[0], ...addresses]) {
          const place = document.body.appendChild(document.createElement('section'));
          apps.push((await import(address)).mount(place, {shadow}));
        }
      }, [[FIRST, SECOND].map(folder => new URL(encodeURI(folder) + 'index.js', store.url).href), shadow]);
      const places = page.locator('section'), sizes = [80, 80, 48], colours = ['255, 0, 0', '255, 0, 0', '0, 0, 255'];
      for (const [i, size] of sizes.entries()) {
        const place = places.nth(i);
        await draws(place.getByTestId('fixed'), size);
        await draws(place.getByTestId('installed'), 48);
        await place.getByTestId('fixed').hover();
        expect(await place.getByTestId('fixed').evaluate(node => getComputedStyle(node).color)).toBe(`rgb(${colours[i]})`);
        await place.getByRole('button', {name: 'Swap'}).click();
        await draws(place.getByTestId('chosen'), size);
      }
      expect(await width(page.locator('#page'))).toBe(before);

      const faces = i => page.evaluate(i => { apps[i].destroy(); return document.fonts.size; }, i);
      const all = await page.evaluate(() => document.fonts.size);
      expect(await faces(0)).toBe(all);
      await draws(places.nth(1).getByTestId('fixed'), 80);
      const second = await faces(1);
      expect(second).toBeGreaterThan(none);
      expect(second).toBeLessThan(all);
      await draws(places.nth(2).getByTestId('fixed'), 48);
      expect(await faces(2)).toBe(none);
      await page.evaluate(() => document.querySelectorAll('section').forEach(place => place.remove()));
    }
    for (const folder of [FIRST, SECOND]) expect(asked.some(path => path.startsWith(`${folder}assets/Brand.`))).toBe(true);
    expect([...asked, ...stray].filter(path => path.includes('Brand') && ![FIRST, SECOND].some(folder => path.startsWith(folder)))).toEqual([]);
    expect(errors).toEqual([]);
  } finally {
    await page.context().close();
    store.stop(true);
    host.stop(true);
  }
}, 60_000);

test('a copy of an app draws with its font after another copy found none', async () => {
  const store = serve({[FIRST]: brands[FIRST], '/apps/copy/': brands[FIRST]}, []), {page, errors} = await open(store);
  try {
    await page.route('**/apps/copy/assets/**', route => route.fulfill({status: 404}));
    for (const shadow of [true, false]) {
      const start = folder => page.evaluate(async ([address, shadow]) => {
        const place = document.body.appendChild(document.createElement('section'));
        (window.apps ??= []).push((await import(address)).mount(place, {shadow}));
      }, [store.url.href + folder.slice(1) + 'index.js', shadow]);
      const places = page.locator('section');
      await start('/apps/copy/');
      await page.waitForFunction(() => [...document.fonts].some(face => face.status === 'error'));
      // WebKit keeps the system font for the name once it has drawn a frame without the file.
      await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
      await start(FIRST);
      await draws(places.nth(1).getByTestId('fixed'), 80);
      await page.evaluate(() => apps[0].destroy());
      await draws(places.nth(1).getByTestId('fixed'), 80);
      await page.evaluate(() => {
        apps[1].destroy();
        apps = [];
        document.querySelectorAll('section').forEach(place => place.remove());
      });
    }
    expect(errors).toEqual([]);
  } finally {
    await page.context().close();
    store.stop(true);
  }
}, 60_000);

test('an app in a frame draws with its font there', async () => {
  const store = serve(brands, []), {page, errors} = await open(store);
  try {
    const sheets = () => page.evaluate(() => [document, frame.contentDocument].map(doc => doc.head.querySelectorAll('style:not([data-exact-scope])').length));
    await page.evaluate(() => { window.frame = document.body.appendChild(document.createElement('iframe')); });
    for (const shadow of [true, false]) {
      await page.evaluate(async ([address, shadow]) => {
        const {mount} = await import(address);
        window.start = doc => mount(doc.body.appendChild(doc.createElement('section')), {shadow});
        window.apps = [null, start(frame.contentDocument)];
      }, [new URL(encodeURI(SECOND) + 'index.js', store.url).href, shadow]);
      const inside = page.frameLocator('iframe').getByTestId('fixed');
      await draws(inside, 48);
      // The system font fits at the full size, so this text shrinks after its own font has loaded.
      await draws(page.frameLocator('iframe').getByTestId('fitted'), 40);
      await page.evaluate(() => { apps[0] = start(document); });
      await draws(page.locator('section').getByTestId('fixed'), 48);
      expect(await sheets()).toEqual([1, 1]);
      await page.evaluate(() => apps[0].destroy());
      expect(await sheets()).toEqual([0, 1]);
      await draws(inside, 48);
      await page.evaluate(() => apps[1].destroy());
      expect(await sheets()).toEqual([0, 0]);
      await page.evaluate(() => [document, frame.contentDocument].forEach(doc => doc.querySelector('section').remove()));
    }
    expect(errors).toEqual([]);
  } finally {
    await page.context().close();
    store.stop(true);
  }
}, 60_000);

test('fonts need no head, and a mount that throws leaves none', async () => {
  const store = serve(brands, []), {page, errors} = await open(store);
  try {
    const threw = await page.evaluate(async address => {
      document.head.remove();
      const {mount} = await import(address), host = document.querySelector('main'), Observer = MutationObserver;
      window.MutationObserver = class { constructor() { throw Error('no observer'); } };
      try { mount(host, {shadow: false}); } catch (error) { return error.message; } finally {
        window.MutationObserver = Observer;
        host.replaceChildren();
        window.start = () => { window.app = mount(host); };
      }
    }, new URL(encodeURI(SECOND) + 'index.js', store.url).href);
    expect(threw).toBe('no observer');
    const faces = () => page.evaluate(() => document.fonts.size);
    expect(await faces()).toBe(0);
    await page.evaluate(() => start());
    await draws(page.getByTestId('fixed'), 48);
    await page.evaluate(() => app.destroy());
    expect(await faces()).toBe(0);
    expect(errors).toEqual([]);
  } finally {
    await page.context().close();
    store.stop(true);
  }
}, 60_000);

test('an app from a script without an address keeps the root of the page', async () => {
  const asked = [], server = serve({'/': sites[FIRST]}, asked);
  const {page, errors, shows} = await open(server);
  try {
    await page.evaluate(async () => {
      const script = await (await fetch('/index.js')).blob();
      const address = URL.createObjectURL(new Blob([script], {type: 'text/javascript'}));
      (await import(address)).mount(document.querySelector('main'));
    });
    await shows(page.getByTestId('hero'), '255,0,0');
    expect(errors).toEqual([]);
  } finally {
    await page.context().close();
    server.stop(true);
  }
}, 60_000);
