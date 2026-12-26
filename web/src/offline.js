const store = 'exact-offline', own = location.href;
const listed = Array.isArray(table) ? table : Object.entries(table ?? {}).map(([url, document]) => ({url, document}));
// A literal path precedes a pattern with a parameter, as on the publication server.
const rows = listed.filter(row => !row.notfound && !(row.document && row.redirect)).map(row => ({...row, at: row.url ?? row.pattern}))
  .sort((a, b) => a.at.includes('/:') - b.at.includes('/:'));
const address = file => '/' + file.split('/').map(encodeURIComponent).join('/');
const key = file => new URL(address(file) + '?' + files[file], own).href;

// The document of a route. A redirect has none, so it goes to the server.
function page(location, parts) {
  const exact = rows.find(row => row.url && canonical(row.url) === canonical(location));
  const row = exact ?? rows.find(row => (row.pattern || row.head_path) && matchesShape(patternShape(row.at), parts));
  // A site with one route has no table. A document's path is then its directory.
  return row?.document ?? [...parts, 'index.html'].join('/');
}

async function keep(cache, file) {
  if (await cache.match(key(file))) return;
  // A server can offer a page only at its route, or only under its file name.
  const row = rows.find(row => row.document === file), route = row ? row.at : address(file).replace(/\/index\.html$/, '') || '/';
  const integrity = 'sha256-' + btoa(String.fromCharCode(...files[file].match(/../g).map(byte => parseInt(byte, 16))));
  for (const [i, wait] of [0, 0, 1000, 2000].entries()) {
    await new Promise(done => setTimeout(done, wait));
    const answer = await fetch(i % 2 ? address(file) : route, {cache: i ? 'reload' : 'default', integrity}).catch(() => null);
    if (answer) return cache.put(key(file), new Response(answer.body, answer));
  }
  throw Error(route + ' did not arrive, or not as the build wrote it');
}

addEventListener('install', event => event.waitUntil((async () => {
  const cache = await caches.open(store), left = Object.keys(files)/*later{*/.filter(file => !later.includes(file))/*}else{*//*}later*/, failed = [];
/*later{*/  // The address of a module's file changes with any file beside it. A copy from an earlier version moves along,
  // under its own name, because the name decides the content type.
  const held = (await cache.keys()).map(({url}) => url);
  for (const url of later.map(key).filter(url => !held.includes(url))) {
    const earlier = held.find(other => other.endsWith(url.slice(url.lastIndexOf('/'))));
    if (earlier) await cache.put(url, await cache.match(earlier)).catch(() => {});
  }
/*}else{*//*}later*/  await Promise.all([1, 2, 3, 4].map(async () => {
    while (left.length) await keep(cache, left.shift()).catch(error => failed.push(error) && console.error('Not stored for use offline: ' + error.message));
  }));
  if (failed.length) throw failed[0];
})()));

// Takes over the page of the first visit. With `waitUntil`, Firefox can lose the worker if it quits meanwhile.
addEventListener('activate', () => clients.claim());

/*later{*/// Keeps a file of `later`, if it is the one that the build wrote. The page reads its own copy meanwhile.
async function hold(answer, file) {
  try {
    const bytes = await answer.arrayBuffer(), digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
    if (Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('') !== files[file]) throw Error('it is not as the build wrote it');
    if (await caches.has(store)) await (await caches.open(store)).put(key(file), new Response(bytes, answer));
  } catch (error) {
    console.error('Not stored for use offline: ' + address(file) + ': ' + error.message);
  }
}

/*}else{*//*}later*/async function answer(request, file/*later{*/, event/*}else{*//*}later*/) {
  const read = url => caches.match(url, {cacheName: store}), stored = await read(key(file));
  const removed = request.mode === 'navigate' && await read(own);
  if (stored && !removed && request.cache !== 'no-store' && !request.headers.has('range')) return stored;
  const fresh = await fetch(request).catch(error => stored ?? Promise.reject(error));
/*later{*/  if (!stored && fresh.status === 200) event.waitUntil(hold(fresh.clone(), file));
/*}else{*//*}later*/  if (removed && fresh !== stored) await registration.unregister().then(() => caches.delete(store));
  return fresh;
}

// Once the site no longer publishes this worker, the next page load comes from the server. While it publishes this
// very version, only this version's files are needed.
async function check() {
  const found = await fetch(own, {cache: 'no-cache'}).catch(() => null);
  if (!found || !await caches.has(store)) return;
  const gone = [404, 410].includes(found.status) || found.ok && /html/.test(found.headers.get('content-type'));
  const cache = await caches.open(store), current = new Set(Object.keys(files).map(key));
  if (gone) return cache.put(own, new Response());
  if (!(await found.text()).includes(JSON.stringify(files))) return;
  for (const {url} of await cache.keys()) if (!current.has(url)) await cache.delete(url);
}

addEventListener('fetch', event => {
  const {request} = event, url = new URL(request.url), visits = request.mode === 'navigate';
  const path = url.pathname.replace(/(.)\/$/, '$1'), parts = decodedPath(path);
  if (request.method !== 'GET' || url.origin !== location.origin || !parts) return;
  const file = [visits && page(path + url.search, parts), parts.join('/')].find(file => Object.hasOwn(files, file));
  const given = file && answer(request, file/*later{*/, event/*}else{*//*}later*/);
  if (given) event.respondWith(given);
  if (visits) event.waitUntil(Promise.resolve(given).then(check, () => {}));
});
