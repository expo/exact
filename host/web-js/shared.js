// Shared elements on the web (LLP 1013.000 D7, LLP 1013.004 D1): CSS View
// Transitions, the browser's own, for commits that hand a `sharedElement` name
// from one element to another. Loaded after first paint with presence-glue.js,
// by a plan that names a `sharedElement`, declares a route's own entrance or
// exit, or calls `startViewTransition()` (pieces.js `useShared`); until then a
// commit cuts.
//
// In-page handoffs collect named elements inside each region or list about to
// rerun as leavers; cross-route flights on mounted stacks (LLP 1013.004 D1)
// collect each name held once by the leaving route and once by the arriving
// route on a single-route push or pop (excluding explicit cuts, sheets, and
// `navigationSource` zooms). Leavers get a `view-transition-name` before the
// browser captures the old state; in the update, after the flush, each pair's
// arriver gets the same name, its group the pair's curve (authored
// `-exact-layout-transition` on either end, or the default cross-route curve
// for route pairs; a spring as `linear()`), and is scrolled into view. With no
// pair and no playing route part the transition is skipped and the update still
// runs. Later commits' updates wait behind an unrun callback in order.
//
// A route's own entrance and exit (LLP 1013.001) share that call. Only the
// route a push adds or a pop removes takes part, under a name it holds on one
// side of the change alone: a popped route whose exit is declared is named
// before the old state is captured, and a pushed route whose entrance is
// declared after the flush, in the new state. The root stays unnamed, so the
// page beneath is the live page; the route beneath a pushed one is held shown,
// and the pushed one inert, until the transition ends (navigation.js
// `holdRoutes`). A push in a commit that needs no transition otherwise starts
// one after its flush: the old state then names nothing, and the browser shows
// nothing of the new until it has run the update.

import { hold, within } from './focus.js';
import { rt as Link, probe } from './rt-link.js';
import { rowKey } from './rows.js';
import { shownStacks, holdRoutes } from './navigation.js';

const NAME = '[data-shared-element]';
// Default cross-route shared-element flight curve (LLP 1013.004 D1), matching conformance/presence.contract.
const DEFAULT_ROUTE_FLIGHT = { duration: 320, delay: 0, timing: 'cubic-bezier(0.32, 0.72, 0, 1)' };
let pending = null; // the tails waiting for a transition's update
let running = null; // the transition animating, if any
let stopRunning = null; // synchronous cleanup for `running`
let runningRoutes = []; // arriving routes owned by `running`
const flightHidden = new WeakSet(); // leavers temporarily hidden in a visible beneath route
let style = null;
let serial = 0;
let transitionId = 0;
let latestReady = Promise.resolve();

function stopActive() {
  transitionId++;
  const t = running, cleanup = stopRunning;
  running = null;
  stopRunning = null;
  runningRoutes = [];
  try { t?.skipTransition(); } catch {}
  try { cleanup?.(); } catch (err) { console.error(err); }
  if (style && !running) style.textContent = '';
}

/** Cancel any running route transition whose destination is no longer top (e.g. a browser-animated traversal). */
export function cut() {
  const root = document.getElementById('exact-root');
  if (running && runningRoutes.length && root && runningRoutes.some(r => !stillTop(root, r))) stopActive();
}

const reducedMotionQuery = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;
reducedMotionQuery?.addEventListener?.('change', () => { if (reducedMotionQuery.matches && running) stopActive(); });

// What waits for the commits a transition holds to have run (input-glue.js: a tapped file input's own picker).
(globalThis.exact ??= {}).afterCommit = run => { if (pending) pending.after.push(run); else run(); };

/** Whether an effect in `queue` will run during `flush()` (rt.js `fresh` / `due`).
 * Mock region entries without a reactive state (`s === undefined`) are treated as due. */
const effectDue = n => !n.gone && (n.s === undefined || n.s === 2 || (n.s === 1 && !!n.src?.some(s => s.fn && s.s !== 0)));

const depthOf = n => {
  let d = 0;
  for (let u = n.up; u; u = u.up) d++;
  return d;
};

const doomed = (n, scopes) => {
  if (!scopes.size) return false;
  for (let u = n.up; u; u = u.up) if (scopes.has(u)) return true;
  return false;
};

/** Walk the DOM nodes inside `[a, b]` (exclusive when `!inclusive`, inclusive when `inclusive`). */
function forEachInRange(range, visit) {
  const [a, b, inclusive] = range;
  if (!a || !b || !a.parentNode || a.parentNode !== b.parentNode) return;
  if (inclusive) {
    for (let e = a; e; e = e.nextSibling) {
      visit(e);
      if (e === b) break;
    }
    return;
  }
  for (let e = a.nextSibling; e && e !== b; e = e.nextSibling) visit(e);
}

function findRange(ranges, el) {
  for (const r of ranges) {
    let hit = false;
    forEachInRange(r, e => {
      if (e === el || (e.nodeType === 1 && e.contains?.(el))) hit = true;
    });
    if (hit) return r;
  }
  return null;
}

const inRanges = (ranges, el) => !!findRange(ranges, el);

/** Merge a region's `sharedElement` arrival spec:
 * `0` none, `1` dynamic (may have curve), `2` dynamic (no curve),
 * `string[]` literal names (all curved), `[...names, 0]` (none curved), `[...names, curvedNames]` (mixed). */
function addArrives(arrives, spec) {
  if (!spec) return;
  if (spec === 1) { arrives.any = arrives.anyCurved = true; return; }
  if (spec === 2) { arrives.any = true; return; }
  const last = spec.at(-1);
  const hasTail = last === 0 || Array.isArray(last);
  const end = hasTail ? spec.length - 1 : spec.length;
  for (let i = 0; i < end; i++) {
    arrives.names.add(spec[i]);
    if (!hasTail) arrives.curved.add(spec[i]);
  }
  if (Array.isArray(last)) for (const name of last) arrives.curved.add(name);
}

/** Preflight an `armRegion` descriptor (`mount.js`) without mutating DOM. */
function inspectArm(d) {
  const { a, b, arm, s, matched, bound, a0, a1, subject, ready, sh } = d;
  if (!b) return {};
  const untracked = Link.untracked ?? (f => f());
  const catchUp = Link.catchUp ?? (f => f());
  try {
    return untracked(() => {
      const want = ready ? catchUp(() => ready()).want : (() => {
        const v = subject(), w = (matched ? v != null : v) ? 0 : a1 ? 1 : -1;
        if (w === arm && matched && v != null) catchUp(() => Link.write(bound.n, v));
        return w;
      })();
      if (want === arm) return {};
      const hasArm = want === 0 ? !!a0 : want === 1 && !!a1;
      return {
        ranges: arm >= 0 ? [[a, b, false, hasArm]] : [],
        scopes: s ? [s] : [],
        arrives: hasArm ? (Link.sharedRegions ? (sh?.[want] ?? 0) : 1) : 0,
      };
    });
  } catch {
    return { trapped: true };
  }
}

/** Preflight an `each` descriptor (`mount.js`) without mutating DOM. */
function inspectEach(d) {
  const { a, b, rows, order, pure, list, key, prepared, sh, lazy } = d;
  if (!b) return {};
  // While this list still holds unadopted lazy SSR rows (`!r.s`), never write new item/index
  // values before its update adopts them (mount.js `each`), reading the server-rendered branch; fall back conservatively.
  if (lazy && [...rows.values()].some(r => !r.s)) return { ranges: [[a, b, false, false]], scopes: [], arrives: 1 };
  const untracked = Link.untracked ?? (f => f());
  const catchUp = Link.catchUp ?? (f => f());
  try {
    return untracked(() => {
      const rowArrives = Link.sharedRegions ? (sh ?? 0) : 1;
      if (prepared) {
        const res = catchUp(() => prepared());
        if (!res) return {};
        const { next, gone } = res;
        let adds = false;
        for (const k of next.keys()) if (!rows.has(k)) { adds = true; break; }
        return {
          ranges: [...gone.values()].map(r => [r.start, r.end, true, adds]),
          scopes: [...gone.values()].map(r => r.s).filter(Boolean),
          arrives: adds ? rowArrives : 0,
        };
      }
      const items = list();
      const keys = pure ? null : items.map((item, i) => key(() => item, () => i));
      const keyAt = i => (keys ? keys[i] : key(() => items[i], () => i));
      if (pure && order && items.length === order.length) {
        let i = 0;
        for (; i < items.length; i++) {
          const item = items[i], r = order[i];
          if (r.item.n.v === item) continue;
          if (rowKey(keyAt(i)) !== r.k) break;
          catchUp(() => Link.writeItem(r.item.n, item));
        }
        if (i === items.length) return {};
      }
      const next = new Map(), gone = new Map(rows), seen = new Map();
      let adds = false;
      for (let i = 0; i < items.length; i++) {
        const item = items[i], k = rowKey(keyAt(i), next, seen);
        const r = rows.get(k);
        if (r && !r.s?.gone) {
          gone.delete(k);
          catchUp(() => {
            if (!Object.is(r.item.n.v, item)) Link.writeItem(r.item.n, item);
            if (r.index.n.v !== i) Link.write(r.index.n, i);
          });
        } else {
          adds = true;
        }
        next.set(k, r ?? true);
      }
      return {
        ranges: [...gone.values()].map(r => [r.start, r.end, true, adds]),
        scopes: [...gone.values()].map(r => r.s).filter(Boolean),
        arrives: adds ? rowArrives : 0,
      };
    });
  } catch {
    return { trapped: true };
  }
}

function emptyArrives() {
  return { any: false, anyCurved: false, names: new Set(), curved: new Set() };
}

const isExcludedRoute = r => ['modal', 'popover'].includes(r.getAttribute('navigationPresentation')) || !!r.getAttribute('navigationSource');
const attrOf = (el, name, tabAttrs) => {
  const m = tabAttrs.get(el);
  return m?.has(name) ? m.get(name) : el.getAttribute(name);
};
const selectorOf = (el, tabAttrs) => ({
  key: attrOf(el, 'navigationKey', tabAttrs),
  visit: attrOf(el, 'data-exact-visit', tabAttrs),
});
/** Resolve which route in `list` `sel` selects, matching `routes.js` `selectIn`:
 * router-backed selectors prefer an exact `(navigationKey, data-exact-visit)` match before
 * falling back to an unvisited static route (`visit == null`). */
function selectRoute(list, sel, tabAttrs) {
  if (sel.key == null) return null;
  if (sel.visit != null) {
    return list.find(r => { const s = selectorOf(r, tabAttrs); return s.key === sel.key && s.visit === sel.visit; })
      ?? list.find(r => { const s = selectorOf(r, tabAttrs); return s.key === sel.key && s.visit == null; })
      ?? null;
  }
  return list.find(r => { const s = selectorOf(r, tabAttrs); return s.key === sel.key && s.visit == null; })
    ?? list.find(r => selectorOf(r, tabAttrs).key === sel.key)
    ?? null;
}

/** Whether `tabAttrs` switches one of `nav`'s own navigation tabs (matching `routes.js` `tabsOf`). */
function isNavTabSwitch(nav, tabAttrs) {
  for (const [el, attrs] of tabAttrs) {
    if (attrs.get('aria-selected') !== 'true' || el.getAttribute('aria-selected') === 'true') continue;
    const controls = el.getAttribute('aria-controls');
    if (el.getAttribute('role') !== 'tab' || !controls) continue;
    if (!nav.contains?.(el) || el.closest?.('[navigationKey]') !== nav) continue;
    if (typeof nav.querySelector === 'function') {
      const panel = nav.querySelector(`[role="tabpanel"][id="${CSS.escape(controls)}"]`);
      if (!panel || panel.closest?.('[navigationKey]') !== nav) continue;
    }
    return true;
  }
  return false;
}

/** Each `sharedElement` name held once by a rendered element in `route` (LLP 1013.004 D1). */
function uniqueRouteNamed(route) {
  if (!route) return new Map();
  const routeHidden = !!route.hasAttribute?.('data-exact-route-hidden') || route.style?.visibility === 'hidden';
  const canStyle = typeof getComputedStyle === 'function' && typeof Element === 'function';
  const visCache = new Map();
  const visible = el => {
    if (!el?.isConnected) return false;
    const chain = [];
    let ok = true;
    for (let p = el; p && p !== route; p = p.parentElement) {
      if (visCache.has(p)) { ok = visCache.get(p); break; }
      chain.push(p);
      if (p.hidden || p.hasAttribute?.('data-exiting') || p.hasAttribute?.('data-exact-route-hidden')
        || p.style?.display === 'none'
        || (p.style?.visibility === 'hidden' && !flightHidden.has(p))) { ok = false; break; }
      if (canStyle && p instanceof Element) {
        const cs = getComputedStyle(p);
        if (cs.display === 'none' || (!routeHidden && cs.visibility === 'hidden' && !flightHidden.has(p))) { ok = false; break; }
      }
    }
    for (const node of chain) visCache.set(node, ok);
    return ok;
  };
  const seen = new Map();
  const visit = el => {
    if (!visible(el)) return;
    const name = el.getAttribute('data-shared-element');
    if (!name) return;
    seen.set(name, seen.has(name) ? null : el);
  };
  if (route.matches?.(NAME)) visit(route);
  for (const el of route.querySelectorAll?.(NAME) ?? []) visit(el);
  const out = new Map();
  for (const [name, el] of seen) if (el) out.set(name, el);
  return out;
}

/** Inspect queued region effects top-down before `flush()` (without mutating the DOM) to find
 * the exact leaving ranges, leaving `[data-shared-element]` nodes that can pair, and pending
 * navigation/tab attribute updates. */
function inspect(queue, scrollIds) {
  const ranges = [];
  const leavingScopes = new Set();
  const arrives = emptyArrives();
  const raw = new Map();
  const counts = new Map();
  const tabAttrs = new Map();
  const visited = new Set();
  const todo = [];
  let cursor = 0;

  const addRaw = (el, name) => {
    if (name && !raw.has(el)) { raw.set(el, name); counts.set(name, (counts.get(name) ?? 0) + 1); }
  };

  const enqueue = () => {
    for (; cursor < queue.length; cursor++) {
      const n = queue[cursor];
      if (!visited.has(n) && (n.$r || n.$listPlan || n.$sharedProp || n.$scroll || n.$tabAttr)) todo.push(n);
    }
    if (todo.length > 1) todo.sort((a, b) => depthOf(a) - depthOf(b));
  };

  enqueue();
  while (todo.length) {
    const n = todo.shift();
    if (visited.has(n)) continue;
    visited.add(n);
    if (!effectDue(n) || doomed(n, leavingScopes)) continue;
    if (n.$sharedProp) {
      if (Array.isArray(n.$sharedProp)) {
        const [e, f] = n.$sharedProp;
        let v;
        try { v = (Link.untracked ?? (g => g()))(!globalThis.__exactProduction ? () => probe(f) : f); } catch { return { old: new Map(), ranges: [], tabAttrs: new Map(), arrives: emptyArrives() }; }
        const prev = e.isConnected ? e.getAttribute('data-shared-element') || null : null;
        const next = v == null ? null : String(v) || null;
        if (prev !== next) {
          if (prev) addRaw(e, prev);
          if (next) addArrives(arrives, [next]);
        }
      } else {
        arrives.any = arrives.anyCurved = true;
      }
      continue;
    }
    if (n.$tabAttr) {
      const [e, name, f] = n.$tabAttr;
      let v;
      try { v = (Link.untracked ?? (g => g()))(!globalThis.__exactProduction ? () => probe(f) : f); } catch { return { old: new Map(), ranges: [], tabAttrs: new Map(), arrives: emptyArrives() }; }
      let map = tabAttrs.get(e);
      if (!map) tabAttrs.set(e, (map = new Map()));
      map.set(name, v == null ? null : String(v));
      continue;
    }
    if (n.$scroll) {
      const sh = n.$scroll.$list?.sharedSpec?.();
      if (sh) addArrives(arrives, sh);
      continue;
    }
    let plan;
    if (n.$listPlan) {
      plan = n.$listPlan();
    } else {
      const desc = n.$r();
      if (Array.isArray(desc)) {
        ranges.push([desc[0], desc[1], false, false]);
        arrives.any = arrives.anyCurved = true;
        continue;
      }
      plan = 'arm' in desc ? inspectArm(desc) : 'rows' in desc ? inspectEach(desc) : desc;
    }
    if (plan.trapped) return { old: new Map(), ranges: [], tabAttrs: new Map(), arrives: emptyArrives() };
    if (plan.scopes) for (const s of plan.scopes) leavingScopes.add(s);
    if (plan.ranges) for (const r of plan.ranges) ranges.push(r);
    if (plan.arrives) addArrives(arrives, plan.arrives);
    if (cursor < queue.length) enqueue();
  }

  // A portal mover placed inside a leaving range is rescued unless its own declaration anchor leaves too.
  const rescued = (el, stop) => {
    for (let p = el; p && p !== stop; p = p.parentNode) {
      if (p.$portal && !inRanges(ranges, p.$portal.anchor)) return true;
    }
    return false;
  };
  const collectSubtree = rootEl => {
    if (!rootEl || rootEl.nodeType !== 1) return;
    if (rootEl.matches(NAME)) addRaw(rootEl, rootEl.getAttribute('data-shared-element'));
    for (const d of rootEl.querySelectorAll(NAME)) {
      if (!rescued(d, rootEl)) addRaw(d, d.getAttribute('data-shared-element'));
    }
  };
  for (const r of ranges) {
    forEachInRange(r, e => {
      if (e.nodeType === 8 && e.$portal) {
        collectSubtree(e.$portal.e);
        return;
      }
      if (e.nodeType !== 1) return;
      if (e.$portal && !inRanges(ranges, e.$portal.anchor)) return;
      collectSubtree(e);
    });
  }
  // Portal declarations nested inside elements of a leaving range also remove their movers.
  if (ranges.length) {
    for (const m of Link.portalMovers?.() ?? []) {
      if (inRanges(ranges, m.anchor)) collectSubtree(m.e);
    }
  }

  const old = new Map();
  if (raw.size) {
    if (!arrives.anyCurved) {
      for (const sh of Link.waitingShared?.(tabAttrs, r => inRanges(ranges, r)) ?? []) addArrives(arrives, sh);
      for (const sh of Link.listsShared?.(scrollIds) ?? []) addArrives(arrives, sh);
    }
    for (const [el, name] of raw) {
      if (counts.get(name) !== 1) continue;
      const canPair = curve(el)
        ? arrives.any || arrives.names.has(name)
        : arrives.anyCurved || arrives.curved.has(name);
      if (canPair) old.set(el, name);
    }
  }
  return { old, ranges, tabAttrs, arrives };
}

/** The single-route pop pending on `nav`, or `null` when this commit does not pop its eligible top route. */
function singlePop(nav, was, ranges, tabAttrs) {
  const top = was.at(-1), prev = was.at(-2);
  if (!top || !prev || isExcludedRoute(top) || was.slice(0, -1).some(r => inRanges(ranges, r))) return null;
  const navMap = tabAttrs.get(nav);
  const hasNavSel = !!(navMap?.has('navigationKey') || navMap?.has('data-exact-visit'));
  const topRange = findRange(ranges, top);
  const navSel = selectorOf(nav, tabAttrs);
  const topStatic = { key: top.getAttribute('navigationKey'), visit: top.getAttribute('data-exact-visit') };
  const popped = hasNavSel
    ? selectRoute(was, navSel, tabAttrs) === prev
      || (!!topRange && !topRange[3] && navSel.key != null && navSel.key === topStatic.key
        && (navSel.visit == null || topStatic.visit == null || navSel.visit === topStatic.visit))
    : !!topRange && !topRange[3];
  return popped ? { top, prev } : null;
}

/** Unique `sharedElement` elements in a leaving route that can pair across a single-route push or pop
 * on a mounted stack (LLP 1013.004 D1). */
function collectRouteOld(routes, ranges, tabAttrs, arrives, scrollIds) {
  const routeOld = new Map();
  let extraLoaded = false;
  const loadExtraArrives = () => {
    if (extraLoaded || arrives.any) return;
    extraLoaded = true;
    for (const sh of Link.waitingShared?.(tabAttrs, r => inRanges(ranges, r)) ?? []) addArrives(arrives, sh);
    for (const sh of Link.listsShared?.(scrollIds) ?? []) addArrives(arrives, sh);
  };
  for (const [nav, was] of routes) {
    const top = was.at(-1);
    if (!top || isNavTabSwitch(nav, tabAttrs)) continue;
    let target = null, isPop = false;
    const pop = singlePop(nav, was, ranges, tabAttrs);
    if (pop) {
      if (part(top, 'old') === 'none') continue;
      target = pop.prev;
      isPop = true;
    } else {
      const navMap = tabAttrs.get(nav);
      if (!navMap?.has('navigationKey') && !navMap?.has('data-exact-visit')) continue;
      const nextSel = selectorOf(nav, tabAttrs);
      if (nextSel.key == null || was.some(r => inRanges(ranges, r))) continue;
      const parent = top.parentElement;
      const siblings = parent?.children
        ? [...parent.children].filter(c => c.hasAttribute?.('navigationKey'))
        : was;
      const chosen = selectRoute(siblings, nextSel, tabAttrs);
      if (chosen && chosen !== top) {
        if (was.includes(chosen) || siblings.indexOf(chosen) < siblings.indexOf(top)) continue;
        target = chosen;
      } else if (chosen === top) {
        const topSel = selectorOf(top, tabAttrs);
        // If `top` matched only as a static unvisited fallback while a due range in `parent`
        // can mount an exact visited sibling, let the push capture and pair after flush.
        const staticFallback = nextSel.visit != null && topSel.visit == null
          && ranges.some(([a]) => a?.parentNode === parent || parent?.contains?.(a));
        if (!staticFallback) continue;
      }
      if (target && (isExcludedRoute(target) || part(target, 'new') === 'none')) continue;
    }
    const fromMap = uniqueRouteNamed(top);
    if (!fromMap.size) continue;
    loadExtraArrives();
    const toMap = target ? uniqueRouteNamed(target) : null;
    for (const [name, el] of fromMap) {
      const expectedTo = toMap?.get(name) ?? null;
      if (expectedTo || arrives.any || arrives.names.has(name)) {
        routeOld.set(el, { name, route: top, expectedTo: isPop ? expectedTo : null });
      }
    }
    // A portal mover living inside the leaving route can teleport to an unannotated target slot on the arriving route.
    for (const m of Link.portalMovers?.() ?? []) {
      const mover = m.e;
      if (!mover?.isConnected || !top.contains?.(mover)) continue;
      const include = n => {
        const name = n.getAttribute('data-shared-element');
        if (name && fromMap.get(name) === n && !routeOld.has(n)) routeOld.set(n, { name, route: top, expectedTo: null });
      };
      if (mover.matches?.(NAME)) include(mover);
      for (const d of mover.querySelectorAll?.(NAME) ?? []) include(d);
    }
  }
  return routeOld;
}

/** The top route of each root whose declared exit will play on this commit's pop. */
function collectExits(routes, ranges, tabAttrs) {
  const exits = new Map();
  for (const [nav, was] of routes) {
    const pop = singlePop(nav, was, ranges, tabAttrs);
    if (pop && plays(part(pop.top, 'old'))) exits.set(pop.top, ident());
  }
  return exits;
}

/** A `-exact-layout-transition` as the group's duration, delay and timing
 * function. The row is carried as the host writes it: times in
 * milliseconds without a unit (`300 0 ease`), or with one as authored, its
 * words in any ASCII case (motion/src/word.rs). */
export function curve(el) {
  const text = el?.style.getPropertyValue('--exact-layout-transition').trim().replace(/[A-Z]+/g, c => c.toLowerCase());
  if (!text || text === 'none') return null;
  const decl = text.split(/,(?![^(]*\))/).pop().trim(); // the last declaration; an easing's commas are inside it
  const times = [];
  let timing = 'ease';
  for (const t of decl.match(/(?:cubic-bezier|steps|linear)\([^)]*\)|\S+/g) ?? []) {
    const ms = /^(-?[\d.]+)(ms|s)?$/.exec(t);
    if (ms) { times.push(+ms[1] * (ms[2] === 's' ? 1000 : 1)); continue; }
    if (t !== 'all') timing = t;
  }
  return times[0] > 0 ? { duration: times[0], delay: times[1] ?? 0, timing } : null;
}

function ident() { return `exact-se-${++serial}`; }

const PARTS = { new: '--exact-view-transition-new', old: '--exact-view-transition-old' };
/** A route's entrance or exit (LLP 1013.001 D1): its `animation` as CSS, `none` (the author's cut), or '' when it
 * declares none. */
const part = (route, which) => route.style.getPropertyValue(PARTS[which]).trim();
const plays = css => css !== '' && css !== 'none';

/** Single-route pushes and pops between two `shownStacks` (LLP 1013.001 D2), flagging excluded presentations. */
function allRouteChanges(before, after) {
  const out = [];
  for (const [nav, was] of before) {
    const now = after.get(nav) ?? [];
    let change = null;
    if (was.length && now.length === was.length + 1 && was.every((r, i) => now[i] === r)) change = { owner: now.at(-1), beneath: was.at(-1), which: 'new' };
    else if (now.length && was.length === now.length + 1 && now.every((r, i) => was[i] === r)) change = { owner: was.at(-1), beneath: now.at(-1), which: 'old' };
    if (!change) continue;
    const excluded = isExcludedRoute(change.owner);
    out.push({ ...change, excluded, css: excluded ? '' : part(change.owner, change.which) });
  }
  return out;
}

/** The eligible route changes between two `shownStacks` (LLP 1013.001 D2): at each root, one route pushed onto the
 * selected stack or popped off it, never a sheet's or a zoom's. A tab switch or a swap changes the stack otherwise. */
const routeChanges = (before, after) => allRouteChanges(before, after).filter(c => !c.excluded);

/** Holds `inflight.n` and `exact.viewTransition()` until both `t.ready` settles and the deferred tails have run. */
function defer(tails, inflight, run, isFade = false, initialAfter = []) {
  const ownPending = (pending = Object.assign(tails, { after: [...initialAfter], isFade, draining: false, handoff: null }));
  let drained = false, readyDone = false, held = true, superseded = false, resolveDrain, resolveHandoff;
  const drainedPromise = new Promise(r => { resolveDrain = r; });
  const handoffPromise = new Promise(r => { resolveHandoff = r; });
  const releaseInflight = () => {
    if (held && drained && readyDone) {
      held = false;
      inflight.n--;
    }
  };
  inflight.n++;
  const drain = () => {
    if (pending !== ownPending || drained) return;
    ownPending.draining = true;
    const list = ownPending;
    let firstErr, threw = false, idx = 0;
    const fail = err => { if (!threw) { firstErr = err; threw = true; } else console.error(err); };
    try {
      // Keep `pending === list` while draining so reentrant cuts queue at the back
      // in FIFO order instead of overtaking already-queued tails, while a reentrant
      // fade promotion moves `pending` off `list` and carries remaining tails forward.
      while (list.length) {
        const item = list.shift();
        try {
          run(item, idx++);
        } catch (err) {
          fail(err);
        }
        if (pending !== list) break;
      }
    } finally {
      if (pending === list) pending = null;
      try {
        for (const f of list) if (!f.ran) { try { f.release(); } catch (err) { fail(err); } }
        for (const f of list.after) { try { f(); } catch (err) { fail(err); } }
      } finally {
        drained = true;
        resolveDrain();
        releaseInflight();
      }
    }
    if (threw) throw firstErr;
  };
  const onHandoff = cleanup => {
    ownPending.handoff = () => {
      superseded = true;
      try { cleanup(); } catch (err) { console.error(err); }
      drained = true;
      resolveDrain();
      resolveHandoff();
      readyDone = true;
      releaseInflight();
    };
  };
  const settleReady = (t, after) => {
    let ownReady;
    const ready = (ownReady = Promise.race([t.ready, handoffPromise])
      .then(() => {
        for (const f of after ?? []) {
          if (superseded || Link.poisoned?.()) break;
          try { f(); } catch (err) { console.error(err); }
        }
      }, () => {})
      .then(() => drainedPromise)
      .finally(() => { readyDone = true; releaseInflight(); })
      .then(() => (latestReady !== ownReady ? latestReady : undefined)));
    latestReady = ready;
    (globalThis.exact ??= {}).viewTransition = () => latestReady;
  };
  const abort = () => { try { drain(); } finally { readyDone = true; releaseInflight(); } };
  ownPending.finishNow = abort;
  const fallback = () => { try { drain(); } catch (e) { console.error(e); } };
  return { drain, onHandoff, settleReady, abort, fallback, pending: ownPending };
}

/** A DOM default can only be canceled during dispatch. Publish the waiting tree without its animation. */
function finishPending() {
  const tree = pending;
  if (!tree?.finishNow || tree.draining) return false;
  ++transitionId;
  stopActive();
  tree.finishNow();
  return true;
}

let Runtime;
export function installContinuations(runtime) {
  Runtime = runtime;
}

const INPUT_LIMIT = 4096;
const heldInputs = [];
let drainingInputs = false, drainScheduled = false;
export let replayCutoff = null;

export function forgetInputs() {
  for (const item of heldInputs.splice(0)) {
    Runtime.inflight.n--;
    item.pressed?.release();
  }
}
export function wakeInputs() {
  if (!heldInputs.length || drainScheduled || drainingInputs || Link.poisoned() || Link.mutationHeld?.(heldInputs[0].to)) return;
  drainScheduled = true;
  queueMicrotask(() => {
    drainScheduled = false;
    drainInputs(false);
  });
}
function readyInput(to, advance, synchronous) {
  for (let steps = 0; steps < INPUT_LIMIT && !Link.poisoned(); steps++) {
    advance();
    if (Link.poisoned()) return false;
    if (!Link.mutationHeld?.(to)) return true;
    if (!synchronous || !finishPending()) return false;
  }
  return false;
}
function drainInputs(synchronous) {
  if (!heldInputs.length) return true;
  if (drainingInputs || Runtime.busy()) return false;
  drainingInputs = true;
  try {
    // Work due for an older input cannot cancel the event that caused this drain.
    Runtime.withoutEvent(() => {
      for (let steps = 0; steps < INPUT_LIMIT && heldInputs.length && !Link.poisoned(); steps++) {
        const item = heldInputs[0];
        const { to, advance, deliver, after, pressed } = item;
        if (!readyInput(to, advance, synchronous) || heldInputs[0] !== item) break;
        heldInputs.shift();
        Runtime.inflight.n--;
        replayCutoff = to;
        try {
          within(pressed, () => {
            const result = deliver(true);
            after?.(result);
          });
        } finally {
          replayCutoff = null;
        }
      }
    });
  } finally {
    drainingInputs = false;
    wakeInputs();
  }
  return !heldInputs.length && !Link.poisoned();
}

/** A cancellable handler needs its DOM dispatch; older inputs must finish first. */
export function dispatchInput(to, synchronous, advance, deliver, after) {
  if (Link.poisoned()) return deliver(false);
  const nested = replayCutoff != null;
  if (synchronous) {
    if ((nested || drainInputs(true)) && readyInput(to, advance, true)) return deliver(false);
    if (!Link.poisoned()) Runtime.say('refused input: a mutation awaits a deferred tree update');
    return false;
  }
  if ((nested || !heldInputs.length) && readyInput(to, advance, false)) return deliver(false);
  if (Link.poisoned()) return false;
  if (heldInputs.length >= INPUT_LIMIT) {
    Runtime.say('refused input: held input queue is full (4096)');
    return false;
  }
  heldInputs.push({ to, advance, deliver, after, pressed: hold() });
  Runtime.inflight.n++;
  wakeInputs();
  return Runtime.deferred;
}

/** Whether `owner` is still the visible active top route of a shown stack under `root`. */
function stillTop(root, owner) {
  if (!root || !owner.isConnected) return false;
  for (let el = owner; el && el !== root; el = el.parentElement) {
    if (el.hidden || el.getAttribute?.('aria-hidden') === 'true'
      || el.style?.visibility === 'hidden' || el.style?.display === 'none') return false;
  }
  for (const stack of shownStacks(root).values()) if (stack.at(-1) === owner) return true;
  return false;
}

/** After a commit's flush that needed no transition: a push whose route declares its entrance plays it, in a
 * transition started now. */
function entrance(before, root, inflight, after) {
  if (pending || Link.poisoned?.()) return;
  const change = routeChanges(before, shownStacks(root)).find(c => c.which === 'new' && plays(c.css));
  if (!change) return;
  stopActive();
  const myId = ++transitionId;
  const id = ident(), { owner } = change;
  const release = holdRoutes(change.beneath, owner);
  // Route projection can synchronously dispatch blur and reenter the runtime (including a tab cut).
  if (transitionId !== myId || pending || Link.poisoned?.() || !stillTop(root, owner)) {
    try { release(); } catch (err) { console.error(err); }
    return;
  }
  let released = false, entered = false;
  const undo = () => {
    if (owner.style.viewTransitionName === id) owner.style.viewTransitionName = '';
    if (!released) { released = true; try { release(); } catch (err) { console.error(err); } }
    if (style && transitionId === myId && !running) style.textContent = '';
  };
  style ??= document.head.appendChild(document.createElement('style'));
  style.textContent = `:root{view-transition-name:none}::view-transition-new(${id}){animation:${change.css}}`;
  const d = defer([], inflight, f => f());
  d.pending.capturedOld = new Set();
  d.pending.capturedRouteOld = new Map();
  d.pending.capturedExits = new Set();
  d.pending.scrollIds = [];
  let t;
  d.onHandoff(() => {
    if (running === t) { running = null; stopRunning = null; runningRoutes = []; }
    undo();
    try { t?.skipTransition(); } catch {}
  });
  try {
    t = document.startViewTransition(() => {
      d.drain();
      if (transitionId !== myId || Link.poisoned?.() || !stillTop(root, owner)) { undo(); return; }
      owner.style.viewTransitionName = id;
      entered = true;
    });
  } catch {
    undo();
    d.abort();
    return;
  }
  running = t;
  stopRunning = undo;
  runningRoutes = [owner];
  const clean = () => {
    if (running === t) { running = null; stopRunning = null; runningRoutes = []; }
    undo();
    d.fallback();
  };
  d.settleReady(t, after);
  t.updateCallbackDone.then(() => { if (!entered) t.skipTransition(); }, d.fallback);
  t.finished.then(clean, clean);
}

/** `startViewTransition()` (LLP 1013.003): the commit's tree update `runs` inside a transition of the whole page, the
 * root's own cross-fade as the browser plays it; its pushes and pops play nothing of their own. */
function crossFade(runs, inflight, after, initialAfter = []) {
  stopActive();
  ++transitionId;
  // the root takes part again: the other transitions here leave it unnamed
  if (style) style.textContent = '';
  const list = Array.isArray(runs) ? runs : [runs];
  const d = defer(list, inflight, f => f(), true, initialAfter);
  let t;
  try {
    t = document.startViewTransition(() => {
      d.drain();
    });
  } catch {
    d.abort();
    return true;
  }
  running = t;
  stopRunning = null;
  runningRoutes = [];
  d.settleReady(t, after);
  const clean = () => { if (running === t) { running = null; stopRunning = null; runningRoutes = []; } d.fallback(); };
  t.updateCallbackDone.then(null, d.fallback);
  t.finished.then(clean, clean);
  return true;
}

function startShared(tails, old, routeOld, exits, root, routes, inflight, after, initialAfter = [], scrollIds = []) {
  // End any active transition synchronously before inspecting DOM so flight-hidden leavers are restored.
  stopActive();
  const before = new Map([...document.querySelectorAll(NAME)].map(e => [e, e.getAttribute('data-shared-element')])); // an arriver did not already hold this name
  const oldRouteOf = new Map();
  for (const el of old.keys()) {
    for (const was of routes.values()) {
      const top = was.at(-1);
      if (top && (el === top || top.contains?.(el))) { oldRouteOf.set(el, top); break; }
    }
  }
  const myId = ++transitionId;
  // Every candidate is captured under its own name; which ones left, and
  // whether a name left once and arrived once, is known after the flush.
  const ids = new Map(), curves = new Map(); // element → ident, its curve
  const captureEl = el => {
    if (ids.has(el)) return ids.get(el);
    const id = ident();
    ids.set(el, id);
    curves.set(el, curve(el));
    el.style.viewTransitionName = id;
    return id;
  };
  for (const el of old.keys()) captureEl(el);
  for (const el of routeOld.keys()) captureEl(el);
  // Reuse the captured name when a popped route root also carries `sharedElement`.
  for (const [el, id] of exits) {
    if (ids.has(el)) exits.set(el, ids.get(el));
    else el.style.viewTransitionName = id;
  }
  // Its own names only: a transition skipped by the next must not clear the
  // names the next just gave.
  const own = new Set([...ids.values(), ...exits.values()]);
  // Only the pairs move: the root and unpaired leavers are not shown.
  style ??= document.head.appendChild(document.createElement('style'));
  style.textContent = ':root{view-transition-name:none}';
  let paired = false, routed = false, result = true;
  const d = defer(tails, inflight, (f, i) => {
    const r = f();
    if (i === 0) result = r;
  }, false, initialAfter);
  d.pending.capturedOld = new Set(old.keys());
  d.pending.capturedRouteOld = new Map(routeOld);
  d.pending.capturedExits = new Set(exits.keys());
  d.pending.scrollIds = [...scrollIds];
  const rules = [], named = [...new Set([...ids.keys(), ...exits.keys()])], visRestores = [], releases = [];
  const undoNames = () => {
    for (const el of named) if (own.has(el.style.viewTransitionName)) el.style.viewTransitionName = '';
    for (const restore of visRestores.splice(0)) { try { restore(); } catch (err) { console.error(err); } }
    for (const release of releases.splice(0)) { try { release(); } catch (err) { console.error(err); } }
    if (style && transitionId === myId && !running) style.textContent = '';
  };
  let t;
  d.onHandoff(() => {
    if (running === t) { running = null; stopRunning = null; runningRoutes = []; }
    undoNames();
    try { t?.skipTransition(); } catch {}
  });
  try {
    t = document.startViewTransition(() => {
    d.drain();
    // A tail (or queued fade handoff) may have started a newer transition or poisoned
    // the runner while draining; do not overwrite its stylesheet, names, or route holds.
    if (transitionId !== myId || Link.poisoned?.()) { undoNames(); return; }
    const allChanges = root ? allRouteChanges(routes, shownStacks(root)) : [];
    const changes = allChanges.filter(c => !c.excluded);
    const boundaries = allChanges.map(c => ({
      leaving: c.which === 'new' ? c.beneath : c.owner,
      arriving: c.which === 'new' ? c.owner : c.beneath,
    }));
    const clearOld = [], applyPairs = [], targets = [];
    const pairedOld = new Set(), claimedTo = new Map(), routePairedNames = new Set();
    const recordPair = (el, to, id, ghost, cCurve, { hideInVisible = false, zTop = false } = {}) => {
      clearOld.push(() => {
        if (el === to) return;
        if (ghost === el) el.remove();
        else if (ghost) {
          el.style.viewTransitionName = '';
          el.style.visibility = 'hidden';
        } else if (el.isConnected) {
          el.style.viewTransitionName = '';
          if (hideInVisible) {
            const prevVis = el.style.visibility;
            el.style.visibility = 'hidden';
            flightHidden.add(el);
            visRestores.push(() => {
              flightHidden.delete(el);
              if (el.style.visibility === 'hidden') el.style.visibility = prevVis;
            });
          }
        }
      });
      applyPairs.push(() => {
        to.style.viewTransitionName = id;
        if (!named.includes(to)) named.push(to);
        to.scrollIntoView?.({ block: 'nearest', inline: 'nearest', behavior: 'instant' });
      });
      rules.push(`::view-transition-group(${id}),::view-transition-old(${id}),::view-transition-new(${id}){animation-duration:${cCurve.duration}ms;animation-delay:${cCurve.delay}ms;animation-timing-function:${cCurve.timing}}${zTop ? `::view-transition-group(${id}){z-index:1}` : ''}`);
      paired = true;
    };
    const heldBeneath = new Set(
      changes.filter(c => c.which === 'new' && plays(c.css) && stillTop(root, c.owner)).map(c => c.beneath),
    );
    // Cross-route shared elements (LLP 1013.004 D1): each name held once by the
    // leaving route and once by the arriving route flies across the push or pop,
    // taking precedence over any in-commit handoff of the same name.
    for (const c of changes) {
      if (c.css === 'none') continue;
      const leaving = c.which === 'new' ? c.beneath : c.owner;
      const arriving = c.which === 'new' ? c.owner : c.beneath;
      if (!stillTop(root, arriving)) continue;
      const toMap = uniqueRouteNamed(arriving);
      if (!toMap.size) continue;
      const leavingVisible = heldBeneath.has(leaving) || (leaving.isConnected && !leaving.hasAttribute?.('data-exact-route-hidden'));
      for (const [el, info] of routeOld) {
        if (info.route !== leaving || pairedOld.has(el)) continue;
        const to = toMap.get(info.name);
        if (!to || claimedTo.has(to)) continue;
        if (info.expectedTo && info.expectedTo !== to && info.expectedTo.isConnected) continue;
        const id = ids.get(el);
        const cCurve = curve(to) ?? curves.get(el) ?? DEFAULT_ROUTE_FLIGHT;
        pairedOld.add(el);
        claimedTo.set(to, id);
        routePairedNames.add(info.name);
        targets.push(arriving);
        const ghost = el.isConnected ? el.closest?.('[data-exiting]') : null;
        recordPair(el, to, id, ghost, cCurve, { hideInVisible: leavingVisible && el !== leaving, zTop: true });
      }
    }
    // In-commit handoffs: leavers that left their region or list pair with newly arrived holders,
    // never crossing a route-change boundary or duplicating a route-paired name.
    const gone = new Map();
    for (const [el, name] of old) {
      if (pairedOld.has(el)) continue;
      const ghost = el.isConnected ? el.closest('[data-exiting]') : null;
      if (el.isConnected && !ghost && el.getAttribute('data-shared-element') === name) { rules.push(`::view-transition-group(${ids.get(el)}),::view-transition-old(${ids.get(el)}),::view-transition-new(${ids.get(el)}){animation:none}`); continue; }
      gone.set(name, [...(gone.get(name) ?? []), [el, ghost]]);
    }
    for (const [name, left] of gone) {
      const arrivers = routePairedNames.has(name)
        ? []
        : [...document.querySelectorAll(`[data-shared-element="${CSS.escape(name)}"]`)].filter(e => before.get(e) !== name && !claimedTo.has(e));
      const [el, ghost] = left[0];
      const candidate = left.length === 1 && arrivers.length === 1 ? arrivers[0] : null;
      const fromRoute = oldRouteOf.get(el);
      const crossesRoute = candidate && fromRoute && boundaries.some(b => b.leaving === fromRoute && (b.arriving === candidate || b.arriving.contains?.(candidate)));
      const to = crossesRoute ? null : candidate;
      const c = to && (curve(to) ?? curves.get(el));
      if (!c) {
        for (const [e, g] of left) {
          if (exits.has(e)) continue;
          if (e.isConnected && !g) e.style.viewTransitionName = '';
          rules.push(`::view-transition-group(${ids.get(e)}){display:none}`);
        }
        continue;
      }
      recordPair(el, to, ids.get(el), ghost, c);
    }
    for (const el of routeOld.keys()) {
      if (pairedOld.has(el) || old.has(el) || exits.has(el)) continue;
      clearOld.push(() => { if (el.isConnected) el.style.viewTransitionName = ''; });
      rules.push(`::view-transition-group(${ids.get(el)}){display:none}`);
    }
    for (const [el, id] of exits) {
      // A popped route is in the old state alone, and plays its exit there.
      const popped = changes.find(c => c.which === 'old' && c.owner === el);
      if (el.isConnected && !pairedOld.has(el)) el.style.viewTransitionName = '';
      if (popped && plays(popped.css)) {
        rules.push(`::view-transition-old(${id}){animation:${popped.css}}`);
        targets.push(popped.beneath);
        routed = true;
      } else if (!pairedOld.has(el)) {
        rules.push(`::view-transition-group(${id}){display:none}`);
      }
    }
    for (const c of changes.filter(c => c.which === 'new' && plays(c.css) && stillTop(root, c.owner))) {
      const existingId = claimedTo.get(c.owner);
      const id = existingId ?? ident();
      if (!existingId) {
        c.owner.style.viewTransitionName = id;
        named.push(c.owner);
        own.add(id);
      }
      releases.push(holdRoutes(c.beneath, c.owner));
      // Route projection can synchronously dispatch blur and switch tabs or start a newer transition.
      if (transitionId !== myId || Link.poisoned?.() || !stillTop(root, c.owner)) { paired = routed = false; undoNames(); return; }
      rules.push(`::view-transition-new(${id}){animation:${c.css}}`);
      targets.push(c.owner);
      routed = true;
    }
    if (transitionId !== myId || Link.poisoned?.()) { paired = routed = false; undoNames(); return; }
    for (const clear of clearOld) clear();
    for (const applyPair of applyPairs) applyPair();
    runningRoutes = targets;
    style.textContent = `:root{view-transition-name:none}${rules.join('')}`;
    });
  } catch {
    undoNames();
    d.abort();
    return result;
  }
  running = t;
  stopRunning = undoNames;
  const clean = () => {
    if (running === t) { running = null; stopRunning = null; runningRoutes = []; }
    undoNames();
    d.fallback();
  };
  t.updateCallbackDone.then(() => { if (!paired && !routed && running === t) stopActive(); }, d.fallback);
  // Its animations exist once it is ready: what runs after a commit's tree
  // (the agent's clock registers and seeks them) runs again then. The agent
  // waits for that before it moves the clock (agent.js).
  d.settleReady(t, after);
  t.finished.then(clean, clean);
  return result;
}

/** Run a commit's tree update `tail`, inside a view transition when its
 * flush may hand a name on. Returns what `tail` returns, or true when it
 * waits for the browser. */
export function commit(tail, queue, inflight, after, fade, scrollIds = []) {
  // A deferred tree update keeps the press that caused it (focus.js), so a field it mounts may still
  // take the focus from the pressed control.
  // A tool call waits for its commit's deferred update, whose commands are the call's (calls.js).
  const deferred = () => {
    const held = hold(), call = { id: Link.Invocation.id }, run = () => { run.ran = true; Link.Invocation.pending.delete(call); return within(held, tail); };
    Link.Invocation.pending.add(call);
    run.release = () => { Link.Invocation.pending.delete(call); held?.release(); tail.unrun?.(); };
    return run;
  };
  if (pending) {
    if (fade && !pending.isFade) {
      // Promote an unrun non-fade transition (whose `:root` was excluded from its old snapshot)
      // into a whole-page cross-fade carrying every waiting tail and afterCommit hook.
      // Hold `pending` as a temporary fade queue across `handoff()` so ANY reentrant commit
      // triggered by route-hold release (cut, shared, or fade) queues in FIFO order instead
      // of flushing DOM writes prematurely or overwriting `pending`.
      const next = deferred();
      const staging = [];
      staging.after = [];
      staging.isFade = true;
      const oldPending = pending;
      const oldTails = oldPending.splice(0);
      const oldAfter = oldPending.after.splice(0);
      pending = staging;
      oldPending.handoff?.();
      const reentered = staging.splice(0);
      const reenteredAfter = staging.after.splice(0);
      pending = null;
      return crossFade([...oldTails, next, ...reentered], inflight, after, [...oldAfter, ...reenteredAfter]);
    }
    if (!fade && !pending.isFade && !pending.draining && pending.capturedOld && (queue.length || scrollIds.length)) {
      // A second commit arriving before the pending transition flushes may remove additional
      // shared elements or routes that were not captured in the first old-state snapshot.
      const allScrollIds = [...(pending.scrollIds ?? []), ...scrollIds];
      const root = document.getElementById('exact-root');
      const routes = root ? shownStacks(root) : new Map();
      const { old, ranges, tabAttrs, arrives } = inspect(queue, allScrollIds);
      const routeOld = collectRouteOld(routes, ranges, tabAttrs, arrives, allScrollIds);
      const exits = collectExits(routes, ranges, tabAttrs);
      const prevRouteOld = pending.capturedRouteOld ?? new Map();
      const hasNew =
        [...old.keys()].some(el => !pending.capturedOld.has(el)) ||
        [...routeOld.keys()].some(el => !prevRouteOld.has(el)) ||
        [...exits.keys()].some(el => !pending.capturedExits.has(el));
      if (hasNew) {
        const mergedRouteOld = new Map([...prevRouteOld, ...routeOld]);
        const next = deferred();
        const oldPending = pending;
        // Stage older work ahead of `handoff()` so a reentrant fade inherits it in FIFO order.
        const staging = [...oldPending.splice(0), next];
        staging.after = oldPending.after.splice(0);
        staging.isFade = false;
        pending = staging;
        oldPending.handoff?.();
        if (pending !== staging) return true;
        const allTails = staging.splice(0);
        const allAfter = staging.after.splice(0);
        pending = null;
        return startShared(allTails, old, mergedRouteOld, exits, root, routes, inflight, after, allAfter, allScrollIds);
      }
      if (scrollIds.length) pending.scrollIds = allScrollIds;
    }
    pending.push(deferred());
    return true;
  }
  // Under reduce motion every change cuts (LLP 1013.000 D7, LLP 1013.001 D6).
  if (typeof document.startViewTransition !== 'function' || matchMedia('(prefers-reduced-motion: reduce)').matches) {
    if (running) stopActive();
    return tail();
  }
  if (fade) return crossFade(deferred(), inflight, after);
  const root = document.getElementById('exact-root');
  const routes = root ? shownStacks(root) : new Map();
  const { old, ranges, tabAttrs, arrives } = inspect(queue, scrollIds);
  const routeOld = collectRouteOld(routes, ranges, tabAttrs, arrives, scrollIds);
  const exits = collectExits(routes, ranges, tabAttrs);
  if (!old.size && !routeOld.size && !exits.size) {
    const result = tail();
    if (running && runningRoutes.length && root && runningRoutes.some(r => !stillTop(root, r))) stopActive();
    if (root && !pending) entrance(routes, root, inflight, after);
    return result;
  }
  return startShared([deferred()], old, routeOld, exits, root, routes, inflight, after, [], scrollIds);
}
