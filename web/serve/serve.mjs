#!/usr/bin/env bun
// Static publication server for `exact --static-web build` (LLP 1172.011, LLP 1241 D1).
// Usage: bun web/serve/serve.mjs --publication <dir> [--page-data <origin>] [--port <n>] [--loopback|--lan]
import { createServer } from 'node:http';
import { realpath } from 'node:fs/promises';
import { networkInterfaces } from 'node:os';
import { extname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { acceptsHTML, appDocumentPath, webRequestURL } from '../../tools/browser/origin.mjs';
import { compressionCache } from './compression.mjs';
import { REGION_TEMPLATE, readSiteFile, serveFile } from './file-response.mjs';
export { sendStaticBody, webCacheControl, webContentType } from './file-response.mjs';
import { openingAnswers } from './opening-answers.mjs';
import { staticPublication } from './static-publication.mjs';

function requestTarget(raw) {
  if (typeof raw !== 'string' || !raw.startsWith('//')) return webRequestURL(raw);
  return webRequestURL(raw.replace(/^\/+/, '/')) && new URL(`http://exact.invalid${raw}`);
}

async function readDirectoryFile(dist, pathname, accept = '') {
  const root = await realpath(dist).catch(() => null);
  if (!root) return {};
  const tryFile = async (route) => {
    try {
      const decoded = decodeURIComponent(route).replace(/\/+/g, '/');
      if (!decoded.startsWith('/') || decoded.includes('\\') || decoded.includes('\0')) return null;
      if (decoded.includes('/.')) return null;
      if (decoded.startsWith('/regions/') && !REGION_TEMPLATE.test(decoded)) return null;
      return { ...await readSiteFile(root, '.' + decoded), route, immutable: false };
    } catch {
      return null;
    }
  };
  let route = pathname === '/' ? '/index.html' : pathname;
  let found = await tryFile(route);
  if (!found && route.endsWith('/')) found = await tryFile(`${route}index.html`);
  if (!found && !extname(route)) found = await tryFile(`${route}/index.html`);
  if (!found && acceptsHTML(accept) && appDocumentPath(pathname, true)) {
    route = '/index.html';
    found = await tryFile('/index.html');
  }
  return { found, index: route === '/index.html' };
}

export function serveStatic(dist, req, res, _listener = null, compression = null, publication = null, answers = null) {
  const directory = raw => {
    const target = requestTarget(raw);
    return target ? readDirectoryFile(dist, target.pathname, req.headers.accept) : {};
  };
  return serveFile(dist, req, res, publication ?? directory, compression, answers);
}

export async function servePublication(args = process.argv.slice(2)) {
  const argv = [...args];
  const value = (flag) => {
    const at = argv.indexOf(flag);
    if (at < 0) return null;
    if (!argv[at + 1] || argv[at + 1].startsWith('--')) {
      console.error(`serve: ${flag} needs a value`);
      process.exit(2);
    }
    return argv.splice(at, 2)[1];
  };
  const published = value('--publication'), portFlag = value('--port'), site = value('--page-data');
  const named = argv.filter(a => a !== '--lan' && a !== '--loopback');
  if (named.length !== (published ? 0 : 1) || named.some(a => a.startsWith('--'))) {
    console.error('serve: pass --publication <dir> or one static directory, with optional --port <n>, --loopback or --lan');
    return 2;
  }
  if (site && (!published || !/^https?:/.test(site) || !URL.canParse(site) || new URL(site).origin !== site)) {
    console.error('serve: --page-data takes the origin visitors open the site at, such as https://example.com, and needs --publication');
    return 2;
  }
  const dist = resolve(published ?? named[0]);
  let publication = null;
  try {
    if (published) publication = staticPublication(dist);
  } catch (error) {
    console.error(`serve: ${error.message}; rebuild the publication with --json > ${dist}.json`);
    return 2;
  }
  const portText = portFlag ?? process.env.PORT ?? null;
  const port = portText === null || portText === '' ? 8765 : Number(portText);
  if (!Number.isInteger(port) || port < 0 || port > 65535) {
    console.error(`serve: ${portFlag === null ? 'PORT' : '--port'} ${portText} is not a port`);
    return 2;
  }
  const host = argv.includes('--lan') ? '0.0.0.0' : '127.0.0.1';
  // Explicit loopback runs share the browser's CPU. Skip background Brotli there.
  const compression = argv.includes('--loopback') ? null : compressionCache();
  const answers = site && openingAnswers(site);
  const server = createServer((req, res) => serveStatic(dist, req, res, { host, port }, compression, publication, answers));
  server.on('error', (error) => {
    console.error(error.code === 'EADDRINUSE' ? `serve: port ${port} is in use; --port <n> names another` : `serve: ${error.message}`);
    process.exit(1);
  });
  server.listen(port, host, () => {
    const urls = [`http://127.0.0.1:${server.address().port}/`];
    if (host === '0.0.0.0') {
      const priv = (a) => /^(192\.168\.|10\.|172\.(1[6-9]|2\d|3[01])\.)/.test(a);
      urls.push(...Object.values(networkInterfaces()).flat().filter((iface) => iface && !iface['internal'] && iface.family === 'IPv4').map((iface) => iface.address).sort((a, b) => priv(b) - priv(a)).map((addr) => `http://${addr}:${server.address().port}/`));
    }
    console.log(urls.join('\n') + `\n  (serving from ${dist}; ctrl-c to stop)`);
  });
  return 0;
}

export { compressionCache, staticPublication };

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = await servePublication();
}
