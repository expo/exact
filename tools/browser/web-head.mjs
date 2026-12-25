import { posix } from "node:path";

import { webRequestURL } from "./origin.mjs";

// Exact's own files at the site's root: the JS target's entry, the wasm target's glue, its document glue, its
// navigation module, audio session entry and wasm. An entry may neither load nor preload one again.
const OWN_FILES = new Set(['app.js', 'glue.js', 'document-glue.js', 'navigation.js', 'audio-session.js', 'app.wasm']);

// Whether a URL names one: resolved as the browser resolves it against the shells' `<base href="/">` at the app's
// origin (`app.origin`, else a stand-in no other URL names), so a relative URL, a protocol-relative one and one that
// names the origin whole are all the site's own; then as host/web/serve.mjs `treeFile` answers the path the page
// sends: one its `webRequestURL` takes, decoded and resolved as a file's path (`%2f` a separator, a repeated or
// trailing one dropped, dot segments resolved). Its case is kept, since a host may tell `App.js` from `app.js`.
const STAND_IN = 'https://assets.invalid/', SERVED = new URL('http://exact.invalid').origin;

const ownFile = (url, origin) => {
  const base = URL.canParse('/', origin ?? '') ? new URL('/', origin) : new URL(STAND_IN);
  if (typeof url !== 'string' || !URL.canParse(url, base)) return false;
  const asked = new URL(url, base), served = asked.origin === base.origin && webRequestURL(asked.pathname);
  if (!served || served.origin !== SERVED) return false;
  let path;
  try { path = decodeURIComponent(served.pathname); } catch { return false; }
  return OWN_FILES.has(posix.resolve('/', '.' + path).slice(1));
};

// A `rel`'s tokens: HTML reads it as a set of space-separated, ASCII case-insensitive keywords.
const rels = (a) => typeof a.rel === 'string' ? a.rel.toLowerCase().split(/[\t\n\f\r ]+/).filter(Boolean) : [];

const folded = (value) => typeof value === 'string' ? value.trim().toLowerCase() : value;

/** What Exact writes into a page's head itself, or reads there, which `host.web.head` may not write again, since a
 * second one conflicts with it or is read in its place: each a test of the entry's attributes (names in lower case,
 * `true` as ''), with where Exact's comes from. Values are folded to lower case where HTML matches them so (`rel`, a
 * MIME type, a meta's `name` or `property`), and a URL's are not. */
const OWN_HEAD = [
  ['meta', (a) => a.charset !== undefined || folded(a.name) === 'viewport', 'the web build'],
  ['meta', (a) => /^(description|robots|twitter:.*)$/.test(folded(a.name)) || /^og:/.test(folded(a.property)), 'the Contract `head` element'],
  ['meta', (a) => folded(a.name) === 'theme-color', "app.json's theme_color"],
  // Which the renderers read as the page's fixed scheme (host/web-js/render.mjs `fixedScheme`).
  ['meta', (a) => folded(a.name) === 'color-scheme', "app.json's userInterfaceStyle"],
  // `exact-native` (the page's native modules) and `exact-dev-generation` (the dev loop's build), which the runtime reads.
  ['meta', (a) => folded(a.name)?.startsWith('exact-'), 'the web build'],
  ['link', (a) => rels(a).includes('canonical'), 'the Contract `head` element'],
  ['link', (a) => rels(a).some((rel) => rel === 'icon' || rel === 'manifest'), "app.json's icons and the web build's manifest.json"],
  ['link', (a, origin) => rels(a).some((rel) => rel === 'preload' || rel === 'modulepreload') && ownFile(a.href, origin), 'the web build'],
  ['script', (a, origin) => ownFile(a.src, origin), 'the web build, which loads it once'],
  // `application/vnd.exact.checkpoint` and the other types of Exact's own data, which the runtime reads from the first
  // such element in the document (the renderers' checkpoint; the wasm target's `alternate` envelope link).
  ['script', (a) => folded(a.type)?.startsWith('application/vnd.exact.'), 'the renderers'],
  ['link', (a) => folded(a.type)?.startsWith('application/vnd.exact.'), 'the web build'],
];

/** Why each of `host.web.head`'s entries cannot be written, naming the entry (LLP 1048.000 D3): what `readManifest`
 * says in place of the schema's, whose alternatives say only that an entry fits none. An attribute's name is an XML
 * name in ASCII, as `setAttribute` takes and the HTML tokenizer reads whole; one name twice, in any case, is refused. */
export function webHeadProblems(manifest) {
  const head = manifest.host?.web?.head;
  if (head === undefined) return [];
  if (!Array.isArray(head)) return ['host.web.head: expected a list of tags'];
  let moduleSeen = false;
  return head.flatMap((entry, i) => {
    const at = `host.web.head[${i}]`, keys = entry && typeof entry === 'object' && !Array.isArray(entry) ? Object.keys(entry) : null;
    if (keys?.length !== 1) return [`${at}: ${JSON.stringify(entry)} is not one tag; use script, style, link or meta`];
    const [tag] = keys, attrs = entry[tag];
    if (!['script', 'style', 'link', 'meta'].includes(tag)) return [`${at}: ${tag} is not a tag the head takes (script, style, link, meta)`];
    if (!attrs || typeof attrs !== 'object' || Array.isArray(attrs)) return [`${at}.${tag}: expected an object of attributes`];
    const said = Object.create(null);
    const problems = Object.entries(attrs).flatMap(([name, value]) => {
      if (name === 'text') {
        if (tag === 'script' && value && typeof value === 'object') return [];
        if (!['script', 'style'].includes(tag) || typeof value !== 'string') return [`${at}.${tag}.text: use text for script or style`];
        if (/<!--|<\/script|\0/i.test(value) || tag === 'style' && /<\/style/i.test(value)) {
          return [`${at}.${tag}.text: escape the opening < of comments and closing tags and remove null characters`];
        }
        return [];
      }
      if (!/^[A-Za-z_:][A-Za-z0-9_:.-]*$/.test(name)) return [`${at}.${tag}: ${JSON.stringify(name)} is not an attribute name`];
      const lower = name.toLowerCase();
      if (Object.hasOwn(said, lower)) return [`${at}.${tag}: ${JSON.stringify(name)} is the attribute ${JSON.stringify(lower)} again`];
      said[lower] = typeof value === 'string' ? value : value === true ? '' : undefined;
      return typeof value !== 'string' && value !== true ? [`${at}.${tag}.${name}: ${JSON.stringify(value)}; an attribute is a string, or true for a bare one such as async`] : [];
    });
    if (tag === 'meta' && Object.hasOwn(said, 'http-equiv')) problems.push(`${at}: remove http-equiv. Exact sets the policy and a second one can only narrow it. Use host.web.csp`);
    if (tag === 'script') {
      if (folded(said.type) === 'importmap' && (moduleSeen || Object.hasOwn(said, 'src'))) problems.push(`${at}: put inline importmap text before every module script`);
      moduleSeen ||= folded(said.type) === 'module';
    }
    for (const [own, writes, from] of OWN_HEAD) if (own === tag && writes(said, manifest.app?.origin)) problems.push(`${at}: Exact writes this ${tag} itself, from ${from}`);
    return problems;
  });
}

export function webHead(manifest) {
  const problems = webHeadProblems(manifest);
  if (problems.length) throw new Error(`app.json:\n  ${problems.join('\n  ')}`);
  const escape = (value) => value.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  return (manifest.host?.web?.head ?? []).map((entry) => {
    const [[tag, { text, ...attrs }]] = Object.entries(entry);
    const open = `<${tag}${Object.entries(attrs).map(([name, value]) => value === true ? ` ${name}` : ` ${name}="${escape(value)}"`).join('')}>`;
    return tag === 'script' || tag === 'style' ? `${open}${typeof text === 'object' ? JSON.stringify(text).replaceAll('<', '\\u003C') : text ?? ''}</${tag}>\n` : `${open}\n`;
  }).join('');
}

/** After the root, before the runtime: a classic script also precedes a capture script's deferred import. */
export function webAudioSession(manifest) {
  return manifest.audio_session ? '<script src="./audio-session.js"></script>\n' : '';
}

export function webCspProblems(manifest) {
  const {csp, cspReportOnly} = manifest.host?.web ?? {};
  const hint = 'Use host.web.csp. `web/` takes a list of origins per directive.';
  if (cspReportOnly !== undefined) return ['host.web.cspReportOnly: ' + hint];
  if (csp === undefined) return [];
  if (!csp || typeof csp !== 'object' || Array.isArray(csp)) return [hint];
  return Object.entries(csp).flatMap(([name, values]) =>
    Array.isArray(values) && values.every(value => typeof value === 'string'
      && /^(?:https?|wss?):\/\/[a-zA-Z0-9.\[\]:-]+$/.test(value) && URL.canParse(value))
      ? [] : [`host.web.csp.${name}: ${hint}`]);
}

/** What the render server reads at start (`.gen/csp.json`): the app's part of each policy, or `null` when it says
 * none. Throws on a policy `webCspProblems` refuses. */
export function webCspFile(manifest) {
  const problems = webCspProblems(manifest);
  if (problems.length) throw new Error(`app.json:\n  ${problems.join('\n  ')}`);
  const csp = manifest.host?.web?.csp;
  return csp ? JSON.stringify({csp}) + '\n' : null;
}
