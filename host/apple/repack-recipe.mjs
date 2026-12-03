// The shipped host depends on the build program as well as its native sources.
import { createHash } from 'node:crypto';
import { closeSync, openSync, readFileSync, readSync, realpathSync, statSync } from 'node:fs';
import { dirname, relative, resolve } from 'node:path';
import { execFileSync } from 'node:child_process';
import { enclosedTreeDigest } from '../../scripts/package-libraries.mjs';
import { refuse } from '../../scripts/repack-refusal.mjs';

export function buildRecipe(checkout) {
  checkout = realpathSync(checkout);
  const parsers = new Map();
  const inputs = new Set(['host/apple/build.mjs', 'host/apple/Package.swift', 'bun.lock']);
  const absent = new Set();
  for (const name of inputs) {
    const path = resolve(checkout, name);
    const match = /\.(?:[cm]?([jt]s)|([jt]sx))$/.exec(name);
    if (!match) continue;
    const loader = match[1] ?? match[2];
    if (!parsers.has(loader)) parsers.set(loader, new Bun.Transpiler({ loader }));
    const source = readFileSync(path, 'utf8').replace(/^#![^\n]*/, '');
    for (const { path: specifier } of parsers.get(loader).scanImports(source)) {
      if (!specifier.startsWith('.')) continue;
      let child;
      try { child = Bun.resolveSync(specifier, dirname(path)); }
      catch (error) {
        if (!['ERR_MODULE_NOT_FOUND', 'MODULE_NOT_FOUND'].includes(error.code)) throw error;
        absent.add(relative(checkout, resolve(dirname(path), specifier)));
        continue;
      }
      const local = relative(checkout, child);
      if (local.startsWith('../')) refuse('a build recipe import leaves the checkout');
      inputs.add(local);
    }
  }
  return { files: [...inputs], absent: [...absent].sort() };
}

export function appleToolDigest(sdk, tools, since = Infinity) {
  const unchanged = (path, info) => { if (info.ctimeMs >= since) refuse(`Apple toolchain input changed during the build: ${path}`); };
  const hash = createHash('sha256').update(enclosedTreeDigest(realpathSync(sdk), unchanged));
  const buffer = Buffer.allocUnsafe(1024 * 1024);
  for (const tool of tools) {
    const contents = createHash('sha256'), fd = openSync(tool, 'r');
    try {
      let bytes;
      while ((bytes = readSync(fd, buffer)) > 0) contents.update(buffer.subarray(0, bytes));
    } finally { closeSync(fd); }
    hash.update(contents.digest());
    unchanged(tool, statSync(tool));
  }
  return hash.digest('hex');
}

export function installedAppleTools(sdk, since) {
  const tools = ['swiftc', 'swift-driver', 'clang', 'ld', 'libtool'].map(name =>
    execFileSync('xcrun', ['--sdk', 'iphoneos', '--find', name], { encoding: 'utf8' }).trim());
  return appleToolDigest(sdk, tools, since);
}
