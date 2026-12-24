// Real Chrome verification of:
// 1. Web <video> playback + controlled paused/muted/currentTime/events + gallery/route transitions
//    (departing/inert slides pause playback cleanly and never leak playing audio; W1 seed check).
// 2. Web app-owned native views & modules (`app.json` "modules" + `modules/web/index.js` ABI 1):
//    custom element mounting, reactive `setProps`, `load`/`message`/`press` event dispatch into
//    Contract state, clean `destroy` on unmount, and nonce-dropped post-destroy events.
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, resolve } from 'node:path';
import { cdpBrowser } from '../../tools/browser/launch.mjs';
import { staticPublication } from '../serve/static-publication.mjs';
import { fixtureReady, webPublisher } from './support/browser.mjs';

const root = resolve(import.meta.dir, '../..');
let temp, browser, session, server;

const send = (method, params = {}) => browser.cdp.send(method, params, session);
const evaluate = async (expression, userGesture = false) => {
  const result = await send('Runtime.evaluate', { expression, userGesture, returnByValue: true, awaitPromise: true });
  if (result.exceptionDetails) throw Error(JSON.stringify(result.exceptionDetails));
  return result.result.value;
};
const until = (name, check) => fixtureReady({ evaluate }, name, check);

async function pressCenter(element) {
  const point = await evaluate(`(() => {
    const box = (${element}).getBoundingClientRect();
    return { x: box.x + box.width/2, y: box.y + box.height/2 };
  })()`);
  for (const type of ['mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', { type, ...point, button: 'left', clickCount: 1 });
  }
}

async function openUrl(path, readyExpr) {
  const url = new URL(path, server.url).href;
  await send('Page.navigate', { url });
  await until(url, `location.href===${JSON.stringify(url)}&&document.readyState==='complete'&&(${readyExpr})`);
}

// Serve the same files and build receipt as a published app.
function publish(cli, name, manifest, files, flags = []) {
  const app = resolve(temp, name), out = app + '-site';
  for (const [path, bytes] of Object.entries({ 'app.json': JSON.stringify(manifest), ...files })) {
    const file = resolve(app, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, bytes);
  }
  const result = Bun.spawnSync([cli, '--static-web', 'build', app, '--out', out, '--json', ...flags], {
    cwd: root, stdout: 'pipe', stderr: 'pipe',
  });
  if (!result.success) throw Error(result.stdout.toString() + result.stderr.toString());
  writeFileSync(out + '.json', result.stdout);
  return staticPublication(out);
}

beforeAll(async () => {
  temp = mkdtempSync(resolve(tmpdir(), 'exact-media-native-'));
  const site = publish.bind(null, webPublisher(process.env.EXACT_WEB_PUBLISHER));
  const source = name => readFileSync(resolve(root, name));
  const video = { name: 'VideoGallery', app: { id: 'dev.exact.videogallery', name: 'VideoGallery' } };
  const gallery = site('gallery', video, {
    'assets/poster.svg': '<svg xmlns="http://www.w3.org/2000/svg" width="160" height="90"><rect width="160" height="90" fill="#2468c0"/></svg>',
    'app.contract': `component App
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
  });
  const player = { 'app.contract': `type Page = { pictureInPictureEnabled: bool }
component App:
  resource page = exactPage() as shape Page
  state log = ""
  state shown = true
  action start:
    requestPictureInPicture("clip")
  action stop:
    exitPictureInPicture()
  action replaceClip:
    shown = false
    requestPictureInPicture("other")
  action cyclePip:
    requestPictureInPicture("clip")
    exitPictureInPicture()
    requestPictureInPicture("other")
  action toggle:
    shown = !shown
  action entered:
    log = log + "in "
  action left:
    log = log + "out "
  action refused(reason: string):
    log = log + reason + " "
  view:
    column:
      if shown:
        video "/clip.webm" id="clip" width=160 height=90 muted=true playsinline=true controls=true loop=true paused=false enterpictureinpicture=entered leavepictureinpicture=left pictureinpictureerror=refused
      video "/clip.webm" id="other" width=160 height=90 disablepictureinpicture=true pictureinpictureerror=refused
      text \`\${page.pictureInPictureEnabled}\` id="enabled"
      text log id="log"
      button "Start" press=start id="start"
      button "Stop" press=stop id="stop"
      button "Next" press=replaceClip id="next"
      button "Switch" press=cyclePip id="switch"
      button "Toggle" press=toggle id="toggle"
` };
  const routed = site('routes', video, { 'app.contract': `routes nav:
  home "/" render=build
  other "/other" render=build
  notfound render=build

component App:
  state shown = true
  state log = ""
  action start:
    requestPictureInPicture("clip")
  action refused(reason: string):
    log = log + reason + " "
  action next:
    nav = go(nav, "/other")
  action remove:
    shown = false
  action left:
    log = log + "out "
  view:
    column:
      if top(nav).name == "home":
        if shown:
          video "/clip.webm" id="clip" leavepictureinpicture=left pictureinpictureerror=refused
        button "Start" press=start id="start"
        button "Remove" press=remove id="remove"
        button "Next" press=next id="next"
      text log id="log"
` });

  const native = site('native', {
    name: 'NativeMap', app: { id: 'dev.exact.nativemap', name: 'NativeMap' },
    modules: ['demo-map'], packages: ['local/hardware'],
  }, {
    'modules/web/index.js': `export const abi = 1;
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
    'modules/hardware/web/index.mjs': source('modules/packages/device/web/device.mjs'),
    'modules/hardware/module.contract': `type DeviceInfo = {
  os: string,
  arch: string,
  logicalCpus: int,
}

module:
  async getInfo() -> DeviceInfo
`,
    'app.contract': `use getInfo, DeviceInfo from "local/hardware"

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
  });

  const map = name => source('modules/schema/src/local/install/maps/' + name);
  const metro = site('metro', { app: { id: 'example.metro', name: 'Metro' }, packages: ['local/maps'] }, {
    'app.contract': map('metro.contract'),
    'modules/maps/module.contract': map('module.contract'),
    'modules/maps/web/index.mjs': map('index.mjs'),
    'node_modules/maplibre-gl/dist/maplibre-gl.css': `
      .maplibregl-ctrl-attrib { font: 12px/20px sans-serif; }
      button {
        position:absolute; transform:translate(-50%,-50%);
        top:calc(50% - (var(--lat) - var(--center-lat)) * var(--scale));
        left:calc(50% + (var(--lng) - var(--center)) * var(--scale));
      }`,
    // Observe layer and marker operations without fetching an SDK or tiles.
    'node_modules/maplibre-gl/index.js': `
export default {
  Map: class {
    layers = []
    sources = new Map()
    constructor({container}) {
      this.container = container
      window.metro = this
      container.style.position = 'relative'
      container.tabIndex = 0
      this.corners = ['left', 'right'].map(side => {
        const corner = document.createElement('div')
        corner.className = 'maplibregl-ctrl-bottom-' + side
        corner.style.position = 'absolute'
        container.append(corner)
        return corner
      })
    }
    getCanvas() { return this.container }
    getContainer() { return this.container }
    get pin() { return this.container.querySelector('[aria-label="$249"]') }
    on(event, handler) { this[event] = handler }
    setStyle(url) {
      if (url === '/style.json') queueMicrotask(this['style.load'])
    }
    jumpTo({padding, ...camera}) {
      if (padding) this.padding = padding.bottom
      if (Object.keys(camera).length) {
        this.camera = {...this.camera, ...camera}
        this.container.style.setProperty('--center', this.camera.center[0])
        this.container.style.setProperty('--center-lat', this.camera.center[1])
        this.container.style.setProperty('--scale', 512 * 2 ** this.camera.zoom / 360 + 'px')
      }
    }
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
    constructor({element, offset}) { this.button = element; this.setOffset(offset ?? [0, 0]) }
    setOffset([x, y]) { this.button.style.translate = x + 'px ' + y + 'px'; return this }
    setLngLat([lng, lat]) {
      this.button.style.setProperty('--lng', lng)
      this.button.style.setProperty('--lat', lat)
      return this
    }
    addTo(map) { map.container.append(this.button); return this }
    remove() { this.button.remove() }
  },
}
`,
  });

  const mounts = new Map([
    ['/pip/embed/', site('embedded', video, player, ['--embed'])],
    ['/pip/', site('player', video, player)],
    ['/native/', native], ['/changed/', native], ['/metro/', metro],
  ]);
  let webmBytes = new Uint8Array();
  server = Bun.serve({
    hostname: '127.0.0.1', port: 0,
    async fetch(req) {
      const { pathname, search } = new URL(req.url);
      if (pathname === '/clip.webm') {
        return new Response(webmBytes, { headers: { 'Content-Type': 'video/webm', 'Accept-Ranges': 'bytes' } });
      }
      const prefix = [...mounts.keys()].find(dir => pathname.startsWith(dir));
      const page = mounts.get(prefix) ?? (search === '?gallery' || pathname.startsWith('/assets/') ? gallery : routed);
      const path = prefix ? pathname.slice(prefix.length - 1) : pathname;
      const { found, status, redirect } = await page(path + search);
      if (redirect) return Response.redirect(new URL(redirect, req.url), status);
      if (!found) return new Response('not found', { status });
      const body = prefix === '/changed/' && path.startsWith('/exact-pkg/local/hardware/')
        ? 'globalThis.replaced = true;\n' + found.body : found.body;
      return new Response(body, { status, headers: { 'Content-Type': Bun.file(found.route).type } });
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
  await openUrl('/?gallery', `!!document.querySelector('[data-testid="v0"]')`);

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
  await until('video playing with buffered data',
    `(() => {
      const v = document.querySelector('[data-testid="v0"]');
      return v && !v.paused && v.readyState >= 2 && v.buffered.length > 0;
    })()`,
  );
  await until('play event recorded',
    `document.querySelector('[data-testid="status"]').textContent.includes('play;')`,
  );

  // Keep the old player reachable after its slide leaves the gallery.
  await evaluate(`window.__departedVideo = document.querySelector('[data-testid="v0"]');`);

  // The inert slide keeps its media but must stay paused despite paused=false.
  await evaluate(`document.querySelector('[data-testid="next"]').click();`);
  await until('inert slide loaded its metadata',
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
  await until('slide 2 photo', `!!document.querySelector('[data-testid="photo"]')`);
  await evaluate(`document.querySelector('[data-testid="next"]').click();`);
  await until('slide 0 resumed',
    `(() => { const v = document.querySelector('[data-testid="v0"]'); return v && !v.paused && v.readyState >= 2; })()`,
  );

  await until('video played on', `document.querySelector('[data-testid="v0"]').currentTime > 0`);

  // Explicit pause via Contract state pauses element and fires pause event.
  await evaluate(`document.querySelector('[data-testid="toggle"]').click();`);
  await until('video paused again',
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

async function enterFromBrowser() {
  await evaluate('document.getElementById("clip").requestPictureInPicture().then(() => true)', true);
}

test('video picture in picture follows browser entry, exit, refusal and removal', async () => {
  await openUrl('/pip/',
    'document.getElementById("enabled")?.textContent==="true" && document.getElementById("clip")?.readyState>=HTMLMediaElement.HAVE_METADATA');
  const log = 'document.getElementById("log").textContent';
  const recorded = text => fixtureReady({ evaluate }, text, `${log}===${JSON.stringify(text)}`);
  const press = id => pressCenter(`document.getElementById(${JSON.stringify(id)})`);

  await evaluate('document.getElementById("start").click()');
  await recorded('NotAllowedError ');
  await press('start');
  await recorded('NotAllowedError in ');
  expect(await evaluate('document.pictureInPictureElement?.id')).toBe('clip');
  await evaluate(`Object.defineProperty(document, 'visibilityState', {value:'hidden', configurable:true});
    document.dispatchEvent(new Event('visibilitychange'))`);
  expect(await evaluate('document.pictureInPictureElement.paused')).toBe(false);
  await press('stop');
  await recorded('NotAllowedError in out ');
  expect(await evaluate('document.getElementById("clip").paused')).toBe(true);
  await evaluate("delete document.visibilityState; document.dispatchEvent(new Event('visibilitychange'))");

  // A later refusal must not cancel the exit queued behind the first request.
  await press('switch');
  const history = 'NotAllowedError in out in out InvalidStateError ';
  await recorded(history);
  expect(await evaluate('document.pictureInPictureElement')).toBeNull();

  // Enter outside the app command, as the browser's own controls do.
  await enterFromBrowser();
  await recorded(history + 'in ');
  await press('toggle');
  await recorded(history + 'in out ');
  expect(await evaluate('document.pictureInPictureElement')).toBeNull();
}, 30000);

test('removing a floating video finishes its exit before unloading or starting the next video', async () => {
  await openUrl('/pip/?replace',
    'document.getElementById("clip")?.readyState>=1 && document.getElementById("other")?.readyState>=1');
  await enterFromBrowser();
  const result = await evaluate(`(async () => {
    const clip = document.getElementById('clip'), order = [];
    const exit = document.exitPictureInPicture.bind(document);
    let release, started;
    const held = new Promise(resolve => { release = resolve; });
    const requested = new Promise(resolve => { started = resolve; });
    document.exitPictureInPicture = async () => {
      await Promise.all([exit(), held]);
      order.push('exited');
    };
    const load = clip.load.bind(clip);
    clip.load = () => { order.push('unload'); load(); };
    const other = document.getElementById('other');
    other.disablePictureInPicture = false;
    const start = other.requestPictureInPicture.bind(other);
    other.requestPictureInPicture = () => { order.push('request'); started(); return start(); };
    document.getElementById('next').click();
    order.push(clip.getAttribute('src'));
    release();
    await requested;
    return order;
  })()`, true);
  expect(result).toEqual(['/clip.webm', 'exited', 'unload', 'request']);
  await until('second video floating', 'document.pictureInPictureElement?.id==="other"');
  expect(await evaluate('document.getElementById("log").textContent')).toBe('in out ');
  await evaluate('document.exitPictureInPicture()');
});

test('a removed player keeps its request queued behind another video’s exit', async () => {
  await openUrl('/pip/?queued', 'document.getElementById("other")?.readyState>=1');
  const order = await evaluate(`(async () => {
    const other = document.getElementById('other');
    other.disablePictureInPicture = false;
    await other.requestPictureInPicture();
    const clip = document.getElementById('clip'), order = [];
    other.addEventListener('leavepictureinpicture', () => order.push('left'));
    clip.requestPictureInPicture = async () => {
      order.push(clip.getAttribute('src'));
      throw new DOMException('Denied', 'NotAllowedError');
    };
    const unloaded = new Promise(resolve => {
      const load = clip.load.bind(clip);
      clip.load = () => { order.push('unload'); load(); resolve(); };
    });
    document.getElementById('stop').click();
    document.getElementById('start').click();
    document.getElementById('toggle').click();
    await unloaded;
    return [...order, document.getElementById('log').textContent];
  })()`, true);
  expect(order).toEqual(['left', '/clip.webm', 'unload', 'NotAllowedError ']);
});

test('a shadow embed exits a detached picture before releasing its source', async () => {
  await openUrl('/pip/?shadow', 'true');
  await evaluate(`(async () => {
    const { mount } = await import('/pip/embed/index.js');
    const host = document.body.appendChild(document.createElement('div'));
    mount(host);
    window.embed = host.shadowRoot;
  })()`);
  await until('shadow video', "embed.getElementById('clip')?.readyState>=1");
  expect(await evaluate(`(async () => {
    const clip = embed.getElementById('clip'), order = [];
    const exit = document.exitPictureInPicture.bind(document);
    document.exitPictureInPicture = async () => {
      order.push(clip.isConnected, clip.getAttribute('src'));
      await exit();
      order.push('exited');
    };
    const unloaded = new Promise(resolve => {
      const load = clip.load.bind(clip);
      clip.load = () => { order.push('unload'); load(); resolve(); };
    });
    embed.getElementById('start').click();
    embed.getElementById('toggle').click();
    await unloaded;
    return [...order, !!document.pictureInPictureElement, embed.getElementById('log').textContent];
  })()`, true)).toEqual([false, '/clip.webm', 'exited', 'unload', false, 'in out ']);
});

for (const enters of [true, false]) {
  test(`after a resolved request, removal handles ${enters ? 'entry in the next task' : 'no entry'}`, async () => {
    await openUrl(`/pip/?enter=${enters}`, 'document.getElementById("clip")?.readyState>=1');
    const result = await evaluate(`(async () => {
      const clip = document.getElementById('clip'), order = [];
      clip.requestPictureInPicture = async () => {
        if (${enters}) setTimeout(() => {
          Object.defineProperty(document, 'pictureInPictureElement', {value:clip, configurable:true});
          clip.dispatchEvent(new Event('enterpictureinpicture'));
        }, 0);
      };
      document.exitPictureInPicture = async () => {
        order.push(clip.getAttribute('src'));
        delete document.pictureInPictureElement;
      };
      const other = document.getElementById('other');
      const refused = new Promise(resolve => other.addEventListener('pictureinpictureerror', resolve));
      document.getElementById('start').click();
      document.getElementById('next').click();
      await refused;
      return [order, clip.isConnected, clip.getAttribute('src'), document.getElementById('log').textContent];
    })()`);
    expect(result).toEqual([enters ? ['/clip.webm'] : [], false, null, 'InvalidStateError ']);
  });
}

test('the first turn on a route can remove a floating video and report one leave', async () => {
  await openUrl('/', 'document.getElementById("clip")?.readyState>=1');
  await enterFromBrowser();
  expect(await evaluate(`(async () => {
    const clip = document.getElementById('clip');
    const left = new Promise(resolve => clip.addEventListener('leavepictureinpicture', resolve));
    document.getElementById('remove').click();
    await left;
    return [clip.isConnected, document.getElementById('log').textContent];
  })()`)).toEqual([false, 'out ']);
});

test('a route that lost its player receives neither a late failure nor the browser leave', async () => {
  await openUrl('/', 'document.getElementById("clip")?.readyState>=1');
  await enterFromBrowser();
  expect(await evaluate(`(async () => {
    const clip = document.getElementById('clip');
    const left = new Promise(resolve => clip.addEventListener('leavepictureinpicture', resolve));
    let reject;
    clip.requestPictureInPicture = () => new Promise((_, no) => { reject = no; });
    document.getElementById('start').click();
    document.getElementById('next').click();
    reject(new DOMException('Denied', 'NotAllowedError'));
    await left;
    return [location.pathname, clip.isConnected, document.getElementById('log').textContent];
  })()`)).toEqual(['/other', false, '']);
});

test('a missing exit API and nameless rejections deliver string error names', async () => {
  await openUrl('/pip/?errors', 'document.getElementById("clip")?.readyState>=1');
  await enterFromBrowser();
  const log = await evaluate(`(async () => {
    const clip = document.getElementById('clip');
    document.exitPictureInPicture = undefined;
    document.getElementById('stop').click();
    delete document.exitPictureInPicture;
    await document.exitPictureInPicture();
    for (const error of ['denied', {name: 7}, null]) {
      const refused = new Promise(resolve => clip.addEventListener('pictureinpictureerror', resolve, { once: true }));
      clip.requestPictureInPicture = async () => { throw error; };
      document.getElementById('start').click();
      await refused;
    }
    return document.getElementById('log').textContent;
  })()`);
  expect(log).toBe('in NotSupportedError out UnknownError UnknownError UnknownError ');
});

test('removing a video during a rejected exit reports the failure once', async () => {
  await openUrl('/pip/?exit', 'document.getElementById("clip")?.readyState>=1');
  await enterFromBrowser();
  expect(await evaluate(`(async () => {
    const clip = document.getElementById('clip');
    let attempts = 0;
    document.exitPictureInPicture = async () => {
      attempts++;
      throw new DOMException('Denied', 'NotAllowedError');
    };
    const unloaded = new Promise(resolve => {
      const load = clip.load.bind(clip);
      clip.load = () => { load(); resolve(); };
    });
    document.getElementById('stop').click();
    document.getElementById('toggle').click();
    await unloaded;
    delete document.exitPictureInPicture;
    if (document.pictureInPictureElement) await document.exitPictureInPicture();
    return [attempts, document.getElementById('log').textContent];
  })()`)).toEqual([1, 'in NotAllowedError out ']);
});

test('missing and inert targets are skipped and a rejected start reaches the removed player once', async () => {
  await openUrl('/pip/?pending', 'document.getElementById("clip")?.readyState>=1');
  expect(await evaluate(`(async () => {
    const click = id => document.getElementById(id).click();
    const clip = document.getElementById('clip');
    let reject, requests = 0;
    clip.requestPictureInPicture = () => new Promise((_, no) => { requests++; reject = no; });
    clip.inert = true;
    click('start');
    clip.inert = false;
    clip.setAttribute('aria-hidden', 'true');
    click('start');
    clip.removeAttribute('aria-hidden');
    click('start');
    click('toggle');
    click('start');
    click('toggle');
    reject(new DOMException('Denied', 'NotAllowedError'));
    await Promise.resolve();
    return [requests, document.getElementById('log').textContent];
  })()`)).toEqual([1, 'NotAllowedError ']);
});

test('a browser without picture in picture reports false and one error', async () => {
  await send('Page.enable');
  const { identifier } = await send('Page.addScriptToEvaluateOnNewDocument', {
    source: 'Object.defineProperty(document,"pictureInPictureEnabled",{value:false})',
  });
  try {
    await openUrl('/pip/?disabled', 'document.getElementById("clip")?.readyState>=HTMLMediaElement.HAVE_METADATA');
    expect(await evaluate('document.getElementById("enabled").textContent')).toBe('false');
    await evaluate('document.getElementById("start").click()');
    await until('PiP refusal', 'document.getElementById("log").textContent==="NotSupportedError "');
    expect(await evaluate('document.pictureInPictureElement')).toBeNull();
  } finally {
    await send('Page.removeScriptToEvaluateOnNewDocument', { identifier });
    await send('Page.disable');
  }
});

test('the unchanged device adapter runs as an app-owned package beside a legacy widget', async () => {
  await openUrl(
    '/native/',
    `document.querySelector('[data-testid="map"]')?.textContent === 'sf@10'`,
  );
  await evaluate(`document.querySelector('[data-testid="inspect"]').click()`);
  await until('device info', `document.querySelector('[data-testid="platform"]').textContent === 'web'`);
  expect(await evaluate(`performance.getEntriesByType("resource").map(r => new URL(r.name).pathname)
    .filter(path => path.includes('/exact-pkg/'))`)).toEqual([
    expect.stringMatching(/\/exact-pkg\/local\/hardware\/[0-9a-f]{64}\.mjs$/),
  ]);
}, 60000);

test('a replaced provider never executes and the legacy widget stays interactive', async () => {
  await openUrl(
    '/changed/',
    `document.querySelector('[data-testid="map"]')?.textContent === 'sf@10'`,
  );
  await evaluate(`document.querySelector('[data-testid="inspect"]').click()`);
  await until('changed asset refused', `document.querySelector('[data-testid="platform"]').textContent === 'Refused'`);
  expect(await evaluate(`'replaced' in globalThis`)).toBe(false);
  await evaluate(`document.querySelector('[data-testid="zoom"]').click()`);
  await until('legacy after refusal', `document.querySelector('[data-testid="map"]').textContent === 'sf@11'`);
}, 60000);

test('web app-owned native view mounts, updates props, emits events, destroys cleanly, and drops stale events', async () => {
  await openUrl(
    '/native/',
    `document.querySelector('[data-testid="map"]')?.textContent === 'sf@10'`,
  );

  // Initial load event delivered into Contract state.
  await until('native load delivered',
    `document.querySelector('[data-testid="state"]').textContent === 'loads:1|msg:|zoom:10'`,
  );
  const tag = await evaluate(`document.querySelector('[data-testid="map"]').localName`);
  expect(tag).toBe('demo-map');

  // Reactive prop update triggers setProps without recreating instance.
  await evaluate(`document.querySelector('[data-testid="zoom"]').click();`);
  await until('native setProps applied',
    `document.querySelector('[data-testid="map"]').textContent === 'sf@11'`,
  );

  // Click custom element -> emits message event into Contract state.
  await evaluate(`document.querySelector('[data-testid="map"]').click();`);
  await until('native message delivered',
    `document.querySelector('[data-testid="state"]').textContent === 'loads:1|msg:pin:sf@11|zoom:11'`,
  );

  // Unmount via conditional region -> calls destroy() once and drops post-destroy late event!
  await evaluate(`document.querySelector('[data-testid="toggle"]').click();`);
  await until('native unmounted', `!document.querySelector('[data-testid="map"]')`);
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
  await openUrl('/metro/', 'window.metro?.layers.length === 3');
  expect(await evaluate('metro.camera')).toEqual({center: [20, 10], zoom: 13});
  expect(await evaluate('metro.layers.map(layer => layer.paint)')).toEqual([
    {'fill-color': '#2db6c733'}, {'line-color': '#217e92', 'line-width': 2},
    {'line-color': '#c05022', 'line-width': 5},
  ]);
  expect(await evaluate('[...metro.sources.values()].map(s => s.geometry)')).toEqual([
    {type: 'Polygon', coordinates: [[[19.994,9.996],[19.994,10.006],[20.003,10.006],[20.006,9.996],[19.994,9.996]]]},
    {type: 'LineString', coordinates: [[19.993,9.99],[20.0002,10.001],[20.0002,10.014]]},
  ]);
  await evaluate(`window.price = metro.pin; price.focus(); window.area = metro.layers[0];
    metro.jumpTo({center: [20.0002, 10], zoom: 14}); window.panned = metro.camera`);
  for (const [layers, sources] of [[2, 1], [3, 2]]) {
    await evaluate('document.querySelector("[data-testid=route]").click()');
    await until(layers + ' metro layers',
      `metro.layers.length === ${layers} && metro.sources.size === ${sources}`);
    expect(await evaluate('price.getRootNode().activeElement === price')).toBe(true);
    expect(await evaluate('metro.camera === panned && metro.pin === price && metro.layers[0] === area')).toBe(true);
  }
  expect(await evaluate('metro.getSource(metro.layers[2].source).geometry.type')).toBe('LineString');
  expect(await evaluate('price.getAttribute("aria-label")')).toBe('$249');
  const card = 'document.querySelector("[data-testid=place]")?.textContent';
  const listsStation = async () => (await send('Accessibility.getFullAXTree')).nodes.some(node =>
    !node.ignored && node.role?.value === 'button' && node.name?.value === 'Central Station');
  await pressCenter('price');
  await until('card open', card);
  expect(await evaluate(card)).toBe('Elm Street flat');
  expect(await listsStation()).toBe(false);

  const outsidePin = async id => {
    const button = 'document.querySelector("[data-testid=' + id + ']")';
    await evaluate(button + '.scrollIntoView({block:"nearest"})');
    await pressCenter(button);
  };
  await evaluate(`window.station = price.getRootNode().querySelector('[aria-label="Central Station"]')`);
  await outsidePin('zoom');
  await until('station above price',
    'station.getBoundingClientRect().bottom <= price.getBoundingClientRect().top');
  expect(await listsStation()).toBe(true);
  await pressCenter('station');
  await until('station selected', card + ' === "West entrance"');
  expect(await evaluate('station.getRootNode().activeElement === station')).toBe(true);
  // Zooming out on the map hides the focused station.
  await evaluate('metro.jumpTo({zoom: 13})');
  await until('focus back on map', 'station.getRootNode().activeElement === metro.getCanvas()');
  expect(await listsStation()).toBe(false);
  await pressCenter('price');
  await until('flat selected again', card + ' === "Elm Street flat"');
  await outsidePin('station-details');
  await until('station selected below map', card + ' === "West entrance"');
}, 60000);

test('the station gives way when the price button grows to its edge', async () => {
  await openUrl('/metro/?prices', 'window.metro?.pin');
  const { measures, ...hits } = await evaluate(`(async () => {
    const price = metro.pin, root = price.getRootNode();
    const station = root.querySelector('[aria-label="Central Station"]');
    const paint = () => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
    const tappable = () => {
      const { x, y, width, height } = station.getBoundingClientRect();
      return root.elementFromPoint(x + width / 2, y + height / 2) === station;
    };
    const style = document.createElement('style');
    style.textContent = 'button[aria-label="$249"] { box-sizing: content-box; height: 44px; }';
    root.append(style);
    await paint();
    const atSamePoint = tappable();

    let measures = 0;
    const box = price.getBoundingClientRect.bind(price);
    price.getBoundingClientRect = () => { measures++; return box(); };
    // Each move can notify an observer before the browser gets to paint.
    for (let y = 1; y <= 60; y++) {
      station.style.translate = '0px -' + y + 'px';
      await Promise.resolve();
    }
    await paint();
    const apart = tappable();
    delete price.getBoundingClientRect;

    style.sheet.cssRules[0].style.borderBlockWidth = '44px';
    await paint();
    const withWideBorder = tappable();
    style.remove();
    await paint();
    return { measures, atSamePoint, apart, withWideBorder, restored: tappable() };
  })()`);
  expect(hits).toEqual({ atSamePoint: false, apart: true, withWideBorder: false, restored: true });
  expect(measures).toBeLessThanOrEqual(2);
}, 60000);

test('the price card lifts both control corners and pads only the part of the safe area inside the map', async () => {
  await openUrl('/metro/?card', 'window.metro?.pin');
  await evaluate(`const host = metro.container.getRootNode().host;
    const credit = document.createElement('div');
    credit.className = 'maplibregl-ctrl-attrib';
    credit.innerHTML = '<span>Station</span><br><span>Map</span>';
    metro.corners[1].append(credit);
    const spacer = document.createElement('div');
    host.before(spacer);
    host.style.cssText = 'position:fixed;bottom:0;width:400px;height:300px';
    window.clearance = () => [metro.padding ?? 0, ...metro.corners.map(c =>
      host.getBoundingClientRect().bottom - c.getBoundingClientRect().bottom)];
    metro.jumpTo({center: [20.0002, 10], zoom: 14});
    metro.pin.click()`);
  const check = async px => {
    await until('map clearance ' + px, `clearance().every(v => v === ${px})`);
    expect(await evaluate('metro.camera')).toEqual({center: [20.0002, 10], zoom: 14});
  };
  const resize = (height, deviceScaleFactor = 1) => send('Emulation.setDeviceMetricsOverride',
    {width: 800, height, deviceScaleFactor, mobile: false});
  try {
    expect(await evaluate('credit.clientHeight')).toBe(40);
    expect(await evaluate(`credit.style.fontSize = '32px';
      credit.firstChild.getBoundingClientRect().bottom <= credit.lastChild.getBoundingClientRect().top`)).toBe(true);
    await resize(600, 1.25);
    await check(88);
    await send('Emulation.setSafeAreaInsetsOverride', {insets: {bottom: 34}});
    await check(122);
    await evaluate("host.style.bottom = '-1px'");
    await check(88);
    await evaluate("host.style.bottom = '-0.25px'");
    await check(122);
    await evaluate("host.style.bottom = '0px'");
    await check(122);
    await evaluate("host.style.bottom = '34px'");
    await check(88);
    await evaluate("host.style.bottom = '17px'; host.style.height = '260px'");
    await check(105);
    // The bottom strip stays clipped while its parent scrolls and the window grows.
    await evaluate(`const clip = host.parentElement;
      clip.style.cssText = 'position:fixed;top:300px;width:400px;height:240px;overflow:hidden;overflow-anchor:none';
      host.style.position = 'relative'; host.style.bottom = ''; host.style.height = '300px'`);
    await check(122);
    await evaluate('clip.scrollTop = 17');
    await check(105);
    await evaluate("spacer.style.height = '17px'");
    await check(122);
    await evaluate("spacer.style.height = '0px'");
    await check(105);
    await resize(617);
    await check(88);
    await evaluate("[...document.querySelectorAll('button')].find(b => b.innerText === 'Close').click()");
    await check(0);
  } finally {
    await resize(600);
    await send('Emulation.setSafeAreaInsetsOverride', {insets: {bottom: 0}});
  }
}, 60000);

test('metro overlays change in place and the view retires its price button', async () => {
  await openUrl('/metro/?edit', 'window.metro?.layers.length === 3');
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
    view.setProps({...props, cameraPaddingBottom: -1, zoomLevel: 14});
    const invalidPadding = emitted.shift();
    const unchanged = map.camera === camera && map.layers[2] === route && pin.getRootNode().activeElement === pin;
    view.setProps({...props, polylines: [{...line, coordinates: [north, east], color: '#ff0000', width: 5, zIndex: -1}]});
    const retained = map.getSource(route.source) === source && map.layers[0] === route
      && map.layers[1] === fill && map.layers[2] === stroke && pin.getRootNode().activeElement === pin;
    for (const styleUrl of ['/bad.json', '/missing.json']) {
      view.setProps({...props, styleUrl});
      map.error();
      map.error();
    }
    view.setProps({ ...props, markers: [], styleUrl: '/missing.json' });
    const focusBackOnMap = map.getCanvas().getRootNode().activeElement === map.getCanvas();
    view.destroy();
    pin.click();
    return {focusBackOnMap, rejected, invalidPadding, unchanged, retained, points: source.geometry.coordinates, paint: route.paint,
      emitted: emitted.map(([name]) => name),
      released: pin.onclick === null && !pin.isConnected && view.markers.size === 0};
  })()`);
  expect(result.rejected).toEqual(['unavailable', 'Give MapPolyline two distinct points']);
  expect(result.focusBackOnMap).toBe(true);
  expect(result.invalidPadding).toEqual(['unavailable', expect.stringContaining('cameraPaddingBottom')]);
  expect(result.unchanged).toBe(true);
  expect(result.points).toEqual([[20, 11], [21, 10]]);
  expect(result.paint).toEqual({'line-color': '#ff0000', 'line-width': 5});
  expect(result.retained).toBe(true);
  expect(result.emitted).toEqual(['unavailable', 'unavailable']);
  expect(result.released).toBe(true);
}, 60000);
