// Real Chrome verification of:
// 1. Web <video> playback + controlled paused/muted/currentTime/events + gallery/route transitions
//    (departing/inert slides pause playback cleanly and never leak playing audio; W1 seed check).
// 2. Web app-owned native views & modules (`app.json` "modules" + `modules/web/index.js` ABI 1):
//    custom element mounting, reactive `setProps`, `load`/`message`/`press` event dispatch into
//    Contract state, clean `destroy` on unmount, and nonce-dropped post-destroy events.
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { extname, resolve } from 'node:path';
import { cdpBrowser } from '../../tools/browser/launch.mjs';
import { fixtureReady } from './support/browser.mjs';

const root = resolve(import.meta.dir, '../..');
const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.webm': 'video/webm',
  '.mp4': 'video/mp4',
  '.json': 'application/json',
};

let temp, browser, session, server, mediaSite, nativeSite, metroSite, exactBin;

const send = (method, params = {}) => browser.cdp.send(method, params, session);
const evaluate = async (expression) => {
  const result = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
  if (result.exceptionDetails) throw Error(JSON.stringify(result.exceptionDetails));
  return result.result.value;
};

async function openUrl(url, readyExpr) {
  await send('Page.navigate', { url });
  await fixtureReady({ evaluate }, url, `location.href===${JSON.stringify(url)}&&document.readyState==='complete'&&(${readyExpr})`);
}

function buildWeb(appDir, outDir) {
  const res = Bun.spawnSync(
    ['cargo', 'test', '-q', '-p', 'exact-static-web', '--lib', 'media::tests::export_site_for_browser_test', '--', '--ignored'],
    {
      cwd: root,
      env: { ...process.env, EXACT_BROWSER_APP: appDir, EXACT_BROWSER_OUT: outDir },
      stdout: 'pipe',
      stderr: 'pipe',
    },
  );
  if (res.exitCode !== 0) {
    throw Error(`exact-static-web build failed:\n${res.stdout.toString()}\n${res.stderr.toString()}`);
  }
}

beforeAll(async () => {
  temp = mkdtempSync(resolve(tmpdir(), 'exact-media-native-'));

  // --- Fixture 1: Video gallery with conditional slide transition & controlled playback ---
  const mediaApp = resolve(temp, 'media-app');
  mkdirSync(resolve(mediaApp, 'assets'), { recursive: true });
  writeFileSync(
    resolve(mediaApp, 'app.json'),
    JSON.stringify({ name: 'VideoGallery', app: { id: 'dev.exact.videogallery', name: 'VideoGallery' } }),
  );
  // Real synthetic valid media is generated in-page via MediaRecorder/Canvas or served as minimal WebM.
  // For deterministic offline headless Chrome playback without external codecs, also write an SVG poster.
  writeFileSync(
    resolve(mediaApp, 'assets/poster.svg'),
    '<svg xmlns="http://www.w3.org/2000/svg" width="160" height="90"><rect width="160" height="90" fill="#2468c0"/></svg>',
  );
  writeFileSync(
    resolve(mediaApp, 'app.contract'),
    `component App
  state slide = 0
  state paused = true
  state events = ""
  state errors = ""
  state level = 1.0
  state whole = 1.0
  state start = 0.0
  state backup = false
  action tooLoud
    level = 3.0
  action unknown
    level = 0.0
    whole = 0.0
  action nextSlide
    slide = (slide + 1) % 3
  action togglePlay
    paused = !paused
    start = start * -1.0
  action onPlay
    events = events + "play;"
  action onPause
    events = events + "pause;"
  action onErr(code: string)
    errors = errors + code + ";"
    backup = !backup
  view
    column
      row
        button press=togglePlay testId="toggle"
          text (paused ? "Play" : "Pause")
        button press=nextSlide testId="next"
          text "Next"
        button press=tooLoud testId="loud"
          text "Louder"
        button press=unknown testId="unknown"
          text "Unknown"
      text \`slide:\${slide}|paused:\${paused}|events:\${events}|errors:\${errors}\` testId="status"
      if slide == 0
        video src=(backup ? "/clip.webm?backup" : "/clip.webm") poster="assets/poster.svg" muted=true volume=(level / whole) playbackRate=(level / whole) currentTime=(start / whole) playsinline=true loop=true paused=paused play=onPlay pause=onPause error=onErr testId="v0" width=160 height=90
      if slide == 1
        box inert=true testId="inert-wrap"
          video src="/clip.webm" muted=true playsinline=true paused=false testId="v1-inert" width=160 height=90
      if slide == 2
        text "photo-slide" testId="photo"
`,
  );
  mediaSite = resolve(temp, 'media-site');
  buildWeb(mediaApp, mediaSite);

  // --- Fixture 2: App-owned native view & module (`modules/web/index.js` ABI 1) ---
  const nativeApp = resolve(temp, 'native-app');
  mkdirSync(resolve(nativeApp, 'modules/web'), { recursive: true });
  writeFileSync(
    resolve(nativeApp, 'app.json'),
    JSON.stringify({
      name: 'NativeMap',
      app: { id: 'dev.exact.nativemap', name: 'NativeMap' },
      modules: ['demo-map'],
      packages: ['local/hardware'],
    }),
  );
  writeFileSync(
    resolve(nativeApp, 'modules/web/index.js'),
    `export const abi = 1;
export const roster = { 'demo-map': {} };
const log = (globalThis.__nativeLog = []);
export function create(tag, el, propsJson, emit) {
  const props = JSON.parse(propsJson);
  log.push(['create', tag, props]);
  const label = el.appendChild(document.createElement('span'));
  label.textContent = props.city + '@' + props.level;
  const handle = { label, emit, destroyed: false };
  globalThis.__lastHandle = handle;
  emit(7, null); // load
  el.onclick = () => emit(8, 'pin:' + el.textContent); // message
  return handle;
}
export function setProps(handle, propsJson) {
  const props = JSON.parse(propsJson);
  log.push(['setProps', props]);
  handle.label.textContent = props.city + '@' + props.level;
}
export function destroy(handle) {
  handle.destroyed = true;
  log.push(['destroy']);
  // Attempt a post-destroy late event; host nonce must drop it.
  handle.emit(8, 'stale-after-destroy');
}
`,
  );
  const hardware = resolve(nativeApp, 'modules/hardware');
  mkdirSync(resolve(hardware, 'web'), { recursive: true });
  writeFileSync(
    resolve(hardware, 'web/index.mjs'),
    readFileSync(resolve(root, 'modules/packages/device/web/device.mjs')),
  );
  writeFileSync(
    resolve(hardware, 'module.contract'),
    `type DeviceInfo = {
  os: string,
  arch: string,
  logicalCpus: int,
}

module:
  async getInfo() -> DeviceInfo
`,
  );
  writeFileSync(
    resolve(nativeApp, 'app.contract'),
    `use getInfo, DeviceInfo from "local/hardware"

component App
  state platform = "Waiting"
  mutation info as shape DeviceInfo then display
  action inspect
    send info = getInfo()
  action display
    match info
      some(device)
        platform = device.os
      none
        platform = "Refused"
  state shown = true
  state zoom = 10
  state loads = 0
  state msg = ""
  action onLoad
    loads = loads + 1
  action onMsg(data: string)
    msg = data
  action zoomIn
    zoom = zoom + 1
  action toggleShown
    shown = !shown
  view
    column
      row
        button press=zoomIn testId="zoom"
          text "Zoom"
        button press=toggleShown testId="toggle"
          text "Toggle"
      text \`loads:\${loads}|msg:\${msg}|zoom:\${zoom}\` testId="state"
      button "Inspect" press=inspect testId="inspect"
      text (failed(info) ? "Refused" : platform) testId="platform"
      if shown
        demo-map city="sf" level=zoom load=onLoad message=onMsg width=240 height=120 testId="map"
`,
  );
  nativeSite = resolve(temp, 'native-site');
  buildWeb(nativeApp, nativeSite);

  // Observe the provider's layer and marker operations without fetching an SDK or tiles.
  const metro = resolve(temp, 'metro');
  metroSite = resolve(temp, 'metro-site');
  const source = resolve(root, 'modules/schema/src/local/install/maps');
  const sdk = resolve(metro, 'node_modules/maplibre-gl');
  mkdirSync(resolve(metro, 'modules/maps/web'), { recursive: true });
  mkdirSync(resolve(sdk, 'dist'), { recursive: true });
  writeFileSync(resolve(metro, 'app.json'), '{"app":{"id":"example.metro","name":"Metro"},"packages":["local/maps"]}');
  for (const [file, input] of [['app.contract', 'metro.contract'], ['modules/maps/module.contract', 'module.contract'],
    ['modules/maps/web/index.mjs', 'index.mjs']]) {
    writeFileSync(resolve(metro, file), readFileSync(resolve(source, input)));
  }
  writeFileSync(resolve(sdk, 'dist/maplibre-gl.css'), '');
  writeFileSync(resolve(sdk, 'index.js'), `
export default {
  Map: class {
    layers = []
    sources = new Map()
    constructor({container}) { this.container = container; window.metro = this }
    on(event, handler) { this[event] = handler }
    setStyle(url) {
      if (url === '/style.json') queueMicrotask(this['style.load'])
    }
    jumpTo(camera) { this.camera = camera }
    addSource(id, {data}) {
      this.sources.set(id, {geometry: data.geometry, setData(next) { this.geometry = next.geometry }})
    }
    getSource(id) { return this.sources.get(id) }
    removeSource(id) { this.sources.delete(id) }
    addLayer(layer) { this.layers.push(layer) }
    removeLayer(id) { this.layers = this.layers.filter(layer => layer.id !== id) }
    moveLayer(id) { this.layers.push(...this.layers.splice(this.layers.findIndex(l => l.id === id), 1)) }
    setPaintProperty(id, key, value) { this.layers.find(l => l.id === id).paint[key] = value }
    remove() { this.container.remove() }
  },
  Marker: class {
    constructor({element}) { this.button = element }
    getElement() { return this.button }
    getLngLat() { return {toArray: () => this.point} }
    setLngLat(point) { this.point = point; return this }
    addTo(map) { map.container.append(this.button); map.pin = this.button; return this }
    remove() { this.button.remove() }
  },
}
`);
  buildWeb(metro, metroSite);

  let webmBytes = new Uint8Array(0);
  server = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch(req) {
      const url = new URL(req.url);
      if (url.pathname === '/clip.webm') {
        return new Response(webmBytes, {
          headers: { 'Content-Type': 'video/webm', 'Accept-Ranges': 'bytes' },
        });
      }
      const prefix = ['/native/', '/changed/', '/metro/'].find(dir => url.pathname.startsWith(dir));
      const siteRoot = prefix === '/metro/' ? metroSite : prefix ? nativeSite : mediaSite;
      const rel = prefix ? url.pathname.slice(prefix.length - 1) : url.pathname;
      const clean = rel === '/' ? 'index.html' : rel.replace(/^\/+/, '');
      const full = resolve(siteRoot, clean);
      try {
        if (prefix === '/changed/' && rel.startsWith('/exact-pkg/local/hardware/')) {
          return new Response('globalThis.replaced = true;\n' + readFileSync(full, 'utf8'), {
            headers: { 'Content-Type': MIME['.mjs'] },
          });
        }
        const bytes = readFileSync(full);
        return new Response(bytes, { headers: { 'Content-Type': MIME[extname(full)] || 'application/octet-stream' } });
      } catch {
        return new Response('not found', { status: 404 });
      }
    },
  });

  browser = await cdpBrowser();
  ({ sessionId: session } = await browser.page('about:blank'));
  await send('Emulation.setDeviceMetricsOverride', { width: 800, height: 600, deviceScaleFactor: 1, mobile: false });

  // Synthesize a valid 400ms VP8 WebM clip inside headless Chrome so <video>.play() genuinely plays frames.
  const b64 = await evaluate(`(async () => {
    const c = document.createElement('canvas');
    c.width = 64; c.height = 64;
    const ctx = c.getContext('2d');
    const stream = c.captureStream(15);
    const rec = new MediaRecorder(stream, { mimeType: 'video/webm;codecs=vp8' });
    const chunks = [];
    rec.ondataavailable = e => { if (e.data.size) chunks.push(e.data); };
    const done = new Promise(r => { rec.onstop = r; });
    rec.start();
    for (let i = 0; i < 6; i++) {
      ctx.fillStyle = i % 2 ? '#e06020' : '#2468c0';
      ctx.fillRect(0, 0, 64, 64);
      await new Promise(r => setTimeout(r, 60));
    }
    rec.stop();
    await done;
    const buf = new Uint8Array(await new Blob(chunks, { type: 'video/webm' }).arrayBuffer());
    let s = '';
    for (let i = 0; i < buf.length; i++) s += String.fromCharCode(buf[i]);
    return btoa(s);
  })()`);
  webmBytes = Uint8Array.from(atob(b64), (ch) => ch.charCodeAt(0));
  expect(webmBytes.length).toBeGreaterThan(200);
}, 120000);

afterAll(async () => {
  await browser?.close();
  server?.stop();
  if (temp) rmSync(temp, { recursive: true, force: true });
});

test('web <video> dispatches playback events and releases media only when its slide unmounts', async () => {
  await openUrl(`http://127.0.0.1:${server.port}/`, `!!document.querySelector('[data-testid="v0"]')`);

  // Initially paused=true, muted=true, poster rewritten to hashed asset URL.
  const initial = await evaluate(`(() => {
    const v = document.querySelector('[data-testid="v0"]');
    return { tag: v.localName, paused: v.paused, muted: v.muted, poster: v.getAttribute('poster') };
  })()`);
  expect(initial.tag).toBe('video');
  expect(initial.paused).toBe(true);
  expect(initial.muted).toBe(true);
  expect(initial.poster).toMatch(/^\/assets\/poster\.[0-9a-f]+\.svg$/);

  // Click Play -> video starts playing and fires play event into Contract state.
  await evaluate(`document.querySelector('[data-testid="toggle"]').click();`);
  await fixtureReady(
    { evaluate },
    'video playing with buffered data',
    `(() => {
      const v = document.querySelector('[data-testid="v0"]');
      return v && !v.paused && v.readyState >= 2 && v.buffered.length > 0;
    })()`,
  );
  await fixtureReady(
    { evaluate },
    'play event recorded',
    `document.querySelector('[data-testid="status"]').textContent.includes('play;')`,
  );

  // Keep the old player reachable after its slide leaves the gallery.
  await evaluate(`window.__departedVideo = document.querySelector('[data-testid="v0"]');`);

  // The inert slide keeps its media but must stay paused despite paused=false.
  await evaluate(`document.querySelector('[data-testid="next"]').click();`);
  await fixtureReady(
    { evaluate },
    'inert slide loaded its metadata',
    `document.querySelector('[data-testid="v1-inert"]')?.readyState >= HTMLMediaElement.HAVE_METADATA`,
  );
  const slide1 = await evaluate(`({
    departedPaused: window.__departedVideo.paused,
    departedConnected: window.__departedVideo.isConnected,
    departedSource: window.__departedVideo.getAttribute('src'),
    departedBuffers: window.__departedVideo.buffered.length,
    departedEmpty: window.__departedVideo.readyState === HTMLMediaElement.HAVE_NOTHING,
    inertPaused: document.querySelector('[data-testid="v1-inert"]').paused,
  })`);
  expect(slide1.departedPaused).toBe(true);
  expect(slide1.departedConnected).toBe(false);
  expect(slide1.departedSource).toBeNull();
  expect(slide1.departedBuffers).toBe(0);
  expect(slide1.departedEmpty).toBe(true);
  expect(slide1.inertPaused).toBe(true);

  // Transition to slide 2 (still photo) -> back to slide 0 (video resumes cleanly because paused=false).
  await evaluate(`document.querySelector('[data-testid="next"]').click();`);
  await fixtureReady({ evaluate }, 'slide 2 photo', `!!document.querySelector('[data-testid="photo"]')`);
  await evaluate(`document.querySelector('[data-testid="next"]').click();`);
  await fixtureReady(
    { evaluate },
    'slide 0 resumed',
    `(() => { const v = document.querySelector('[data-testid="v0"]'); return v && !v.paused && v.readyState >= 2; })()`,
  );

  await fixtureReady({ evaluate }, 'video played on', `document.querySelector('[data-testid="v0"]').currentTime > 0`);

  // Explicit pause via Contract state pauses element and fires pause event.
  await evaluate(`document.querySelector('[data-testid="toggle"]').click();`);
  await fixtureReady(
    { evaluate },
    'video paused again',
    `document.querySelector('[data-testid="v0"]').paused && document.querySelector('[data-testid="status"]').textContent.includes('pause;')`,
  );

  // Pausing turned the start from 0 to -0, which is the same place.
  expect(await evaluate(`document.querySelector('[data-testid="v0"]').currentTime`)).toBeGreaterThan(0);

  // Each value out of range runs the error action once, also when the action changes the source:
  // the volume alone, then the volume, the rate and the time, which are not numbers.
  const press = async (ids, errors) => {
    await evaluate(`for (const id of ${JSON.stringify(ids)}) document.querySelector('[data-testid="' + id + '"]').click();`);
    expect(await evaluate(`document.querySelector('[data-testid="status"]').textContent.split('|errors:')[1]`)).toBe('invalid-value;'.repeat(errors));
  };
  await press(['loud'], 1);
  await press(['unknown'], 4);
  // A value that the next turn replaces reports nothing: only the two that are left do.
  await press(['loud', 'unknown'], 6);
  expect(await evaluate(`document.querySelector('[data-testid="v0"]').volume`)).toBe(1);
  // Nor does an element that leaves the page before its error arrives.
  await press(['loud', 'next'], 6);
}, 60000);

test('the unchanged device adapter runs as an app-owned package beside a legacy widget', async () => {
  await openUrl(
    `http://127.0.0.1:${server.port}/native/`,
    `document.querySelector('[data-testid="map"]')?.textContent === 'sf@10'`,
  );
  await evaluate(`document.querySelector('[data-testid="inspect"]').click()`);
  await fixtureReady({ evaluate }, 'device info', `document.querySelector('[data-testid="platform"]').textContent === 'web'`);
  expect(await evaluate(`performance.getEntriesByType("resource").map(r => new URL(r.name).pathname)
    .filter(path => path.includes('/exact-pkg/'))`)).toEqual([
    expect.stringMatching(/\/exact-pkg\/local\/hardware\/[0-9a-f]{64}\.mjs$/),
  ]);
}, 60000);

test('a replaced provider never executes and the legacy widget stays interactive', async () => {
  await openUrl(
    `http://127.0.0.1:${server.port}/changed/`,
    `document.querySelector('[data-testid="map"]')?.textContent === 'sf@10'`,
  );
  await evaluate(`document.querySelector('[data-testid="inspect"]').click()`);
  await fixtureReady({ evaluate }, 'changed asset refused', `document.querySelector('[data-testid="platform"]').textContent === 'Refused'`);
  expect(await evaluate(`'replaced' in globalThis`)).toBe(false);
  await evaluate(`document.querySelector('[data-testid="zoom"]').click()`);
  await fixtureReady({ evaluate }, 'legacy after refusal', `document.querySelector('[data-testid="map"]').textContent === 'sf@11'`);
}, 60000);

test('web app-owned native view mounts, updates props, emits events, destroys cleanly, and drops stale events', async () => {
  await openUrl(
    `http://127.0.0.1:${server.port}/native/`,
    `document.querySelector('[data-testid="map"]')?.textContent === 'sf@10'`,
  );

  // Initial load event delivered into Contract state.
  await fixtureReady(
    { evaluate },
    'native load delivered',
    `document.querySelector('[data-testid="state"]').textContent === 'loads:1|msg:|zoom:10'`,
  );
  const tag = await evaluate(`document.querySelector('[data-testid="map"]').localName`);
  expect(tag).toBe('demo-map');

  // Reactive prop update triggers setProps without recreating instance.
  await evaluate(`document.querySelector('[data-testid="zoom"]').click();`);
  await fixtureReady(
    { evaluate },
    'native setProps applied',
    `document.querySelector('[data-testid="map"]').textContent === 'sf@11'`,
  );

  // Click custom element -> emits message event into Contract state.
  await evaluate(`document.querySelector('[data-testid="map"]').click();`);
  await fixtureReady(
    { evaluate },
    'native message delivered',
    `document.querySelector('[data-testid="state"]').textContent === 'loads:1|msg:pin:sf@11|zoom:11'`,
  );

  // Unmount via conditional region -> calls destroy() once and drops post-destroy late event!
  await evaluate(`document.querySelector('[data-testid="toggle"]').click();`);
  await fixtureReady({ evaluate }, 'native unmounted', `!document.querySelector('[data-testid="map"]')`);
  await new Promise((r) => setTimeout(r, 80));

  const afterUnmount = await evaluate(`({
    state: document.querySelector('[data-testid="state"]').textContent,
    log: globalThis.__nativeLog,
    destroyed: globalThis.__lastHandle?.destroyed,
  })`);
  expect(afterUnmount.destroyed).toBe(true);
  expect(afterUnmount.state).toBe('loads:1|msg:pin:sf@11|zoom:11');
  expect(afterUnmount.log.map((e) => e[0])).toEqual(['create', 'setProps', 'destroy']);
}, 60000);

test('metro overlays update beneath a retained price button', async () => {
  await openUrl(`http://127.0.0.1:${server.port}/metro/`, 'window.metro?.layers.length === 3');
  expect(await evaluate('metro.camera')).toEqual({center: [20, 10], zoom: 13});
  expect(await evaluate('metro.layers.map(layer => layer.paint)')).toEqual([
    {'fill-color': '#64b5f6'}, {'line-color': '#164985', 'line-width': 2},
    {'line-color': '#d42e12', 'line-width': 6},
  ]);
  expect(await evaluate('[...metro.sources.values()].map(s => s.geometry)')).toEqual([
    {type: 'Polygon', coordinates: [[[19.99,10],[20,10.01],[20.01,10],[19.99,10]]]},
    {type: 'LineString', coordinates: [[19.99,10],[20,10],[20.01,10]]},
  ]);
  await evaluate(`window.price = metro.pin; price.focus(); window.area = metro.layers[0];
    window.panned = metro.camera = {center: [21, 11], zoom: 14};
    document.querySelector('button').click()`);
  await fixtureReady({ evaluate }, 'route hidden', 'metro.layers.length === 2 && metro.sources.size === 1');
  expect(await evaluate('price.getRootNode().activeElement === price')).toBe(true);
  expect(await evaluate('metro.camera === panned && metro.pin === price && metro.layers[0] === area')).toBe(true);
  await evaluate("document.querySelector('button').click()");
  await fixtureReady({ evaluate }, 'route restored', 'metro.layers.length === 3 && metro.sources.size === 2');
  expect(await evaluate('price.getRootNode().activeElement === price')).toBe(true);
  expect(await evaluate('metro.camera === panned && metro.pin === price && metro.layers[0] === area')).toBe(true);
  expect(await evaluate('metro.getSource(metro.layers[2].source).geometry.type')).toBe('LineString');
  expect(await evaluate('price.getAttribute("aria-label")')).toBe('$249');
  await evaluate('price.click()');
  await fixtureReady({ evaluate }, 'price selected', "document.body.innerText.includes('flat')");
}, 60000);

test('metro overlays change in place and the view retires its price button', async () => {
  await openUrl(`http://127.0.0.1:${server.port}/metro/?edit`, 'window.metro?.layers.length === 3');
  const result = await evaluate(`(async () => {
    const asset = performance.getEntriesByType('resource').find(r => r.name.includes('/exact-pkg/local/maps/'));
    const View = (await import(asset.name)).roster['map-view'].view;
    const center = {latitude: 10, longitude: 20};
    const east = {...center, longitude: 21};
    const north = {...center, latitude: 11};
    const line = {id: 'metro', coordinates: [center, east], color: '#000000', width: 2, zIndex: 1};
    const props = {styleUrl: '/style.json', center, zoomLevel: 13, polylines: [line],
      polygons: [{...line, coordinates: [center, east, north], fillColor: '#ffffff', zIndex: 0}],
      markers: [{id: 'flat', coordinate: center, label: '$249'}]};
    const emitted = [];
    const view = new View({element: document.body, props, events: {emit: (...args) => emitted.push(args)}});
    await Promise.resolve();
    const {map} = view;
    const {layers: [fill, stroke, route], pin} = map;
    const source = map.getSource(route.source);
    pin.focus();
    const camera = map.camera;
    view.setProps({...props, zoomLevel: 14, markers: [], polylines: [{...line, coordinates: [center]}]});
    const rejected = emitted.shift();
    const unchanged = map.camera === camera && map.layers[2] === route && pin.getRootNode().activeElement === pin;
    view.setProps({...props, polylines: [{...line, coordinates: [north, east], color: '#ff0000', width: 5, zIndex: -1}]});
    const retained = map.getSource(route.source) === source && map.layers[0] === route
      && map.layers[1] === fill && map.layers[2] === stroke && pin.getRootNode().activeElement === pin;
    for (const styleUrl of ['/bad.json', '/missing.json']) {
      view.setProps({...props, styleUrl});
      map.error();
      map.error();
    }
    view.destroy();
    pin.click();
    return {rejected, unchanged, retained, points: source.geometry.coordinates, paint: route.paint,
      emitted: emitted.map(([name]) => name),
      released: pin.onclick === null && !pin.isConnected && view.markers.size === 0};
  })()`);
  expect(result.rejected).toEqual(['unavailable', 'Give MapPolyline two distinct points']);
  expect(result.unchanged).toBe(true);
  expect(result.points).toEqual([[20, 11], [21, 10]]);
  expect(result.paint).toEqual({'line-color': '#ff0000', 'line-width': 5});
  expect(result.retained).toBe(true);
  expect(result.emitted).toEqual(['unavailable', 'unavailable']);
  expect(result.released).toBe(true);
}, 60000);
