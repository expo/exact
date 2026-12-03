import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { basename, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { writeSwiftNames } from '../../scripts/forma-names.mjs';
import { assertRepackSource } from './repack-inputs.mjs';
import { appleConfig, packageAdapter, composedModule, moduleSeam } from './compose.mjs';
import { writeDataKeys } from './data-keys.mjs';

const root = fileURLToPath(new URL('../..', import.meta.url));

/** The exact Swift inputs handed to the module compiler, including generated glue and captured sources. */
export function moduleCompilationSources({ app, ios, tv, release, extensions, modules, packages, copies, linkRoot, packageDir, swiftNames, bakedPlan }) {
  const composing = packages.length > 0 || modules.apple.length > 0;
  // @ref LLP 1075.003 Q2 — the app's `data-*` words as typed keys, written
  // from app.json `data` beside the glue (built, never committed).
  const dataKeys = resolve(linkRoot, `ExactDataKeys-${app.id}.swift`);
  // @ref LLP 1133.001 D4, D5 — the modules' Swift implementations the app names, each package a Swift module of its
  // own loaded by an adapter at first use (LLP 1067.000.001), and their configuration, refused before one compiles.
  const configured = appleConfig(app, tv ? 'tvos' : ios ? 'ios' : 'macos', extensions, release);
  // A package that asks for AlarmKit's countdown compiles the host's metadata type into its own module, on iOS
  // only, as the extension compiles it (LLP 1133.030 D8 item 1).
  for (const p of packages) if (p.activity === 'alarmkit' && ios && !tv) p.sources = [...p.sources, resolve(root, 'host/apple/widget/AlarmAttributes.swift')];
  // Each package compiles against `ExactPackage` (host/apple/modules/ExactPackage.swift), a Swift module of its own
  // compiled first and linked into the app's module; each package links that seam.
  const seam = resolve(root, 'host/apple/modules/ExactPackage.swift');
  const composed = resolve(linkRoot, `ExactComposed-${app.id}.swift`);
  // Each package's Swift copied as it is when the build begins (an edit meanwhile lands in the next build, as the app's
  // own sources do): what it compiles from and what an arm linking it is keyed by. Each copy says where it came from
  // (`#sourceLocation`), so a diagnostic names the package's file and `#filePath` its place in the package.
  const packageCopies = packages.map(p => p.sources.map((f, i) => {
    const copy = resolve(packageDir, `src-${p.module}`, `${i}-${basename(f)}`), body = readFileSync(f, 'utf8');
    const loc = /#file(?:Path)?\b/.test(body) ? realpathSync(f) : `${p.module}/${basename(f)}`;
    mkdirSync(dirname(copy), { recursive: true });
    writeFileSync(copy, `#sourceLocation(file: ${JSON.stringify(loc)}, line: 1)\n${body}`);
    return copy;
  })), packageSources = packages.length ? [seam, ...packageCopies.flat()] : [];
  if (composing) writeFileSync(composed, composedModule(packages, modules.apple.length > 0, configured));
  if (composing) writeDataKeys(app, dataKeys, ios ? 'ios' : 'macos');
  const formaNames = composing ? writeSwiftNames(app, swiftNames, bakedPlan, linkRoot) : null; // @ref LLP 1121 D12
  const moduleSources = composing ? [...moduleSeam(resolve, root), composed, ...(existsSync(formaNames) ? [formaNames] : []), dataKeys, ...copies] : [];
  return { packageCopies, packageSources, moduleSources, seam, packages };
}

export function moduleSourceDigest({ moduleSources, packageSources, packages, packageCopies = [] }) {
  const files = [...moduleSources, ...packageSources];
  const generated = new Set(packageCopies.flat());
  const sources = files.map(file => {
    const bytes = readFileSync(file);
    // Package copies start with one source location supplied by this builder.
    const source = bytes.toString();
    assertRepackSource(file, generated.has(file) ? source.slice(source.indexOf('\n') + 1) : source);
    return createHash('sha256').update(bytes).digest('hex');
  });
  return createHash('sha256').update(JSON.stringify([sources, packages.map(packageAdapter)])).digest('hex');
}
