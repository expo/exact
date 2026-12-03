// Evidence for the native images retained by a production iOS repack.
import { createHash } from 'node:crypto';
import { existsSync, lstatSync, mkdirSync, readFileSync, readdirSync, realpathSync, statSync, writeFileSync } from 'node:fs';
import { basename, dirname, relative, resolve } from 'node:path';
import { homedir } from 'node:os';
import { compilerPaths, watchLinkTrace } from '../../scripts/cargo-dep-info.mjs';
import { refuse } from '../../scripts/repack-refusal.mjs';
import { buildRecipe } from './repack-recipe.mjs';

const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const root = realpathSync(resolve(import.meta.dir, '../..'));
const inside = (dir, file) => file === dir || file.startsWith(dir + '/');
const files = dir => readdirSync(dir, { withFileTypes: true }).flatMap(e => e.isDirectory() ? files(resolve(dir, e.name)) : [resolve(dir, e.name)]);
const expectedFile = path => {
  if (!existsSync(path)) refuse(`missing native dependency ${basename(path)}`);
  return readFileSync(path);
};

/** SwiftPM can reuse an object after a same-size edit with its mtime preserved.
 * A production base attests only objects compiled in this invocation. */
export function swiftHostScratch(shared, widgets, repackDirectory) {
  if (repackDirectory) return resolve(realpathSync(repackDirectory), 'swift');
  return widgets ? resolve(shared, 'widgets') : shared;
}

export function cargoRepackConfiguration(workspaces, env, home = env.CARGO_HOME ?? resolve(homedir(), '.cargo')) {
  // Cargo searches from the working directory through its ancestors, then CARGO_HOME.
  // An injected linker, include file, wrapper or path-valued environment setting has
  // inputs outside the compiler receipt. Keep such builds on the full-archive path.
  const locations = new Set([home]);
  for (let dir of workspaces) for (;;) {
    locations.add(resolve(dir, '.cargo'));
    if (dirname(dir) === dir) break;
    dir = dirname(dir);
  }
  const configuration = [];
  for (const location of locations) {
    const config = ['config', 'config.toml'].map(name => resolve(location, name)).find(existsSync);
    if (!config) continue;
    const bytes = readFileSync(config, 'utf8');
    let parsed;
    try { parsed = Bun.TOML.parse(bytes); } catch { refuse('unrecognized Cargo configuration'); }
    const { env: configuredEnv, unstable, ...other } = parsed;
    if (Object.keys(other).length ||
      Object.entries(unstable ?? {}).some(([key, value]) => key !== 'cargo-lints' || value !== true) ||
      Object.entries(configuredEnv ?? {}).some(([key, value]) =>
      !['HERMES_LEAN_SYS_OFFLINE', 'EXACT_STRICT_LOCAL_INSETS'].includes(key) || (typeof value === 'object' && value.relative)))
      refuse('custom Cargo configuration requires a full archive');
    configuration.push(hash(bytes));
  }
  for (const [key, value] of Object.entries(env)) {
    if (value && /^(?:RUSTFLAGS|CARGO_ENCODED_RUSTFLAGS|RUSTC|RUSTC(?:_WORKSPACE)?_WRAPPER|CARGO_(?:TARGET_.*_(?:RUSTFLAGS|LINKER)|BUILD_(?:RUSTFLAGS|RUSTC.*)|PROFILE_.*))$/.test(key))
      refuse(`custom ${key} requires a full archive`);
  }
  return configuration;
}

export function assertSwiftSelection(proof, extensions, link, { testing, intentFiles }) {
  if (proof.testing !== testing || proof.intentFiles !== intentFiles || proof.link !== link ||
      JSON.stringify(proof.extensions) !== JSON.stringify([...extensions].sort())) {
    refuse('the selected native extensions, capabilities or Swift compile conditions changed');
  }
}

export function assertAppleBuildTools(base, swift, current, info) {
  if (!swift.trim() || swift !== base.assets?.stamp || ['DTXcode', 'DTXcodeBuild', 'DTSDKBuild', 'DTPlatformBuild', 'DTSDKName'].some(k => !current[k] || current[k] !== info[k]))
    refuse('the Swift compiler, Xcode or iPhoneOS SDK differs from the production base');
}

// ld64 writes a byte opcode followed by a NUL-terminated UTF-8 path. 0x10 is
// an input and 0x11 an unsuccessful lookup. The latter can resolve on another build.
export function linkerInputs(path) {
  const bytes = expectedFile(path), inputs = [], missing = [];
  let version, output;
  for (let offset = 0; offset < bytes.length;) {
    const op = bytes[offset++], end = bytes.indexOf(0, offset);
    if (end < 0 || ![0, 0x10, 0x11, 0x40].includes(op)) refuse('unrecognized Apple linker dependency record');
    const value = bytes.toString('utf8', offset, end);
    if (!value || output || (!version && op !== 0) || (version && op === 0)) refuse('incomplete Apple linker dependency record');
    if (op === 0) version = value;
    if (op === 0x40) output = value;
    if (op === 0x10) inputs.push(value);
    if (op === 0x11) missing.push(value);
    offset = end + 1;
  }
  if (!inputs.length || !output) refuse('incomplete Apple linker dependency record');
  return { inputs, missing, output };
}

function hostInputName(checkout, path) {
  const name = relative(checkout, path);
  if (!inside(checkout, path) || name.includes('/.build/') || name.startsWith('target/')) refuse(`untracked native input ${basename(path)}`);
  return name;
}

function hostInput(state, path) {
  const name = hostInputName(root, path);
  state.files[name] = null;
  // SwiftPM also discovers new sources in each selected target directory.
  if (name.startsWith('host/apple/Sources/')) state.targets[name.split('/').slice(0, 4).join('/')] = null;
}

function sourceRoster(dir, checkDirectory) {
  const names = [];
  function visit(at) {
    for (const entry of readdirSync(at, { withFileTypes: true })) {
      const path = resolve(at, entry.name);
      if (entry.isDirectory()) visit(path); else names.push(relative(dir, path));
    }
    checkDirectory?.(at);
  }
  visit(dir);
  return hash(JSON.stringify(names.sort()));
}

// A header can keep the same bytes while its new location selects different relative includes.
function hostFileDigest(checkout, path) {
  if (!existsSync(path)) refuse(`missing native dependency ${basename(path)}`);
  const target = realpathSync(path);
  const name = hostInputName(checkout, target);
  const digest = hash(readFileSync(target));
  return target === path ? digest : hash(JSON.stringify([name, digest]));
}

/** Compiler dependency records contain names, not bytes. Seal the receipt after
 * the last link, accepting only inputs that predate the first compile. */
export function sealHostInputs(state, since, checkout = root) {
  function unchanged(path) {
    const info = statSync(path, { throwIfNoEntry: false });
    if (!info || !(info.ctimeMs < since)) refuse(`native compiler input changed during the build: ${path}`);
    const target = realpathSync(path);
    if (target === path) return;
    // A replaced symlink can point to a file whose change time predates the compile.
    const links = JSON.parse(watchLinkTrace(path) ?? '[]');
    if (!inside(checkout, target) || links.some(([link]) => lstatSync(link).ctimeMs >= since))
      refuse(`untracked or changed native compiler input link: ${path}`);
  }
  checkAbsentLinkInputs(state);
  for (const name of Object.keys(state.files)) {
    const path = resolve(checkout, name);
    state.files[name] = hostFileDigest(checkout, path);
    unchanged(path);
  }
  for (const name of Object.keys(state.targets)) state.targets[name] = sourceRoster(resolve(checkout, name), unchanged);
}

export function checkHostInputs(state) {
  if (!state || !Object.keys(state.files ?? {}).length || !Object.keys(state.targets ?? {}).length) refuse('missing Apple compiler inputs');
  if (!state.absentRecipe) refuse('the production base has no build recipe closure');
  const recipe = buildRecipe(root);
  if (JSON.stringify(state.absentRecipe) !== JSON.stringify(recipe.absent) || recipe.files.some(name => !Object.hasOwn(state.files, name)))
    refuse('the imported build recipe changed');
  checkAbsentLinkInputs(state);
  for (const [name, digest] of Object.entries(state.files)) {
    const path = resolve(root, name);
    if (!inside(root, path) || hostFileDigest(root, path) !== digest) refuse(`native compiler input changed: ${name}`);
  }
  for (const [name, digest] of Object.entries(state.targets)) {
    const path = resolve(root, name);
    if (!inside(resolve(root, 'host/apple/Sources'), path) || !existsSync(path) || sourceRoster(path) !== digest) refuse(`Swift target sources changed: ${name}`);
  }
}

const systemPath = (file, developer) => inside(developer, file) || inside('/System/Library', file) || inside('/usr/lib', file);
const localLinkRoots = ['/Library/Frameworks', '/usr/local/lib'];
export function checkAbsentLinkInputs(state) {
  for (const path of Object.keys(state.absentLinkInputs ?? {})) {
    if (!localLinkRoots.some(dir => inside(dir, path)) || existsSync(path)) refuse(`linker search now finds ${path}`);
  }
}

function linkedFiles(state, record, developer, generatedDirectories) {
  const { inputs, missing } = linkerInputs(record);
  for (const path of missing) {
    if (systemPath(path, developer) || generatedDirectories.some(dir => inside(dir, path))) continue;
    if (!localLinkRoots.some(dir => inside(dir, path))) refuse(`untracked linker search directory for ${path}`);
    (state.absentLinkInputs ??= {})[path] = true;
  }
  return inputs;
}
// Swift and Clang escape a literal dollar as $$ in Make dependency rules. Rust leaves it alone.
const appleCompilerPaths = text => compilerPaths(text.replaceAll('$$', '$'), root);

function compilerReads(state, dep, options) {
  const { scratch, developer, generated, visited, imported } = options;
  if (visited.has(dep)) return;
  visited.add(dep);
  const text = expectedFile(dep).toString();
  const rule = /^(?:[^\n]*\\\r?\n)*[^\n]*/.exec(text)[0];
  for (const file of appleCompilerPaths(rule)) {
    if (systemPath(file, developer) || generated.has(file)) continue;
    if (inside(scratch, file) && file.endsWith('.pcm')) {
      compilerReads(state, file.slice(0, -4) + '.d', options);
      continue;
    }
    if (inside(scratch, file) && imported && file.endsWith('.swiftmodule')) {
      imported(file);
      continue;
    }
    if (inside(scratch, file) && basename(file) === 'CExactLaunch.modulemap') {
      const umbrella = /^module CExactLaunch \{\s*umbrella header "([^"]+)"\s*export \*\s*\}$/.exec(expectedFile(file).toString().trim());
      if (!umbrella) refuse('unrecognized generated CExactLaunch module map');
      hostInput(state, umbrella[1]);
      continue;
    }
    hostInput(state, file);
  }
}

/** Xcode's Swift build system leaves each final link and its per-module Swift/Clang
 * dependency output together in Intermediates.noindex. Follow the objects in the
 * link: a missing module or unclassified library cannot authorize a repack. */
export function swiftProductInputs(state, { bin, product, sdk, linked = [], launchPartsDir, snapshot = false }) {
  const products = realpathSync(bin), scratch = dirname(dirname(products));
  const intermediates = resolve(scratch, 'Intermediates.noindex/Exact.build', basename(products));
  const sdkPath = realpathSync(sdk), developer = sdkPath.split('/Platforms/')[0];
  if (!existsSync(intermediates) || developer === sdkPath) refuse('the build system did not record Swift product dependencies');
  const records = files(intermediates), name = product === 'libExactCore' ? 'ExactCore' : product;
  const final = records.find(f => f.includes('/' + name + (name === 'ExactCore' ? '-product-t' : '-p') + '.build/') && f.endsWith('/' + name + '_dependency_info.dat'));
  if (!final) refuse(`no final link record for ${name}`);
  const generated = new Set(launchPartsDir ? files(launchPartsDir).map(p => realpathSync(p)) : []);
  const known = new Set(linked.filter(Boolean).map(p => existsSync(p) ? realpathSync(p) : resolve(p)));
  const inspected = new Set(), visited = new Set();
  function imported(file) {
    const subpath = relative(products, file);
    if (subpath.startsWith('ExactCore.framework/Modules/ExactCore.swiftmodule/') && known.has(resolve(products, 'ExactCore.framework/ExactCore'))) return;
    const module = /^([A-Za-z0-9_]+)\.swiftmodule\/[^/]+\.swiftmodule$/.exec(subpath)?.[1];
    if (!module) refuse(`unknown compiled Swift module ${subpath}`);
    inspectModule(module);
  }
  function inspectModule(module) {
    if (inspected.has(module)) return;
    inspected.add(module);
    if (module === 'CExactLaunch') {
      const record = records.find(f => f.endsWith('/CExactLaunch_dependency_info.dat'));
      if (!record) refuse('missing CExactLaunch link record');
      const list = resolve(dirname(record), 'CExactLaunch.LinkFileList');
      const objects = linkedFiles(state, record, developer, [scratch]).filter(path => path !== list);
      if (!objects.length) refuse('missing CExactLaunch objects');
      for (const object of objects) {
        if (!inside(dirname(record), object) || !object.endsWith('.o')) refuse('unknown CExactLaunch link input');
        compilerReads(state, object.slice(0, -2) + '.d', { scratch, developer, generated, visited, imported });
      }
      return;
    }
    const dep = records.find(f => f.endsWith('/' + module + '-primary.d'));
    if (!dep) refuse(`the linked module ${module} has no compiler dependency output`);
    compilerReads(state, dep, { scratch, developer, generated, visited, imported });
  }
  function inspectLink(record, localObjects = new Set()) {
    for (const file of linkedFiles(state, record, developer, [scratch, ...[...known].map(dirname)])) {
      if (systemPath(file, developer) || known.has(file) || localObjects.has(file)) continue;
      if (dirname(file) === products && file.endsWith('.o')) {
        inspectModule(basename(file, '.o'));
        continue;
      }
      hostInput(state, file);
    }
  }
  if (!state.absentRecipe) {
    const recipe = buildRecipe(root);
    state.absentRecipe = recipe.absent;
    for (const name of recipe.files) hostInput(state, resolve(root, name));
  }
  if (name === 'ExactCore') inspectLink(final);
  else {
    const outputs = JSON.parse(expectedFile(resolve(dirname(final), name + '-OutputFileMap.json')));
    const localObjects = new Set(Object.values(outputs).map(result => result.object).filter(Boolean));
    localObjects.add(resolve(dirname(final), name + '.swiftmodule'));
    localObjects.add(resolve(dirname(final), name + '.LinkFileList'));
    inspectModule(name);
    inspectLink(final, localObjects);
  }
  if (snapshot) {
    const archive = records.find(f => f.endsWith('/ExactSnapshot_libtool_dependency_info.dat'));
    if (!archive) refuse('missing ExactSnapshot archive dependency record');
    inspectLink(archive);
  }
}

/** An ambient search root can change even a conditional Swift import that previously found no module. */
export function assertRepackIncludePaths(env) {
  for (const name of ['EXACT_LAUNCH_PARTS', 'EXACT_LAUNCH_PARTS_TARGET', 'CPATH', 'C_INCLUDE_PATH', 'CPLUS_INCLUDE_PATH', 'OBJC_INCLUDE_PATH', 'OBJCPLUS_INCLUDE_PATH']) {
    if (env[name]) refuse(`custom ${name} requires a full archive`);
  }
}

export function moduleDependencyMap(directory, sources) {
  mkdirSync(directory, { recursive: true });
  const map = Object.fromEntries(sources.map((s,i) => [s, { object: resolve(directory, i + '.o'), dependencies: resolve(directory, i + '.d') }]));
  const output = resolve(directory, 'outputs.json');
  writeFileSync(output, JSON.stringify(map));
  return map;
}

/** A production base compiles its module with dependency output, even when an ordinary archive has cached the dylib. */
export async function compileRepackModule({ args, directory, sources, sdk, staged, startApple, beside, authored }) {
  const map = moduleDependencyMap(directory, sources);
  const step = startApple('xcrun', [...args, '-emit-dependencies', '-output-file-map', resolve(directory, 'outputs.json')],
    resolve(directory, 'compile.log'), { authored });
  beside.push(step);
  await step.done();
  assertModuleDependencies(map, sdk, sources, staged);
}

export function assertModuleDependencies(map, sdk, sources, stagedDirectories) {
  const developer = realpathSync(sdk).split('/Platforms/')[0];
  const known = new Set(sources.map(file => realpathSync(file)));
  const staged = stagedDirectories.filter(existsSync).map(dir => realpathSync(dir));
  for (const { dependencies } of Object.values(map)) {
    for (const input of appleCompilerPaths(expectedFile(dependencies).toString())) {
      if (known.has(input)) continue;
      const path = realpathSync(input);
      if (!systemPath(path, developer) && !known.has(path) && !staged.some(dir => inside(dir, path)))
        refuse(`untracked app module compiler input ${input}`);
      known.add(input);
    }
  }
}

/** A reusable arm links from fresh objects whose compiler and linker records belong to this invocation. */
export async function compileRepackArm({ state, args, sources, staged, sdk, directory, built, startApple, beside, prepare }) {
  if (prepare) await prepare();
  const developer = realpathSync(sdk).split('/Platforms/')[0];
  const objects = args.filter(arg => arg.endsWith('.o'));
  const swift = sources.filter(file => file.endsWith('.swift'));
  const map = moduleDependencyMap(directory, swift);
  const record = resolve(directory, 'link.dat');
  const step = startApple('xcrun', [...args, '-emit-dependencies', '-output-file-map', resolve(directory, 'outputs.json'),
    '-Xlinker', '-dependency_info', '-Xlinker', record], resolve(directory, 'compile.log'));
  beside.push(step);
  await step.done();
  const own = new Set(staged ? swift.map(file => realpathSync(file)) : []);
  const inputs = [...objects.map(object => object + '.d'), ...Object.values(map).map(row => row.dependencies)];
  for (const dep of inputs) {
    for (const path of appleCompilerPaths(expectedFile(dep).toString())) {
      if (!systemPath(path, developer) && !own.has(realpathSync(path))) hostInput(state, path);
    }
  }
  const linked = new Set([...objects, ...Object.values(map).map(row => row.object)].map(file => realpathSync(file)));
  for (const path of linkedFiles(state, record, developer, [directory, dirname(built)])) {
    if (systemPath(path, developer)) continue;
    if (!linked.delete(realpathSync(path))) refuse(`untracked arm link input ${path}`);
  }
  if (linked.size) refuse('the arm link does not account for its compiled objects');
}

export function widgetDependencyArgs(directory, sources, wholeModule) {
  moduleDependencyMap(directory, wholeModule ? [''] : sources);
  return ['-emit-executable', '-emit-module', '-emit-module-path', resolve(directory, 'ExactWidgets.swiftmodule'), '-emit-dependencies', '-output-file-map', resolve(directory, 'outputs.json'), '-Xlinker', '-dependency_info', '-Xlinker', resolve(directory, 'link.dat')];
}

export function widgetInputs(state, directory, sdk, generated, shared) {
  const developer = realpathSync(sdk).split('/Platforms/')[0], map = JSON.parse(expectedFile(resolve(directory, 'outputs.json')));
  const objects = new Set(Object.values(map).map(row => realpathSync(row.object)));
  const libraries = new Set([resolve(directory, 'ExactWidgets.swiftmodule'), ...(shared ? [shared.snapshotArchive, resolve(shared.framework, 'ExactCore')] : [])].map(p => realpathSync(p)));
  const generatedFiles = new Set([realpathSync(generated), ...(shared ? files(resolve(shared.framework, 'Modules')).map(p => realpathSync(p)) : [])]);
  const visited = new Set();
  for (const row of Object.values(map)) compilerReads(state, row.dependencies, { scratch: directory, developer, generated: generatedFiles, visited });
  const search = shared ? [realpathSync(dirname(shared.framework)), realpathSync(dirname(shared.snapshotArchive))] : [];
  for (const input of linkedFiles(state, resolve(directory, 'link.dat'), developer, search)) {
    if (systemPath(input, developer)) continue;
    const path = existsSync(input) ? realpathSync(input) : input;
    if (!objects.delete(path) && !libraries.has(path)) refuse(`untracked widget link input ${basename(input)}`);
  }
  if (objects.size) refuse('the widget link does not account for its compiled objects');
}

export function assertRepackSource(file, source) {
  if (/#(?:file(?:Path)?\b|sourceLocation\b)/.test(source)) refuse(`Swift source ${basename(file)} embeds its compile path`);
}

export function assertPathIndependent(files) {
  for (const file of files) assertRepackSource(file, readFileSync(file, 'utf8'));
}

/** Every Mach-O shipped in a reusable base must have a producer with evidence.
 * This includes nested extension/framework contents and executables in resources. */
export function assertImageInventory(bundle, expected, machOType) {
  const missing = new Set(expected);
  if (missing.size !== expected.length) refuse('multiple native inputs place the same binary in the archive');
  for (const path of files(bundle)) {
    const type = machOType(path);
    if (type === null || (type === 10 && path.includes('.dSYM/Contents/Resources/DWARF/'))) continue;
    const name = relative(bundle, path);
    if (!missing.delete(name)) refuse(`no native input record for ${name}`);
  }
  if (missing.size) refuse(`missing archive image ${[...missing][0]}`);
}

export function bundleImages(executable, frameworks, widget) {
  return [executable, ...frameworks.map(name => `Frameworks/${name}.framework/${name}`),
    ...(widget ? ['PlugIns/ExactWidgets.appex/ExactWidgets'] : [])].sort();
}
