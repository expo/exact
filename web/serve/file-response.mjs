import { createHash } from 'node:crypto';
import { constants, open, realpath, stat } from 'node:fs/promises';
import { extname, resolve, sep } from 'node:path';
import { acceptedEncodings, bodyDigest, COMPRESSIBLE, encodeNow, matchesETag } from './compression.mjs';

export const REGION_TEMPLATE = /^\/regions\/(?:[0-9a-f]{64}|[\w-]{43})\.js$/;
const HASHED_ASSET = /^\/assets\/.+\.([0-9a-f]{12})(?:\.[a-z0-9]+)?$/i;

const CONTENT_TYPES = {
  '.html': 'text/html',
  '.css': 'text/css',
  '.js': 'text/javascript',
  '.mjs': 'text/javascript',
  '.json': 'application/json',
  '.webmanifest': 'application/manifest+json',
  '.txt': 'text/plain; charset=utf-8',
  '.md': 'text/markdown; charset=utf-8',
  '.xml': 'application/xml',
  '.wasm': 'application/wasm',
  '.plan': 'application/vnd.exact.plan',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.avif': 'image/avif',
  '.gif': 'image/gif',
  '.svg': 'image/svg+xml',
  '.ttf': 'font/ttf',
  '.woff2': 'font/woff2',
  '.ico': 'image/x-icon',
};

export function webContentType(route) {
  if (route === '/manifest.json') return 'application/manifest+json';
  return CONTENT_TYPES[extname(route).toLowerCase()] ?? 'application/octet-stream';
}

export function webCacheControl(found, body = found.body, digest = null) {
  const immutable = 'public, max-age=31536000, immutable';
  if (REGION_TEMPLATE.test(found.route)) {
    const name = found.route.slice('/regions/'.length, -'.js'.length);
    const hash = (body === found.body && found.hash) || createHash('sha256').update(body).digest();
    return name === hash.toString(name.length === 64 ? 'hex' : 'base64url') ? immutable : 'no-cache';
  }
  const assetMatch = HASHED_ASSET.exec(found.route);
  if (assetMatch) {
    const prefix = typeof digest === 'string' && digest.length >= 8 ? digest : bodyDigest(body);
    return Buffer.from(prefix.slice(0, 8), 'base64url').toString('hex') === assetMatch[1].toLowerCase() ? immutable : 'no-cache';
  }
  return found.immutable ? immutable : 'no-cache';
}

const NO_STORE = { 'cache-control': 'no-store' };
function empty(res, status, headers = NO_STORE) {
  res.writeHead(status, headers).end();
}

export function sendStaticBody(req, res, body, headers = {}, status = 200) {
  const bytes = Buffer.isBuffer(body) ? body : Buffer.from(body);
  const size = bytes.length;
  const range = status === 200 && req.method !== 'HEAD' && !req.headers['if-range']
    && /^bytes=(\d*)-(\d*)$/.exec(req.headers.range ?? '');
  const common = { ...headers, 'accept-ranges': 'bytes' };
  if (range && (range[1] || range[2])) {
    const start = range[1] ? Number(range[1]) : Math.max(0, size - Number(range[2]));
    const end = range[1] && range[2] ? Math.min(size - 1, Number(range[2])) : size - 1;
    if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end) || start >= size || end < start) {
      return empty(res, 416, { ...common, 'content-range': `bytes */${size}`, 'content-length': 0 });
    }
    res.writeHead(206, { ...common, 'content-range': `bytes ${start}-${end}/${size}`, 'content-length': end - start + 1 });
    res.end(bytes.subarray(start, end + 1));
    return;
  }
  res.writeHead(status, { ...common, 'content-length': size });
  res.end(req.method === 'HEAD' ? undefined : bytes);
}

export async function readSiteFile(root, file) {
  const prefix = root.endsWith(sep) ? root : root + sep;
  const path = resolve(root, file);
  const invalid = () => Error('Invalid publication file ' + file);
  if (!path.startsWith(prefix)) throw invalid();
  const handle = await open(path, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  try {
    const [real, named, opened] = await Promise.all([realpath(path), stat(path), handle.stat()]);
    if (real !== path || named.dev !== opened.dev || named.ino !== opened.ino || !opened.isFile()) throw invalid();
    return { path, body: await handle.readFile() };
  } finally {
    await handle.close();
  }
}

export async function readRecordedFile(root, file, digest, policy) {
  const {body} = await readSiteFile(root, file);
  const hash = createHash('sha256').update(body).digest();
  if (hash.toString('hex') !== digest) throw Error('Publication file has changed: ' + file);
  return {route: '/' + file, body, hash, policy};
}

export async function serveFile(dist, req, res, read, compression = null, answers = null) {
  if (req.method !== 'GET' && req.method !== 'HEAD') return empty(res, 405);
  let redirect, found, index, status;
  try {
    ({ redirect, found, index, status = 200 } = await read(req.url));
  } catch (error) {
    console.error(`serve: ${error.message}; rebuild the publication with --json > ${dist}.json`);
    return empty(res, 500);
  }
  if (redirect) return empty(res, status, { location: redirect });
  if (!found) return empty(res, 404, index ? { ...NO_STORE, vary: 'Accept' } : NO_STORE);
  const type = webContentType(found.route);
  const made = answers && status === 200 && type === 'text/html' ? await answers(req, found).catch(() => null) : null;
  if (made) found = { route: found.route, ...made };
  const body = Buffer.isBuffer(found.body) ? found.body : Buffer.from(found.body);
  const digest = found.hash?.toString('base64url', 0, 24) ?? bodyDigest(body);
  const compressed = compression && COMPRESSIBLE.has(type);
  let encoding = null;
  if (compressed) {
    const accepted = acceptedEncodings(req.headers['accept-encoding']);
    encoding = ['br', 'gzip'].find((name) => accepted.has(name) && (made || compression.get(digest, name))) ?? null;
    if (!made) void compression.warm(digest, body);
  }
  const vary = [index && 'Accept', compressed && 'Accept-Encoding'].filter(Boolean).join(', ');
  const headers = {
    'content-type': type,
    'x-content-type-options': 'nosniff',
    'referrer-policy': 'strict-origin-when-cross-origin',
    'cache-control': status === 200 ? webCacheControl(found, body, digest) : 'no-store',
    ...(status === 200 ? { etag: `"${digest}${encoding ? `-${encoding}` : ''}"` } : {}),
    ...(found.policy ? { 'content-security-policy': found.policy } : {}),
    ...(vary ? { vary } : {}),
    ...(encoding ? { 'content-encoding': encoding } : {}),
  };
  if (status === 200 && matchesETag(req.headers['if-none-match'], headers.etag)) {
    const { 'content-type': _, 'content-encoding': __, ...validators } = headers;
    return empty(res, 304, validators);
  }
  let encoded = encoding ? made ? await encodeNow(body, encoding).catch(() => null) : compression.get(digest, encoding) : body;
  if (!encoded) {
    encoded = body;
    delete headers['content-encoding'];
    headers.etag = `"${digest}"`;
  }
  sendStaticBody(req, res, encoded, headers, status);
}
