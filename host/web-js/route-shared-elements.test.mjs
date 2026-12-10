// Cross-route `sharedElement` flights on mounted stacks on the JS target (LLP 1013.004 D1):
// pushing or popping a route on a mounted stack (`for e in stack(nav)`) pairs each name held
// once by the leaving route and once by the arriving route, with or without an authored
// `-exact-layout-transition` or route parts, alongside declared route parts, while cuts
// (`animation="none"`), sheets, zoom (`navigationSource`), duplicates, and reduced motion fly nothing.
import { expect, beforeAll, afterAll } from 'bun:test';
import { mkdtempSync, rmSync, writeFileSync, mkdirSync } from 'node:fs';
import { resolve, sep } from 'node:path';
import { suiteBrowser } from '../../scripts/agent-launch.mjs';
import { webCompiler } from './module.mjs';
import { engineTests } from '../../scripts/coverage.mjs';
mkdirSync(resolve(import.meta.dir, '../../target'), { recursive: true });

const engineTest = await engineTests(['chromium']);

const SOURCE = `routes nav
  home "/"
  detail "/detail"
  reveal "/reveal"
  cut "/cut"
  sheet "/sheet"
  zoom "/zoom"
  rootdup "/rootdup"
  plain "/plain"

keyframes enter
  from opacity=0
keyframes leave
  to opacity=0

style Reveal
  ::view-transition-new
    animation="enter 400ms linear both"
  ::view-transition-old
    animation="leave 400ms linear both"

style Cuts
  ::view-transition-new
    animation="none"
  ::view-transition-old
    animation="none"

component App
  state tick = 0
  state picked = "a"
  state extTab = "t1"
  action go(to: string)
    nav = push(nav, to)
  action pickAndGo
    picked = "b"
    nav = push(nav, path("detail"))
  action pickExtTabAndGo
    extTab = "t2"
    nav = push(nav, path("detail"))
  action back
    nav = back(nav)
  action bump
    tick = tick + 1

  view
    main navigationKey=\`\${top(nav).id}\` navigationBack="back" position="relative" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=\`\${e.id}\` testId="route-home" position="absolute" inset=0 background-color="white" padding=16 gap=8
            box id="zoom-src" sharedElement="cover" -exact-layout-transition="300ms 0ms linear" width=80 height=60 background-color="#2266aa" testId="home-cover"
            text "Badge" sharedElement="plain" testId="home-plain"
            box sharedElement="dup" width=20 height=20 background-color="#aa2222" testId="home-dup-1"
            box sharedElement="dup" width=20 height=20 background-color="#aa2222" testId="home-dup-2"
            column role="listbox" aria-label="Items"
              button role="option" aria-selected=(picked == "b") press=pickAndGo testId="pick-and-go"
                text "Pick and Detail"
            row role="tablist" aria-label="In-route tabs"
              button role="tab" aria-controls="ext-panel" aria-selected=(extTab == "t2") press=pickExtTabAndGo testId="ext-tab-and-go"
                text "Inner Tab + Detail"
            box id="ext-panel" role="tabpanel"
            button press=go(path("detail")) testId="go-detail"
              text "Detail"
            button press=go(path("reveal")) testId="go-reveal"
              text "Reveal"
            button press=go(path("cut")) testId="go-cut"
              text "Cut"
            button press=go(path("sheet")) testId="go-sheet"
              text "Sheet"
            button press=go(path("zoom")) testId="go-zoom"
              text "Zoom"
            button press=go(path("rootdup")) testId="go-rootdup"
              text "RootDup"
            button press=go(path("plain")) testId="go-plain"
              text "Plain"
        else if e.name == "detail"
          column navigationKey=\`\${e.id}\` testId="route-detail" position="absolute" inset=0 background-color="white" padding=16 gap=8
            button id="back" press=back testId="back-detail"
              text "Back"
            button press=bump testId="bump-detail"
              text \`Tick \${tick}\`
            box sharedElement="cover" -exact-layout-transition="300ms 0ms linear" width=240 height=160 background-color="#2266aa" testId="detail-cover"
            text "Badge" sharedElement="plain" testId="detail-plain"
            box sharedElement="dup" width=40 height=40 background-color="#aa2222" testId="detail-dup"
        else if e.name == "reveal"
          column navigationKey=\`\${e.id}\` class=Reveal testId="route-reveal" position="absolute" inset=0 background-color="#eef2f6" padding=16 gap=8
            button id="back" press=back testId="back-reveal"
              text "Back"
            box sharedElement="cover" -exact-layout-transition="400ms 0ms linear" width=240 height=160 background-color="#2266aa" testId="reveal-cover"
        else if e.name == "cut"
          column navigationKey=\`\${e.id}\` class=Cuts testId="route-cut" position="absolute" inset=0 background-color="white" padding=16 gap=8
            button id="back" press=back testId="back-cut"
              text "Back"
            box sharedElement="cover" -exact-layout-transition="300ms 0ms linear" width=240 height=160 background-color="#2266aa" testId="cut-cover"
        else if e.name == "sheet"
          column navigationKey=\`\${e.id}\` navigationPresentation="modal" testId="route-sheet" background-color="white" padding=16 gap=8
            button id="back" press=back testId="back-sheet"
              text "Close"
            box sharedElement="cover" -exact-layout-transition="300ms 0ms linear" width=200 height=120 background-color="#2266aa" testId="sheet-cover"
        else if e.name == "zoom"
          column navigationKey=\`\${e.id}\` navigationSource="zoom-src" testId="route-zoom" position="absolute" inset=0 background-color="white" padding=16 gap=8
            button id="back" press=back testId="back-zoom"
              text "Back"
            box sharedElement="cover" -exact-layout-transition="300ms 0ms linear" width=240 height=160 background-color="#2266aa" testId="zoom-cover"
        else if e.name == "rootdup"
          column navigationKey=\`\${e.id}\` class=Reveal sharedElement="dup" testId="route-rootdup" position="absolute" inset=0 background-color="#eef2f6" padding=16 gap=8
            button id="back" press=back testId="back-rootdup"
              text "Back"
            text "Route root with duplicate sharedElement"
        else
          column navigationKey=\`\${e.id}\` testId="route-plain" position="absolute" inset=0 background-color="white" padding=16 gap=8
            button id="back" press=back testId="back-plain"
              text "Back"
            text "No shared elements here"
`;

// Minimal standalone app with ONLY bare `sharedElement` (no `-exact-layout-transition`,
// no `::view-transition-*`, no `startViewTransition()`), plus a cross-route portal mover.
const BARE_SOURCE = `routes nav
  home "/"
  detail "/detail"

component App
  action go
    nav = push(nav, path("detail"))
  action back
    nav = back(nav)

  view
    main navigationKey=\`\${top(nav).id}\` navigationBack="back" position="relative" width="100%" height="100%"
      box portal=(top(nav).name == "home" ? "home-slot" : "detail-slot") sharedElement="live-player" width=120 height=80 background-color="#118855" testId="live-player"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=\`\${e.id}\` testId="bare-home" position="absolute" inset=0 background-color="white" padding=16 gap=8
            box sharedElement="cover" width=80 height=60 background-color="#2266aa" testId="bare-home-cover"
            box id="home-slot" width=120 height=80
            button press=go testId="bare-go"
              text "Go"
        else
          column navigationKey=\`\${e.id}\` testId="bare-detail" position="absolute" inset=0 background-color="white" padding=16 gap=8
            button id="back" press=back testId="bare-back"
              text "Back"
            box sharedElement="cover" width=240 height=160 background-color="#2266aa" testId="bare-detail-cover"
            box id="detail-slot" width=240 height=160
`;

// Top-gated stack (`if e.id == top(nav).id`): sheet and zoom block in-commit handoffs,
// while explicit curved in-commit flights across a `Cuts` route (`apps/shared-elements` Flight pattern) still fly.
const GATED_SOURCE = `routes nav
  home "/"
  cut "/cut"
  sheet "/sheet"
  zoom "/zoom"

style Cuts
  ::view-transition-new
    animation="none"
  ::view-transition-old
    animation="none"

component App
  action go(to: string)
    nav = push(nav, to)
  action swap(to: string)
    nav = replace(nav, to)
  action back
    nav = back(nav)

  view
    main navigationKey=\`\${top(nav).id}\` navigationBack="back" position="relative" width="100%" height="100%"
      for e in stack(nav) key=e.id
        if e.name == "home"
          column navigationKey=\`\${e.id}\` position="absolute" inset=0 background-color="white" padding=16 gap=8
            if e.id == top(nav).id
              box id="gated-src" sharedElement="cover" -exact-layout-transition="300ms 0ms linear" width=80 height=60 background-color="#2266aa" testId="gated-home-cover"
              button press=go(path("cut")) testId="gated-cut"
                text "Cut"
              button press=go(path("sheet")) testId="gated-sheet"
                text "Sheet"
              button press=go(path("zoom")) testId="gated-zoom"
                text "Zoom"
              button press=swap(path("sheet")) testId="gated-replace-sheet"
                text "Replace Sheet"
              button press=swap(path("zoom")) testId="gated-replace-zoom"
                text "Replace Zoom"
        else if e.name == "cut"
          column navigationKey=\`\${e.id}\` class=Cuts position="absolute" inset=0 background-color="white" padding=16 gap=8
            button id="back" press=back testId="gated-back-cut"
              text "Back"
            if e.id == top(nav).id
              box sharedElement="cover" -exact-layout-transition="300ms 0ms linear" width=240 height=160 background-color="#2266aa" testId="gated-cut-cover"
        else if e.name == "sheet"
          column navigationKey=\`\${e.id}\` navigationPresentation="modal" background-color="white" padding=16 gap=8
            button id="back" press=back testId="gated-back-sheet"
              text "Close"
            box sharedElement="cover" -exact-layout-transition="300ms 0ms linear" width=200 height=120 background-color="#2266aa"
        else
          column navigationKey=\`\${e.id}\` navigationSource="gated-src" position="absolute" inset=0 background-color="white" padding=16 gap=8
            button id="back" press=back testId="gated-back-zoom"
              text "Back"
            box sharedElement="cover" -exact-layout-transition="300ms 0ms linear" width=240 height=160 background-color="#2266aa"
`;

// Edge-case fixture (pre-mounted static routes + two tablists under `main`):
// - Back adding a duplicate `sharedElement` keeps the captured pre-pop destination
// - Second non-navigation tablist sibling under `main` does not suppress push in first tablist
// - Mounted destination switching `display:none -> flex` during push
// - CSS-class `visibility:hidden` duplicate on covered pop destination
const EDGE_SOURCE = `routes nav
  home "/"
  detail "/detail"

component App
  state addDup = false
  state revealMounted = false
  state revealHomePop = false
  state secondTab = false

  action goDetail
    nav = push(nav, path("detail"))
  action goDetailFade
    nav = push(nav, path("detail"))
    startViewTransition()
  action goDetailWithSecondTablist
    secondTab = true
    nav = push(nav, path("detail"))
  action goDetailRevealing
    revealMounted = true
    nav = push(nav, path("detail"))
  action backAddingDup
    addDup = true
    revealHomePop = true
    nav = back(nav)
  action back
    nav = back(nav)

  view
    main navigationKey=top(nav).name navigationBack="back" position="relative" width="100%" height="100%" display="flex" flex-direction="column"
      row role="tablist" aria-label="Primary"
        button role="tab" aria-controls="primary-panel" aria-selected=true
          text "Primary"
      column id="primary-panel" role="tabpanel" position="relative" flex=1
        column navigationKey="home" testId="edge-home" position="absolute" inset=0 background-color="white" padding=16 gap=8
          box sharedElement="visdup" width=60 height=40 background-color="#228866" testId="edge-home-vis"
          box sharedElement="visdup" visibility="hidden" width=60 height=40 background-color="#228866" testId="edge-home-css-hidden"
          box sharedElement="opdup" width=60 height=40 background-color="#228866" testId="edge-home-op-vis"
          box sharedElement="opdup" opacity=0 width=60 height=40 background-color="#228866" testId="edge-home-op-zero"
          box sharedElement="emptydup" width=60 height=40 background-color="#228866" testId="edge-home-empty-vis"
          box sharedElement="emptydup" width=0 height=0 background-color="#228866" testId="edge-home-empty-zero"
          box sharedElement="cover" width=60 height=40 background-color="#6644aa" testId="edge-home-orig"
          if addDup
            box sharedElement="cover" width=60 height=40 background-color="#aa6644" testId="edge-home-dup"
          box sharedElement="late" width=60 height=40 background-color="#226688" testId="edge-home-late"
          box sharedElement="popreveal" display=(revealHomePop ? "flex" : "none") width=60 height=40 background-color="#226688" testId="edge-home-popreveal"
          if top(nav).name == "home"
            box sharedElement="baregated" width=60 height=40 background-color="#448866" testId="edge-home-baregated"
          button press=goDetail testId="edge-go-detail"
            text "Detail"
          button press=goDetailFade testId="edge-go-fade"
            text "Detail Fade"
          button press=goDetailWithSecondTablist testId="edge-go-inner-tab"
            text "Detail + Second Tablist"
          button press=goDetailRevealing testId="edge-go-reveal-late"
            text "Detail + Reveal Late"
        column navigationKey="detail" testId="edge-detail" position="absolute" inset=0 background-color="white" padding=16 gap=8
          button id="back" press=back testId="edge-back-detail"
            text "Back"
          button press=backAddingDup testId="edge-back-dup"
            text "Back + Dup"
          box sharedElement="visdup" width=180 height=100 background-color="#228866" testId="edge-detail-vis"
          box sharedElement="opdup" width=180 height=100 background-color="#228866" testId="edge-detail-op"
          box sharedElement="emptydup" width=180 height=100 background-color="#228866" testId="edge-detail-empty"
          box sharedElement="cover" width=180 height=100 background-color="#6644aa" testId="edge-detail-cover"
          box sharedElement="late" display=(revealMounted ? "flex" : "none") width=180 height=100 background-color="#226688" testId="edge-detail-late"
          box sharedElement="popreveal" width=180 height=100 background-color="#226688" testId="edge-detail-popreveal"
          box sharedElement="baregated" width=180 height=100 background-color="#448866" testId="edge-detail-baregated"
      row role="tablist" aria-label="Secondary"
        button role="tab" aria-controls="secondary-panel" aria-selected=secondTab
          text "Secondary"
      column id="secondary-panel" role="tabpanel"
        text "Secondary content"
`;

// Edge-case fixture (static fallback + insertion-only `for e in stack(nav)` + nested `flightHidden` mid-flight Back).
const EDGE_STACK_SOURCE = `routes nav
  home "/"
  reveal "/reveal"
  item "/item/:id"

keyframes enter
  from opacity=0
  to opacity=1

keyframes leave
  from opacity=1
  to opacity=0

style SlowReveal
  ::view-transition-new
    animation="enter 1400ms linear both"
  ::view-transition-old
    animation="leave 300ms linear both"

component App
  state hideOuter = false
  action goReveal
    nav = push(nav, path("reveal"))
  action hideHomeOuter
    hideOuter = true
  action goItem1
    nav = push(nav, "/item/1")
  action goItem2
    nav = push(nav, "/item/2")
  action back
    nav = back(nav)

  view
    main navigationKey=top(nav).name navigationBack="back" position="relative" width="100%" height="100%" display="flex" flex-direction="column"
      column navigationKey="home" testId="edge-home" position="absolute" inset=0 background-color="white" padding=16 gap=8
        column sharedElement="outer" visibility=(hideOuter ? "hidden" : "visible") -exact-layout-transition="1400ms 0ms linear" width=120 height=90 background-color="#2266aa" testId="edge-home-outer"
          column padding=4
            box sharedElement="inner" -exact-layout-transition="1400ms 0ms linear" width=40 height=30 background-color="#aa4422" testId="edge-home-inner"
        box sharedElement="visdup" width=60 height=40 background-color="#228866" testId="edge-home-vis"
        button press=goReveal testId="edge-go-reveal"
          text "Reveal"
        button press=goItem1 testId="edge-go-item-1"
          text "Item 1"
      for e in stack(nav) key=e.id
        if e.name == "reveal"
          column navigationKey=e.name class=SlowReveal testId="edge-reveal" position="absolute" inset=0 background-color="white" padding=16 gap=8
            button id="back" press=back testId="edge-back-reveal"
              text "Back"
            button press=hideHomeOuter testId="edge-hide-outer"
              text "Hide Outer"
            column sharedElement="outer" -exact-layout-transition="1400ms 0ms linear" width=240 height=160 background-color="#2266aa" testId="edge-reveal-outer"
              column padding=8
                box sharedElement="inner" -exact-layout-transition="1400ms 0ms linear" width=80 height=60 background-color="#aa4422" testId="edge-reveal-inner"
        else if e.url == "/item/1"
          column navigationKey="item" testId="edge-item-static" position="absolute" inset=0 background-color="white" padding=16 gap=8 transition="all 600ms linear"
            button id="back" press=back testId="edge-back-item-1"
              text "Back"
            button press=goItem2 testId="edge-go-item-2"
              text "Item 2"
            box sharedElement="visdup" width=120 height=80 background-color="#228866" testId="edge-item-1-vis"
        else if e.url == "/item/2"
          column navigationKey=e.name testId="edge-item-2" position="absolute" inset=0 background-color="white" padding=16 gap=8
            button id="back" press=back testId="edge-back-item-2"
              text "Back"
            box sharedElement="visdup" width=200 height=120 background-color="#228866" testId="edge-item-2-vis"
`;

// Static-keyed pre-mounted routes (`navigationKey=top(nav).name` with static "home"/"detail" keys).
const STATIC_SOURCE = `routes nav
  home "/"
  detail "/detail"

component App
  action go
    nav = push(nav, path("detail"))
  action back
    nav = back(nav)

  view
    main navigationKey=top(nav).name navigationBack="back" position="relative" width="100%" height="100%" display="flex" flex-direction="column"
      column navigationKey="home" testId="static-home" position="absolute" inset=0 background-color="white" padding=16 gap=8
        box sharedElement="cover" -exact-layout-transition="300ms 0ms linear" width=80 height=60 background-color="#2266aa" testId="static-home-cover"
        button press=go testId="static-go"
          text "Go"
      column navigationKey="detail" testId="static-detail" position="absolute" inset=0 background-color="white" padding=16 gap=8
        button id="back" press=back testId="static-back"
          text "Back"
        box sharedElement="cover" -exact-layout-transition="300ms 0ms linear" width=240 height=160 background-color="#2266aa" testId="static-detail-cover"
`;

function serveDist(dist) {
  const base = resolve(dist);
  return Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    async fetch(req) {
      const pathname = new URL(req.url).pathname;
      const rel = pathname === '/' || !pathname.includes('.') ? 'index.html' : pathname.slice(1);
      const target = resolve(base, rel);
      if (target !== base && !target.startsWith(base + sep)) return new Response('forbidden', { status: 403 });
      const file = Bun.file(target);
      return await file.exists() ? new Response(file) : new Response('not found', { status: 404 });
    },
  });
}

async function buildFixture(name, source) {
  const root = resolve(import.meta.dir, '../..');
  const dir = mkdtempSync(resolve(root, `target/${name}-test-`));
  writeFileSync(resolve(dir, 'app.json'), JSON.stringify({ name, app: { id: `test.${name}`, name }, host: { web: {} } }));
  writeFileSync(resolve(dir, 'app.contract'), source);
  const dist = resolve(dir, 'dist');
  const build = Bun.spawn([process.execPath, 'host/web-js/build.mjs', name, '--out', dist, '--render', 'none'], {
    cwd: root, env: { ...process.env, EXACT_APP_DIR: dir }, stdout: 'pipe', stderr: 'pipe',
  });
  const [status, stdout, stderr] = await Promise.all([build.exited, new Response(build.stdout).text(), new Response(build.stderr).text()]);
  expect({ status, error: status ? stdout + stderr : '' }).toEqual({ status: 0, error: '' });
  return { dir, server: serveDist(dist) };
}

let mainFx, bareFx, gatedFx, staticFx, edgeFx, edgeStackFx;
beforeAll(async () => {
  if (webCompiler().cmd === 'cargo') throw new Error('build the compiler first: cargo build -p exact-web-js');
  [mainFx, bareFx, gatedFx, staticFx, edgeFx, edgeStackFx] = await Promise.all([
    buildFixture('route-shared', SOURCE),
    buildFixture('route-shared-bare', BARE_SOURCE),
    buildFixture('route-shared-gated', GATED_SOURCE),
    buildFixture('route-shared-static', STATIC_SOURCE),
    buildFixture('route-shared-edge', EDGE_SOURCE),
    buildFixture('route-shared-edge-stack', EDGE_STACK_SOURCE),
  ]);
}, 120_000);
afterAll(() => {
  for (const fx of [mainFx, bareFx, gatedFx, staticFx, edgeFx, edgeStackFx]) {
    fx?.server?.stop(true);
    if (fx?.dir) rmSync(fx.dir, { recursive: true, force: true });
  }
});

const HOOK = () => {
  window.__vt = [];
  window.__uaBack = false;
  addEventListener('popstate', e => {
    if (!window.__uaBack || e.hasUAVisualTransition) return;
    window.__uaBack = false;
    e.stopImmediatePropagation();
    dispatchEvent(new PopStateEvent('popstate', { state: e.state, hasUAVisualTransition: true }));
  }, true);
  const named = () => [...document.querySelectorAll('[data-shared-element]')]
    .filter(e => e.style.viewTransitionName)
    .map(e => e.dataset.testid)
    .sort();
  const start = Document.prototype.startViewTransition;
  Document.prototype.startViewTransition = function (update) {
    const entry = {
      before: named(),
      after: null,
      leaverHiddenDuring: null,
      beforeProbeAnims: null,
      beforeProbeVis: null,
      skipped: false,
      ready: false,
      finished: false,
      groups: [],
      parts: [],
      groupZ: [],
    };
    const probeTarget = document.querySelector('[data-testid="edge-item-static"]');
    if (probeTarget) {
      entry.beforeProbeVis = getComputedStyle(probeTarget).visibility;
      entry.beforeProbeAnims = document.getAnimations()
        .filter(a => a instanceof CSSTransition && a.effect?.target === probeTarget)
        .map(a => a.transitionProperty);
    }
    window.__vt.push(entry);
    const t = start.call(this, () => {
      const r = update();
      entry.after = named();
      const homeCover = document.querySelector('[data-testid="home-cover"]');
      entry.leaverHiddenDuring = homeCover ? getComputedStyle(homeCover).visibility : null;
      return r;
    });
    const origSkip = t.skipTransition.bind(t);
    t.skipTransition = () => { entry.skipped = true; return origSkip(); };
    t.ready.then(() => {
      entry.ready = true;
      const anims = document.getAnimations().filter(a => String(a.effect?.pseudoElement ?? '').startsWith('::view-transition'));
      entry.groups = anims
        .filter(a => a.effect.pseudoElement.startsWith('::view-transition-group'))
        .map(a => ({ pseudo: a.effect.pseudoElement, duration: a.effect.getTiming().duration }));
      entry.parts = anims
        .filter(a => a.effect.pseudoElement.startsWith('::view-transition-new') || a.effect.pseudoElement.startsWith('::view-transition-old'))
        .filter(a => a.animationName === 'enter' || a.animationName === 'leave')
        .map(a => `${a.effect.pseudoElement.replace(/\(.*\)/, '')} ${a.animationName}`)
        .sort();
      const sheet = [...document.head.querySelectorAll('style')].map(s => s.textContent).join('');
      entry.groupZ = [...sheet.matchAll(/::view-transition-group\([^)]+\)\{z-index:(\d+)\}/g)].map(m => Number(m[1]));
    }, () => {});
    t.finished.then(() => { entry.finished = true; }, () => { entry.finished = true; });
    return t;
  };
};

async function openPage(fx, { reducedMotion = 'no-preference' } = {}) {
  const browser = await suiteBrowser('chromium');
  const context = await browser.newContext({ viewport: { width: 390, height: 700 }, reducedMotion });
  const p = await context.newPage(), errors = [];
  p.on('pageerror', e => errors.push(e.message));
  await p.addInitScript(HOOK);
  await p.goto(fx.server.url.href);
  await p.waitForFunction(() => typeof globalThis.exact?.afterCommit === 'function');
  const reset = () => p.evaluate(() => { window.__vt.length = 0; });
  const log = () => p.evaluate(() => window.__vt.slice());
  const waitSettled = () => p.waitForFunction(() => window.__vt.every(e => e.finished) && !document.getAnimations().some(a => a.playState === 'running'));
  const waitDone = (count = 1) => p.waitForFunction(n => window.__vt.length >= n && window.__vt.every(e => e.finished), count);
  return { p, errors, reset, log, waitDone, waitSettled, close: () => context.close() };
}

engineTest.chromium('mounted-stack push and pop pair unique sharedElements with and without -exact-layout-transition and skip duplicates', async () => {
  const { p, errors, reset, log, waitDone, close } = await openPage(mainFx);
  try {
    await reset();
    await p.click('[data-testid="go-detail"]');
    await waitDone(1);
    const pushLog = await log();
    expect(pushLog.length).toBe(1);
    expect(pushLog[0].skipped).toBe(false);
    expect(pushLog[0].ready).toBe(true);
    expect(pushLog[0].before).toEqual(['home-cover', 'home-plain']);
    expect(pushLog[0].after).toEqual(['detail-cover', 'detail-plain']);
    expect(pushLog[0].groups.map(g => g.duration).sort((a, b) => a - b)).toEqual([300, 320]);

    // An unrelated state update on the mounted stack does not start a transition.
    await reset();
    await p.click('[data-testid="bump-detail"]');
    await p.waitForFunction(() => document.querySelector('[data-testid="bump-detail"]')?.textContent === 'Tick 1');
    expect((await log()).length).toBe(0);

    // Popping back flies both pairs back into the already-mounted home route.
    await reset();
    await p.click('[data-testid="back-detail"]');
    await waitDone(1);
    const popLog = await log();
    expect(popLog.length).toBe(1);
    expect(popLog[0].skipped).toBe(false);
    expect(popLog[0].ready).toBe(true);
    expect(popLog[0].before).toEqual(['detail-cover', 'detail-plain']);
    expect(popLog[0].after).toEqual(['home-cover', 'home-plain']);
    expect(popLog[0].groups.map(g => g.duration).sort((a, b) => a - b)).toEqual([300, 320]);

    // Selecting a listbox option (`aria-selected="true"`) alongside push must not suppress the flight.
    await reset();
    await p.click('[data-testid="pick-and-go"]');
    await waitDone(1);
    const optionLog = await log();
    expect(optionLog.length).toBe(1);
    expect(optionLog[0].skipped).toBe(false);
    expect(optionLog[0].after).toEqual(['detail-cover', 'detail-plain']);

    // Selecting a standalone `role="tab"` outside `[navigationKey]` alongside push must not suppress the flight,
    // and completing the flight clears the injected `:root{view-transition-name:none}` rule.
    await p.click('[data-testid="back-detail"]');
    await waitDone(2);
    await reset();
    await p.click('[data-testid="ext-tab-and-go"]');
    await waitDone(1);
    const extTabLog = await log();
    expect(extTabLog.length).toBe(1);
    expect(extTabLog[0].skipped).toBe(false);
    expect(extTabLog[0].after).toEqual(['detail-cover', 'detail-plain']);
    expect(await p.evaluate(() => [...document.head.querySelectorAll('style')].some(s => s.textContent.includes('view-transition-name:none')))).toBe(false);
    expect(errors).toEqual([]);
  } finally {
    await close();
  }
}, 60_000);

engineTest.chromium('standalone bare sharedElement app loads shared.js at boot and flies cover and portal across push and pop', async () => {
  const { p, errors, reset, log, waitDone, close } = await openPage(bareFx);
  try {
    await reset();
    await p.click('[data-testid="bare-go"]');
    await waitDone(1);
    const pushLog = await log();
    expect(pushLog.length).toBe(1);
    expect(pushLog[0].skipped).toBe(false);
    expect(pushLog[0].before).toEqual(['bare-home-cover', 'live-player']);
    expect(pushLog[0].after).toEqual(['bare-detail-cover', 'live-player']);
    expect(pushLog[0].groups.map(g => g.duration)).toEqual([320, 320]);

    await reset();
    await p.click('[data-testid="bare-back"]');
    await waitDone(1);
    const popLog = await log();
    expect(popLog.length).toBe(1);
    expect(popLog[0].skipped).toBe(false);
    expect(popLog[0].before).toEqual(['bare-detail-cover', 'live-player']);
    expect(popLog[0].after).toEqual(['bare-home-cover', 'live-player']);
    expect(errors).toEqual([]);
  } finally {
    await close();
  }
}, 60_000);

engineTest.chromium('hybrid route part plays alongside cross-route sharedElement, hides leaver in held beneath route, and handles mid-flight Back', async () => {
  const { p, errors, reset, log, waitDone, close } = await openPage(mainFx);
  try {
    await reset();
    await p.click('[data-testid="go-reveal"]');
    await waitDone(1);
    const pushLog = await log();
    expect(pushLog.length).toBe(1);
    expect(pushLog[0].skipped).toBe(false);
    expect(pushLog[0].before).toContain('home-cover');
    expect(pushLog[0].after).toEqual(['reveal-cover']);
    expect(pushLog[0].leaverHiddenDuring).toBe('hidden');
    expect(pushLog[0].parts).toEqual(['::view-transition-new enter']);
    expect(pushLog[0].groups.some(g => g.duration === 400)).toBe(true);
    expect(pushLog[0].groupZ).toContain(1);
    expect(await p.evaluate(() => document.querySelector('[data-testid="home-cover"]').style.visibility)).toBe('');

    await reset();
    await p.click('[data-testid="back-reveal"]');
    await waitDone(1);
    const popLog = await log();
    expect(popLog.length).toBe(1);
    expect(popLog[0].skipped).toBe(false);
    expect(popLog[0].before).toEqual(['reveal-cover']);
    expect(popLog[0].after).toEqual(['home-cover']);
    expect(popLog[0].parts).toEqual(['::view-transition-old leave']);
    expect(popLog[0].groups.some(g => g.duration === 300)).toBe(true);

    // Mid-flight Back while Reveal entrance is still running must fly back cleanly and restore home visibility.
    await reset();
    await p.click('[data-testid="go-reveal"]');
    await p.waitForFunction(() => window.__vt.length === 1 && window.__vt[0].ready);
    await p.evaluate(() => document.querySelector('[data-testid="back-reveal"]').click());
    await waitDone(2);
    const interruptLog = await log();
    expect(interruptLog[0].skipped).toBe(true);
    expect(interruptLog[1].skipped).toBe(false);
    expect(interruptLog[1].after).toEqual(['home-cover']);
    expect(interruptLog[1].groups.some(g => g.duration === 300)).toBe(true);
    expect(await p.evaluate(() => document.querySelector('[data-testid="home-cover"]').style.visibility)).toBe('');

    // Browser-animated traversal (`hasUAVisualTransition: true`) mid-flight cuts the active transition.
    await reset();
    await p.click('[data-testid="go-detail"]');
    await p.waitForFunction(() => window.__vt.length === 1 && window.__vt[0].ready);
    await p.evaluate(() => {
      window.__uaBack = true;
      history.back();
    });
    await p.waitForFunction(() => !document.querySelector('[data-testid="route-detail"]'));
    await waitDone(1);
    const uaLog = await log();
    expect(uaLog.length).toBe(1);
    expect(uaLog[0].skipped).toBe(true);

    // Popping a route root that carries an unpaired `sharedElement` (duplicate on home) still plays its declared exit.
    await reset();
    await p.click('[data-testid="go-rootdup"]');
    await waitDone(1);
    await reset();
    await p.click('[data-testid="back-rootdup"]');
    await waitDone(1);
    const rootDupPop = await log();
    expect(rootDupPop.length).toBe(1);
    expect(rootDupPop[0].skipped).toBe(false);
    expect(rootDupPop[0].parts).toEqual(['::view-transition-old leave']);
    expect(errors).toEqual([]);
  } finally {
    await close();
  }
}, 60_000);

engineTest.chromium('static-keyed pre-mounted routes fly shared elements on both push and pop', async () => {
  const { p, errors, reset, log, waitDone, close } = await openPage(staticFx);
  try {
    await reset();
    await p.click('[data-testid="static-go"]');
    await waitDone(1);
    const pushLog = await log();
    expect(pushLog.length).toBe(1);
    expect(pushLog[0].skipped).toBe(false);
    expect(pushLog[0].before).toEqual(['static-home-cover']);
    expect(pushLog[0].after).toEqual(['static-detail-cover']);

    await reset();
    await p.click('[data-testid="static-back"]');
    await waitDone(1);
    const popLog = await log();
    expect(popLog.length).toBe(1);
    expect(popLog[0].skipped).toBe(false);
    expect(popLog[0].before).toEqual(['static-detail-cover']);
    expect(popLog[0].after).toEqual(['static-home-cover']);
    expect(errors).toEqual([]);
  } finally {
    await close();
  }
}, 60_000);

engineTest.chromium('cuts, sheets, zoom routes, non-matching routes, top-gated exclusions, and reduced motion fly no cross-route shared elements', async () => {
  const { p, errors, reset, log, waitSettled, close } = await openPage(mainFx);
  try {
    for (const [go, back] of [['go-cut', 'back-cut'], ['go-sheet', 'back-sheet'], ['go-zoom', 'back-zoom'], ['go-plain', 'back-plain']]) {
      await reset();
      await p.click(`[data-testid="${go}"]`);
      await p.waitForSelector(`[data-testid="${back}"]`);
      await waitSettled();
      const pushActive = (await log()).filter(e => !e.skipped && e.groups.length > 0);
      expect(pushActive, go).toEqual([]);
      await reset();
      await p.click(`[data-testid="${back}"]`);
      await p.waitForFunction(sel => !document.querySelector(sel), `[data-testid="${back}"]`);
      await waitSettled();
      const popLog = await log();
      expect(popLog.filter(e => !e.skipped && e.groups.length > 0), back).toEqual([]);
      if (back === 'back-plain') expect(popLog.length).toBe(0);
    }
    expect(errors).toEqual([]);
  } finally {
    await close();
  }

  // When a top-gated `if e.id == top(nav).id` unmounts the source:
  // - `sheet` and `zoom` block in-commit curved handoffs,
  // - `Cuts` still allows explicit curved in-commit handoffs (`apps/shared-elements` Flight pattern) both ways.
  const gated = await openPage(gatedFx);
  try {
    for (const [go, back] of [['gated-sheet', 'gated-back-sheet'], ['gated-zoom', 'gated-back-zoom']]) {
      await gated.reset();
      await gated.p.click(`[data-testid="${go}"]`);
      await gated.p.waitForSelector(`[data-testid="${back}"]`);
      await gated.waitSettled();
      const active = (await gated.log()).filter(e => !e.skipped && e.groups.length > 0);
      expect(active, go).toEqual([]);
      await gated.reset();
      await gated.p.click(`[data-testid="${back}"]`);
      await gated.p.waitForFunction(sel => !document.querySelector(sel), `[data-testid="${back}"]`);
      await gated.waitSettled();
      const backActive = (await gated.log()).filter(e => !e.skipped && e.groups.length > 0);
      expect(backActive, back).toEqual([]);
    }
    await gated.reset();
    await gated.p.click('[data-testid="gated-cut"]');
    await gated.p.waitForSelector('[data-testid="gated-back-cut"]');
    await gated.waitDone(1);
    const [cutOpen] = await gated.log();
    expect(cutOpen.skipped).toBe(false);
    expect(cutOpen.before).toEqual(['gated-home-cover']);
    expect(cutOpen.after).toEqual(['gated-cut-cover']);
    expect(cutOpen.groups.map(g => g.duration)).toEqual([300]);
    await gated.reset();
    await gated.p.click('[data-testid="gated-back-cut"]');
    await gated.p.waitForSelector('[data-testid="gated-home-cover"]');
    await gated.waitDone(1);
    const [cutBack] = await gated.log();
    expect(cutBack.skipped).toBe(false);
    expect(cutBack.before).toEqual(['gated-cut-cover']);
    expect(cutBack.after).toEqual(['gated-home-cover']);
    expect(cutBack.groups.map(g => g.duration)).toEqual([300]);
    expect(gated.errors).toEqual([]);
  } finally {
    await gated.close();
  }

  // Replacing into sheet or zoom (`replace(nav, to)`) also blocks in-commit curved handoffs.
  for (const [go, back] of [['gated-replace-sheet', 'gated-back-sheet'], ['gated-replace-zoom', 'gated-back-zoom']]) {
    const rep = await openPage(gatedFx);
    try {
      await rep.reset();
      await rep.p.click(`[data-testid="${go}"]`);
      await rep.p.waitForSelector(`[data-testid="${back}"]`);
      await rep.waitSettled();
      const active = (await rep.log()).filter(e => !e.skipped && e.groups.length > 0);
      expect(active, go).toEqual([]);
      expect(rep.errors).toEqual([]);
    } finally {
      await rep.close();
    }
  }
}, 60_000);

engineTest.chromium('mounted-stack edge cases: pop duplicate preservation, CSS visibility:hidden, opacity:0/0x0, transition probe, display:none reveal, inner tablist, and nested flightHidden', async () => {
  const { p, errors, reset, log, waitDone, waitSettled, close } = await openPage(edgeFx);
  try {
    // 1. Opacity:0 and 0x0 duplicates do not suppress visible pairs, and revealing a `display:none -> flex` mounted holder flies it.
    await reset();
    await p.click('[data-testid="edge-go-reveal-late"]');
    await p.waitForSelector('[data-testid="edge-back-detail"]');
    await waitDone(1);
    const [latePush] = await log();
    expect(latePush.skipped).toBe(false);
    expect(latePush.after).toContain('edge-detail-late');
    expect(latePush.after).toContain('edge-detail-vis');
    expect(latePush.after).toContain('edge-detail-op');
    expect(latePush.after).toContain('edge-detail-empty');
    expect(latePush.after).toContain('edge-detail-cover');
    expect(latePush.after).toContain('edge-detail-baregated');

    // 2. Popping into a covered destination:
    //    - excludes CSS-class `visibility:hidden`, `opacity:0`, and `0x0` duplicates,
    //    - preserves captured pre-pop `edge-home-orig` when Back adds `edge-home-dup`,
    //    - flies both top-gated bare `edge-home-baregated` and `display:none -> flex` `edge-home-popreveal`.
    await reset();
    await p.click('[data-testid="edge-back-dup"]');
    await p.waitForSelector('[data-testid="edge-home-dup"]');
    await waitDone(1);
    const [dupPop] = await log();
    expect(dupPop.skipped).toBe(false);
    expect(dupPop.after).toContain('edge-home-vis');
    expect(dupPop.after).toContain('edge-home-op-vis');
    expect(dupPop.after).toContain('edge-home-empty-vis');
    expect(dupPop.after).toContain('edge-home-orig');
    expect(dupPop.after).toContain('edge-home-popreveal');
    expect(dupPop.after).toContain('edge-home-baregated');
    expect(dupPop.after).not.toContain('edge-home-dup');
    expect(dupPop.after).not.toContain('edge-home-css-hidden');

    // 3. Selecting a tab in a second non-navigation tablist alongside a push still flies.
    await reset();
    await p.click('[data-testid="edge-go-inner-tab"]');
    await p.waitForSelector('[data-testid="edge-back-detail"]');
    await waitDone(1);
    const [innerTabPush] = await log();
    expect(innerTabPush.skipped).toBe(false);
    expect(innerTabPush.after).toContain('edge-detail-vis');
    await reset();
    await p.click('[data-testid="edge-back-detail"]');
    await p.waitForSelector('[data-testid="edge-go-fade"]');
    await waitDone(1);

    // 4. A running route-changing crossFade (`startViewTransition()`) is cancelled by a browser-animated Back (`hasUAVisualTransition`).
    await reset();
    await p.click('[data-testid="edge-go-fade"]');
    await p.waitForFunction(() => window.__vt.length === 1 && window.__vt[0].ready);
    await p.evaluate(() => { window.__uaBack = true; history.back(); });
    await p.waitForSelector('[data-testid="edge-go-fade"]');
    await waitSettled();
    const fadeLog = await log();
    expect(fadeLog.length).toBe(1);
    expect(fadeLog[0].skipped).toBe(true);
    expect(errors).toEqual([]);
  } finally {
    await close();
  }

  const st = await openPage(edgeStackFx);
  try {
    // 5. Mid-flight Back from a hybrid `SlowReveal` with a nested `sharedElement` inside a `flightHidden` container
    //    flies BOTH `outer` and `inner` back to home.
    await st.reset();
    await st.p.click('[data-testid="edge-go-reveal"]');
    await st.p.waitForFunction(() => window.__vt.length === 1 && window.__vt[0].ready);
    await st.p.evaluate(() => { document.querySelector('[data-testid="edge-back-reveal"]').click(); });
    await st.p.waitForFunction(() => window.__vt.length === 2 && window.__vt[1].finished);
    const [revealPush, revealMidBack] = await st.log();
    expect(revealPush.after).toEqual(['edge-reveal-inner', 'edge-reveal-outer']);
    expect(revealMidBack.skipped).toBe(false);
    expect(revealMidBack.before).toEqual(['edge-reveal-inner', 'edge-reveal-outer']);
    expect(revealMidBack.after).toEqual(['edge-home-inner', 'edge-home-outer']);

    // 6. Changing authored visibility to `hidden` on a flight-hidden source mid-flight stays `hidden` after cleanup.
    await st.reset();
    await st.p.click('[data-testid="edge-go-reveal"]');
    await st.p.waitForFunction(() => window.__vt.length === 1 && window.__vt[0].ready);
    await st.p.evaluate(() => { document.querySelector('[data-testid="edge-hide-outer"]').click(); });
    await st.waitDone(1);
    await st.reset();
    await st.p.click('[data-testid="edge-back-reveal"]');
    await st.p.waitForSelector('[data-testid="edge-go-item-1"]');
    await st.waitSettled();
    const outerAfterHide = await st.p.evaluate(() => getComputedStyle(document.querySelector('[data-testid="edge-home-outer"]')).visibility);
    expect(outerAfterHide).toBe('hidden');

    // 7. Pushing from an unvisited static-keyed route (`navigationKey="item"`) to a newly inserted
    //    visited sibling with the same key (`navigationKey=e.name`, insertion-only `each`) flies cleanly.
    await st.reset();
    await st.p.click('[data-testid="edge-go-item-1"]');
    await st.p.waitForSelector('[data-testid="edge-go-item-2"]');
    await st.waitDone(1);
    await st.reset();
    await st.p.click('[data-testid="edge-go-item-2"]');
    await st.p.waitForSelector('[data-testid="edge-item-2-vis"]');
    await st.waitDone(1);
    const [hvPush] = await st.log();
    expect(hvPush.skipped).toBe(false);
    expect(hvPush.before).toEqual(['edge-item-1-vis']);
    expect(hvPush.after).toEqual(['edge-item-2-vis']);

    // 8. Covered-route visibility probe on a route with `transition="all 600ms linear"` triggers
    //    zero spurious pre-snapshot CSS visibility/opacity transitions on pop.
    await st.p.waitForFunction(() => !document.getAnimations().some(a => a.playState === 'running'));
    await st.reset();
    await st.p.click('[data-testid="edge-back-item-2"]');
    await st.waitDone(1);
    const [probePop] = await st.log();
    expect(probePop.beforeProbeVis).toBe('hidden');
    expect(probePop.beforeProbeAnims).toEqual([]);
    expect(st.errors).toEqual([]);
  } finally {
    await st.close();
  }
}, 60_000);

engineTest.chromium('reduced motion starts zero view transitions on mounted-stack sharedElement push and pop', async () => {
  const { p, errors, reset, log, waitSettled, close } = await openPage(mainFx, { reducedMotion: 'reduce' });
  try {
    await reset();
    await p.click('[data-testid="go-detail"]');
    await p.waitForSelector('[data-testid="back-detail"]');
    await waitSettled();
    await p.click('[data-testid="back-detail"]');
    await p.waitForFunction(() => !document.querySelector('[data-testid="back-detail"]'));
    await waitSettled();
    expect((await log()).length).toBe(0);
    expect(errors).toEqual([]);
  } finally {
    await close();
  }
}, 60_000);
