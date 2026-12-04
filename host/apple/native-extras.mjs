// Receipts for the native inputs an Apple repack must preserve.
import { refuse } from '../../scripts/repack-refusal.mjs';
import { createHash } from 'node:crypto';
import { constants, copyFileSync, cpSync, existsSync, mkdirSync, readdirSync, readFileSync } from 'node:fs';
import { basename, relative, resolve } from 'node:path';
import { appleImplementations } from '../../js/bake/src/typescript.mjs';
import { nativePackageConfig } from '../../js/bake/src/package-config.mjs';
import { launchModules, launchPartFiles } from './launch-parts.mjs';
import { swiftPackageInventories, xcframeworkSlice, xcframeworkSliceDigest } from '../../scripts/package-libraries.mjs';
import { appSwiftPackageGraph, destinationSwiftPackages } from './compose.mjs';
import { experimental } from './toolchain.mjs';
import { fitLinkedSections, reserveLinkedPlan } from './sections.mjs';
import { widgetsDigest } from './widgets.mjs';

/** Experimental (`EXACT_EXPERIMENTAL=1`): whether an iPhone development archive, or an iOS simulator development
 * build, is one repack.mjs can rebuild from a later bake. Its executable links the plan's sections with room to spare
 * (an app with widgets links its plan into its own ExactCore, which reserves room already), and its receipt records
 * repackReceipt. A production archive reserves room only when its build opts in. */
export const repackBase = ({ ios, tv, device, ipa, developmentArchive, distribution = false, productionBase = false }, env = process.env) =>
  !!(ios && !tv && (productionBase
    ? device && ipa && distribution && !developmentArchive
    : (device ? ipa && developmentArchive : !ipa) && !distribution && env.EXACT_UPDATE_TRUST !== 'production' && experimental(env)));
/** The linked plan directory a repack base links from: its sections reserved (sections.mjs). */
export const reservedPlan = (dir, base) => dir && base ? reserveLinkedPlan(dir) : dir;
/** A build script can embed its plan directly. That product has no sections to reserve or replace. */
export function requireLinkedPlan(build) {
  if (!build.linkedPlan) throw new Error('--repack-base requires a linked bake with reservable sections');
  return build.linkedPlan;
}
/** A repack base's plan, fitted into its reserved sections after the link. */
export const fitReservedPlan = (executable, dir) => fitLinkedSections(executable, Object.fromEntries([['plan', 'app.plan'], ['compat', 'compat.json'], ['bytecode', 'app.hbc']].map(([section, file]) => [section, readFileSync(resolve(dir, file))])));
/** What a repack must find unchanged in its base's receipt: the native inputs digest and, for an app with widgets,
 * what the extension's binary is generated from (widgetsDigest, over the packaged extension kinds). A production
 * base records the native inputs digest in its proof (repack-proof.mjs). */
export function repackReceipt(app, graph, widgetKinds = null, { proof, ...options } = {}) {
  const extras = nativeExtras(app, 'ios', graph.extensions, graph.contractSources, options);
  if (proof) proof.nativeExtras = extras;
  return { ...(proof ? {} : { nativeExtras: extras }), ...(widgetKinds ? { widgets: widgetsDigest(app, widgetKinds, { compat: options.compat, trust: options.release ? 'production' : 'development' }) } : {}) };
}

const device = { platform: 'ios', arch: 'arm64' };
/** Link inputs of the device slices, including the resources of each embedded framework. */
export function repackFrameworkInputs(frameworks) {
  return frameworks.map(path => [basename(path), ...xcframeworkSliceDigest(path, device)]);
}

/** The device compiler, bundle and receipt all consume this invocation's copy of the selected slice. */
export function stageRepackFrameworks(frameworks, directory) {
  return frameworks.map((source, index) => {
    const staged = resolve(directory, String(index), basename(source));
    mkdirSync(staged, { recursive: true });
    copyFileSync(resolve(source, 'Info.plist'), resolve(staged, 'Info.plist'));
    const { dir, lib } = xcframeworkSlice(staged, device, refuse);
    cpSync(resolve(source, lib.LibraryIdentifier), dir, { recursive: true, verbatimSymlinks: true, mode: constants.COPYFILE_FICLONE });
    return staged;
  });
}

const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');
/** An absent app privacy manifest and a supplied one are distinct inputs to bundle assembly. */
export const privacyDigest = ({ bytes = null } = {}) => bytes === null ? null : sha(Buffer.from(bytes, 'base64'));
const canonical = (value) => Array.isArray(value) ? `[${value.map(canonical).join(',')}]` : value && typeof value === 'object' ? `{${Object.keys(value).sort().map(key => `${JSON.stringify(key)}:${canonical(value[key])}`).join(',')}}` : JSON.stringify(value ?? null);

/** Cargo reports the linked units, their compiler dep-info, and each build script's watched
 * inputs. Use their portable receipt names so the comparison also covers files outside a crate. */
export function rustCompilationDigest({ inputs, absent, directories, links, configuration }) {
  const rows = (values, project) => [...values].map(project).map(canonical).sort();
  return sha(canonical({
    files: rows(inputs.values(), ({name, sha256}) => [name, sha256]),
    directories: rows(directories.values(), ({name, names}) => [name, names]),
    links: rows(links.values(), ({name, target}) => [name, target]),
    absent: [...absent.keys()].sort(), configuration,
  }));
}

/** Use the graph SwiftPM resolves for the build. Local packages carry their tree digest
 * and remote packages are bound to the checked-in resolution. */
function swiftPackagesDigest(app, platform, implementations, extensions) {
  const cache = { snapshots: new Map(), manifests: new Map(), destination: platform };
  const graph = appSwiftPackageGraph(app, implementations, extensions, cache);
  const packages = graph.map(({ path, source, ...pkg }) => pkg);
  const pins = graph.some(pkg => pkg.url) ? sha(readFileSync(resolve(app.dir, 'Package.resolved'))) : null;
  const selected = destinationSwiftPackages(app, implementations, platform, platform, cache);
  return { packages, pins, moduleLinksSwiftPackages: Boolean(app.manifest.host?.[platform]?.swiftPackages?.length), selected: selected.map(({identity, products}) => [identity, products]) };
}

export function nativeExtras(app, platform = 'ios', extensions, contractSources = [], { release = false, env = process.env, launchPartsDir, launchSelection = launchModules(app.dir, app.manifest, ['apple']), services } = {}) {
  // Paths say where a checkout is, not what it holds: every file is named by where it is in its package or app,
  // and by its bytes.
  const named = (value) => typeof value === 'string' && value.startsWith('/') ? (existsSync(value) ? `${basename(value)}:${sha(readFileSync(value))}` : `missing:${basename(value)}`) : Array.isArray(value) ? value.map(named) : value && typeof value === 'object' ? Object.fromEntries(Object.entries(value).map(([k, v]) => [k, named(v)])) : value;
  // An implementation's package root is a directory, which has no bytes to name: a Swift package it ships by path is
  // named by its files instead, as the build's inputs name it (swiftPackageInventories).
  const implementations = appleImplementations(app.dir, platform, extensions, contractSources);
  if (release) {
    const objc = implementations.find(impl => impl.objc?.length);
    if (objc) refuse(`production repack has no Clang dependency receipt for ${objc.module}; build a full archive`);
  }
  const packages = implementations.map(({ swiftPackageRoot, ...impl }) => named(impl));
  const shipped = swiftPackageInventories(app, implementations, platform).map(row => row.identity);
  const swiftPackages = release && swiftPackagesDigest(app, platform, implementations, extensions);
  const launch = launchSelection.map(m => ({ name: m.name, service: (services ? services.find(service => service.name === m.name)?.sources ?? [] : m.service).map(file => [basename(file), sha(readFileSync(file))]) }));
  const launchParts = Object.fromEntries(launchPartsDir
    ? readdirSync(launchPartsDir).map(name => [name, sha(readFileSync(resolve(launchPartsDir, name)))])
    : Array.from(launchPartFiles(launchSelection), ([name, text]) => [name, sha(text)]));
  const modules = app.modulesFor(platform);
  const own = (modules.apple ?? []).map(file => [relative(app.dir, file), sha(readFileSync(file))]);
  const frameworks = (modules.frameworks ?? []).map(file => relative(app.dir, file));
  const composing = packages.length > 0 || own.length > 0;
  const forma = composing && existsSync(`${app.dir}/app.forma`) ? sha(readFileSync(`${app.dir}/app.forma`)) : null;
  const link = composing && app.manifest?.host?.[platform]?.link?.length ? app.manifest.host[platform].link : [];
  // The packages' configuration, using the same release/development mode as compose.mjs `appleConfig`.
  if (release && link.some(arg => !/^-l(?:c\+\+|z|sqlite3|xml2|resolv|iconv)$/.test(arg)))
    refuse('custom app module linker arguments require a full archive');
  const config = composing ? nativePackageConfig(app.manifest, platform, env, !release) : {};

  const designCompatible = Boolean(app.manifest?.host?.[platform]?.designRequiresCompatibility);
  return sha(canonical({
    version: 2,
    packages, own, frameworks, composing, forma,
    data: composing ? app.manifest.data ?? null : null,
    tags: modules.tags ?? [],
    ...(link.length ? { link } : {}),
    ...(Object.keys(config).length ? { config } : {}),
    ...(shipped.length ? { shipped } : {}),
    ...(swiftPackages ? { swiftPackages } : {}),
    ...(launch.length ? { launch } : {}),
    ...(Object.keys(launchParts).length ? { launchParts } : {}),
    ...(designCompatible ? { designCompatible: true } : {}),
  }));
}
