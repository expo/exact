import { expect, test } from 'bun:test';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, statSync, symlinkSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { relative, resolve } from 'node:path';
import { appleToolDigest, buildRecipe } from './repack-recipe.mjs';
import { RepackRefused } from '../../scripts/repack-refusal.mjs';
import { machOType } from './assets.mjs';
import { validateIOSArchive } from './bundle.mjs';
import { moduleSourceDigest } from './module-sources.mjs';
import { compileRepackArm, assertModuleDependencies, assertRepackIncludePaths, moduleDependencyMap, assertAppleBuildTools, assertImageInventory, assertSwiftSelection, cargoRepackConfiguration, checkHostInputs, sealHostInputs, linkerInputs, swiftHostScratch, swiftProductInputs } from './repack-inputs.mjs';

function fixture(run) {
  const dir = mkdtempSync(resolve(tmpdir(), 'exact-repack-evidence-'));
  try { run(dir); } finally { rmSync(dir, { recursive: true, force: true }); }
}

test.skipIf(process.platform !== 'darwin')('Swift resolves Make-escaped module paths and refuses headers outside the staged inputs', () => fixture(dir => {
  const sdk = execFileSync('xcrun', ['--sdk', 'iphoneos', '--show-sdk-path'], { encoding: 'utf8' }).trim();
  const includes = resolve(dir, 'include'), source = resolve(dir, 'Client $$5 #2.swift'), output = resolve(dir, 'build');
  mkdirSync(includes);
  writeFileSync(resolve(includes, 'module.modulemap'), 'module OrderConfig { header "OrderConfig.h" export * }\n');
  writeFileSync(resolve(includes, 'OrderConfig.h'), 'enum { orderLimit = 31 };\n');
  writeFileSync(source, 'import OrderConfig\npublic func checkoutLimit() -> Int { Int(orderLimit) }\n');
  const map = moduleDependencyMap(output, [source]);
  const env = { ...process.env, CPATH: includes };
  execFileSync('xcrun', ['--sdk', 'iphoneos', 'swiftc', '-parse-as-library', '-emit-library', '-O', '-target', 'arm64-apple-ios17.0',
    '-sdk', sdk, '-emit-dependencies', '-output-file-map', resolve(output, 'outputs.json'), source, '-o', resolve(dir, 'Client.dylib')], { env });
  expect(() => assertModuleDependencies(map, sdk, [source], [])).toThrow(RepackRefused);
  expect(() => assertModuleDependencies(map, sdk, [source], [includes])).not.toThrow();
  expect(() => assertRepackIncludePaths(env)).toThrow('custom CPATH');
}));

test.skipIf(process.platform !== 'darwin')('a repack checks the header selected by the sound compiler and rejects undeclared service libraries', async () => {
  const root = resolve(import.meta.dir, '../..'), source = mkdtempSync(resolve(import.meta.dir, '.arm-input-'));
  const output = realpathSync(mkdtempSync(resolve(tmpdir(), 'exact-arm-link-')));
  try {
    const sdk = execFileSync('xcrun', ['--sdk', 'iphoneos', '--show-sdk-path'], { encoding: 'utf8' }).trim();
    const target = ['-target', 'arm64-apple-ios17.0'];
    const object = resolve(output, 'header.o'), header = resolve(source, 'nested.h'), swift = resolve(source, 'Arm.swift');
    const selectHeader = name => {
      rmSync(header, { force: true });
      symlinkSync(name, header);
    };
    writeFileSync(resolve(source, 'first.h'), '#define LIMIT 31\n');
    writeFileSync(resolve(source, 'second.h'), '#define LIMIT 47\n');
    writeFileSync(resolve(source, 'same.h'), '#define LIMIT 31\n');
    selectHeader('first.h');
    writeFileSync(resolve(source, 'public.h'), '#include "nested.h"\n');
    writeFileSync(resolve(source, 'header.c'), '#include "public.h"\nint limit(void) { return LIMIT; }\n');
    const compileObject = () => execFileSync('xcrun', ['--sdk', 'iphoneos', 'clang', ...target, '-MD', '-MF', object + '.d', '-c', resolve(source, 'header.c'), '-o', object]);
    compileObject();
    const original = readFileSync(object);
    writeFileSync(swift, '@_silgen_name("limit") func limit() -> Int32\npublic func orderLimit() -> Int32 { limit() }');
    const recipe = buildRecipe(root);
    const state = { files: Object.fromEntries(recipe.files.map(name => [name, null])), targets: { 'host/apple/Sources/ExactIOS': null }, absentRecipe: recipe.absent };
    const compile = (name, link) => {
      const built = resolve(output, name + '.dylib');
      return compileRepackArm({ state, sdk, sources: [swift], directory: resolve(output, name), built, beside: [],
        args: ['--sdk', 'iphoneos', 'swiftc', '-parse-as-library', '-emit-library', '-sdk', sdk, ...target, swift, ...link, '-o', built],
        startApple: (cmd, args) => ({ done: () => execFileSync(cmd, args) }) });
    };
    await compile('Sound', [object]);
    sealHostInputs(state, Date.now());
    checkHostInputs(state);
    selectHeader('second.h');
    compileObject();
    expect(readFileSync(object).equals(original)).toBe(false);
    expect(() => checkHostInputs(state)).toThrow(relative(root, header));
    selectHeader('same.h');
    expect(() => checkHostInputs(state)).toThrow(relative(root, header));
    selectHeader('first.h');
    checkHostInputs(state);
    execFileSync('xcrun', ['libtool', '-static', '-o', resolve(output, 'libFixture.a'), object]);
    await expect(compile('Service', ['-L', output, '-lFixture'])).rejects.toThrow('untracked arm link input');
  } finally { rmSync(source, { recursive: true, force: true }); rmSync(output, { recursive: true, force: true }); }
}, 60_000);

test('a custom Cargo cfg, profile, linker or build-script environment requires a full archive', () => fixture(dir => {
  const project = resolve(dir, 'project/shell'), config = resolve(dir, 'project/.cargo');
  mkdirSync(project, { recursive: true });
  mkdirSync(config);
  const configuration = () => cargoRepackConfiguration([project], {}, resolve(dir, 'home'));
  expect(configuration()).toEqual([]);
  writeFileSync(resolve(config, 'config.toml'), '[unstable]\ncargo-lints = true');
  expect(configuration()).toHaveLength(1);
  for (const body of ['[build]\nrustflags = ["--cfg", "brand_two"]', '[profile.release]\nlto = true',
    '[unstable]\ncargo-lints = true\nbuild-std = ["std"]',
    '[target.aarch64-apple-ios]\nlinker = "custom-ld"', '[env]\nBRAND_LIBRARY = "custom"']) {
    writeFileSync(resolve(config, 'config.toml'), body);
    expect(configuration).toThrow(RepackRefused);
  }
  rmSync(resolve(config, 'config.toml'));
  expect(() => cargoRepackConfiguration([project], { CARGO_ENCODED_RUSTFLAGS: '-Clink-arg=/other.a' }, dir)).toThrow(RepackRefused);
}));

test('the build recipe follows imports, re-exports and optional imports into scripts', () => fixture(dir => {
  mkdirSync(resolve(dir, 'host/apple'), { recursive: true });
  mkdirSync(resolve(dir, 'scripts'));
  writeFileSync(resolve(dir, 'host/apple/build.mjs'), "export { flags } from './link.mjs'");
  writeFileSync(resolve(dir, 'host/apple/link.mjs'), "import '../../scripts/flags'; export const flags = () => import('./optional.mjs')");
  writeFileSync(resolve(dir, 'scripts/flags.ts'), "import '../host/apple/link.mjs'");
  const closure = buildRecipe(dir);
  expect(closure.files).toContain('scripts/flags.ts');
  expect(closure.absent).toContain('host/apple/optional.mjs');
  writeFileSync(resolve(dir, 'host/apple/optional.mjs'), 'export default true');
  expect(buildRecipe(dir).files).toContain('host/apple/optional.mjs');
}));

test('the same SDK and compiler versions cannot hide different header, linker stub or tool bytes', () => fixture(dir => {
  const sdk = resolve(dir, 'SDK'), tool = resolve(dir, 'swiftc');
  mkdirSync(sdk);
  const inputs = [resolve(sdk, 'Store.h'), resolve(sdk, 'Store.tbd'), tool];
  for (const path of inputs) writeFileSync(path, 'original');
  const signature = () => appleToolDigest(sdk, [tool]), initial = signature();
  for (const path of inputs) {
    writeFileSync(path, 'modified');
    expect(signature()).not.toBe(initial);
    writeFileSync(path, 'original');
    expect(signature()).toBe(initial);
  }
}));

test('a different Swift compiler or SDK cannot restamp an existing executable', () => {
  const build = { assets: { stamp: 'Swift A' } };
  const sdk = { DTXcode: '2700', DTXcodeBuild: 'X', DTSDKBuild: 'Y', DTPlatformBuild: 'Y', DTSDKName: 'iphoneos27.0' };
  assertAppleBuildTools(build, 'Swift A', sdk, sdk);
  expect(() => assertAppleBuildTools(build, 'Swift B', sdk, sdk)).toThrow(RepackRefused);
  for (const key of Object.keys(sdk)) expect(() => assertAppleBuildTools(build, 'Swift A', sdk, { ...sdk, [key]: 'other' })).toThrow(RepackRefused);
});

test('an app without widgets cannot reuse an intents-free host when the target enables intents', () => {
  const settings = { testing: false, intentFiles: false };
  const base = { extensions: [], link: 'markdown,video', ...settings };
  assertSwiftSelection(base, new Set(), base.link, settings);
  expect(() => assertSwiftSelection(base, new Set(['intents']), base.link, settings)).toThrow(RepackRefused);
  expect(() => assertSwiftSelection(base, new Set(), 'video', settings)).toThrow(RepackRefused);
});

test('a native image needs a producer even when it is nested in resources', () => fixture(dir => {
  const image = Buffer.alloc(16);
  image.writeUInt32LE(0xfeedfacf); image.writeUInt32LE(2, 12);
  writeFileSync(resolve(dir, 'Guest'), image);
  assertImageInventory(dir, ['Guest'], machOType);
  mkdirSync(resolve(dir, 'assets'));
  writeFileSync(resolve(dir, 'assets/data'), image);
  expect(() => assertImageInventory(dir, ['Guest'], machOType)).toThrow(/assets\/data/);
  rmSync(resolve(dir, 'Guest'));
  expect(() => assertImageInventory(dir, ['assets/data', 'Guest'], machOType)).toThrow(/missing archive image Guest/);
}));

test('an app module using a staged file path or a different generated package adapter cannot reuse the base', () => fixture(dir => {
  const file = resolve(dir, 'Module.swift'), sources = { moduleSources: [file], packageSources: [] };
  writeFileSync(file, 'let name = #filePath');
  expect(() => moduleSourceDigest({ ...sources, packages: [] })).toThrow(RepackRefused);
  for (const body of ['#sourceLocation(file: "Store.swift", line: 1)\n#sourceLocation()\nlet name = #filePath', '#sourceLocation(file: "Store.swift", line: 1)\nlet value = 1']) {
    writeFileSync(file, body);
    expect(() => moduleSourceDigest({ ...sources, packages: [] })).toThrow(RepackRefused);
  }
  writeFileSync(file, 'let name = "Guest"');
  expect(moduleSourceDigest({ ...sources, packages: [{ className: 'First' }] }))
    .not.toBe(moduleSourceDigest({ ...sources, packages: [{ className: 'Second' }] }));
}));

test('the final link selects capability and header dependencies and rejects an unrecorded object', () => fixture(temp => {
  const dir = realpathSync(temp), root = resolve(import.meta.dir, '../..'), bin = resolve(dir, 'out/Products/Release-iphoneos');
  const build = resolve(dir, 'out/Intermediates.noindex/Exact.build/Release-iphoneos');
  const app = resolve(build, 'ExactIOS-p.build/Objects-normal/arm64'), capability = resolve(build, 'ExactMarkdown-t.build/Objects-normal/arm64');
  const sdk = resolve(dir, 'Developer/Platforms/iPhoneOS.platform/SDK');
  for (const path of [bin, app, capability, sdk]) mkdirSync(path, { recursive: true });
  const main = resolve(root, 'host/apple/Sources/ExactIOS/main.swift'), markdown = resolve(root, 'host/apple/Sources/ExactMarkdown/MarkdownHost.swift');
  const header = 'host/apple/include/exact_canvas.h';
  writeFileSync(resolve(app, 'ExactIOS-primary.d'), `app.o: ${main}\n`);
  writeFileSync(resolve(app, 'ExactIOS-OutputFileMap.json'), JSON.stringify({ [main]: { object: resolve(app, 'main.o') } }));
  writeFileSync(resolve(capability, 'ExactMarkdown-primary.d'), `cap.o: ${markdown} ${resolve(root, header)}\n`);
  const final = resolve(app, 'ExactIOS_dependency_info.dat');
  const absent = '/usr/local/lib/ExactMissingFixture.dylib';
  const c = resolve(build, 'CExactLaunch-t.build/Objects-normal/arm64');
  mkdirSync(c, { recursive: true });
  const link = (inputs, output) => '\0ld\0' + inputs.map(path => '\x10' + path + '\0').join('') + '\x40' + output + '\0';
  writeFileSync(resolve(c, 'CExactLaunch_dependency_info.dat'), link(['launch.o', 'second.o'].map(name => resolve(c, name)), resolve(bin, 'CExactLaunch.o')));
  for (const [name, file] of [['launch', header], ['second', 'host/apple/include/exact_notifications.h']])
    writeFileSync(resolve(c, name + '.d'), `object: ${resolve(root, file)}\n`);
  const record = name => writeFileSync(final, link([resolve(app, 'main.o'), resolve(bin, 'CExactLaunch.o'), resolve(bin, name)], resolve(bin, 'ExactIOS')).replace('\x40', '\x11' + absent + '\0\x40'));
  const collect = () => {
    const state = { files: {}, targets: {} };
    swiftProductInputs(state, { bin, product: 'ExactIOS', sdk });
    sealHostInputs(state, Date.now());
    return state;
  };
  record('ExactMarkdown.o');
  const receipt = collect();
  checkHostInputs(receipt);
  expect(receipt.targets['host/apple/Sources/ExactMarkdown']).toBeDefined();
  expect(receipt.files['host/apple/include/exact_notifications.h']).toBeDefined();
  expect(receipt.absentLinkInputs[absent]).toBe(true);
  if (statSync('/Library/Frameworks', { throwIfNoEntry: false })) {
    receipt.absentLinkInputs['/Library/Frameworks'] = true;
    expect(() => checkHostInputs(receipt)).toThrow('linker search now finds');
    delete receipt.absentLinkInputs['/Library/Frameworks'];
  }
  expect(receipt.files['host/apple/link.mjs']).toBeDefined();
  const linkDigest = receipt.files['host/apple/link.mjs'];
  receipt.files['host/apple/link.mjs'] = 'other frameworks';
  expect(() => checkHostInputs(receipt)).toThrow('host/apple/link.mjs');
  receipt.files['host/apple/link.mjs'] = linkDigest;
  receipt.files[header] = 'different';
  expect(() => checkHostInputs(receipt)).toThrow(header);
  record('NewCapability.o');
  expect(collect).toThrow(/no compiler dependency output/);
}));

test.skipIf(process.platform !== 'darwin')('a production base compiles the current Swift source after a same-size, same-mtime edit', () => fixture(dir => {
  writeFileSync(resolve(dir, 'Package.swift'), '// swift-tools-version: 6.0\nimport PackageDescription\nlet package = Package(name: "Limit", targets: [.executableTarget(name: "Limit")])');
  const sources = resolve(dir, 'Sources/Limit'), file = resolve(sources, 'main.swift'), time = new Date(1_700_000_000_000);
  mkdirSync(sources, { recursive: true });
  const build = (value, invocation) => {
    writeFileSync(file, `print(${value})\n`);
    utimesSync(file, time, time);
    mkdirSync(invocation);
    const scratch = swiftHostScratch(resolve(dir, 'shared'), false, invocation);
    const args = ['build', '-c', 'release', '--product', 'Limit', '--scratch-path', scratch];
    execFileSync('swift', args, { cwd: dir });
    const bin = execFileSync('swift', [...args, '--show-bin-path'], { cwd: dir, encoding: 'utf8' }).trim();
    return execFileSync(resolve(bin, 'Limit'), { encoding: 'utf8' }).trim();
  };
  expect(build(31, resolve(dir, 'first'))).toBe('31');
  expect(build(47, resolve(dir, 'second'))).toBe('47');
}), 60_000);

test.skipIf(process.platform !== 'darwin')('a base receipt cannot attest Swift edited after compilation, even with its mtime restored', () => fixture(dir => {
  const checkout = realpathSync(dir), target = 'host/apple/Sources/Store', file = target + '/Limit.swift';
  const source = resolve(checkout, file);
  mkdirSync(resolve(checkout, target), { recursive: true });
  writeFileSync(source, 'public let orderLimit = 31');
  const before = statSync(source);
  const sdk = execFileSync('xcrun', ['--sdk', 'iphoneos', '--show-sdk-path'], { encoding: 'utf8' }).trim();
  const started = Date.now(), inputs = { files: { [file]: null }, targets: { [target]: null } };
  execFileSync('xcrun', ['swiftc', '-target', 'arm64-apple-ios17.0', '-sdk', sdk, '-c', source, '-o', resolve(checkout, 'Limit.o')]);
  sealHostInputs(inputs, started, checkout);
  expect(inputs.files[file]).toMatch(/^[a-f0-9]{64}$/);

  writeFileSync(resolve(checkout, target, 'New.swift'), 'public let newLimit = 47');
  expect(() => sealHostInputs(inputs, started, checkout)).toThrow(target);
  writeFileSync(source, 'public let orderLimit = 47');
  utimesSync(source, before.atime, before.mtime);
  expect(() => sealHostInputs(inputs, started, checkout)).toThrow(file);
}));

test('a partial linker dependency record cannot authorize a repack', () => fixture(dir => {
  const file = resolve(dir, 'link.dat');
  writeFileSync(file, Buffer.from('\0ld\0\x10/lib/libStore.tbd\0'));
  expect(() => linkerInputs(file)).toThrow(RepackRefused);
  writeFileSync(file, Buffer.from([0x10, 0x61]));
  expect(() => linkerInputs(file)).toThrow(RepackRefused);
  writeFileSync(file, Buffer.from([0x10, 0x61, 0, 0x34, 0x62, 0]));
  expect(() => linkerInputs(file)).toThrow(RepackRefused);
}));

test('both iOS archive paths reject a loose dylib and an undeclared bundle resource grant', () => fixture(dir => {
  mkdirSync(resolve(dir, 'Frameworks'));
  const validate = grants => validateIOSArchive(dir, null, { manifest: {} }, grants, { production: true, archive: false });
  expect(() => validate('fs.read bundle:/Resources/private')).toThrow(/no host declares/);
  writeFileSync(resolve(dir, 'Frameworks/Loose.dylib'), '');
  expect(() => validate('')).toThrow(/loose libraries/);
}));
