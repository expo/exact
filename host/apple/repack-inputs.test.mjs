import { expect, test } from 'bun:test';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, realpathSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { RepackRefused } from '../../scripts/repack-refusal.mjs';
import { machOType } from './assets.mjs';
import { validateIOSArchive } from './bundle.mjs';
import { moduleSourceDigest } from './module-sources.mjs';
import { assertModuleDependencies, assertRepackIncludePaths, moduleDependencyMap, assertAppleBuildTools, assertImageInventory, assertSwiftSelection, cargoRepackConfiguration, checkHostInputs, sealHostInputs, linkerInputs, swiftHostScratch, swiftProductInputs } from './repack-inputs.mjs';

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
  const record = name => writeFileSync(final, Buffer.from(`\x10${resolve(app, 'main.o')}\0\x10${resolve(bin, name)}\0`));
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
