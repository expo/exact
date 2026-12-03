import { expect, test } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { relative, resolve } from 'node:path';
import { compilerPaths } from '../../scripts/cargo-dep-info.mjs';
import { rustCompilationDigest } from './native-extras.mjs';

test('a linked native dependency and a file included outside its crate both bind the repack receipt', () => {
  const root = mkdtempSync(resolve(tmpdir(), 'exact-repack-rust-'));
  try {
    const dependency = resolve(root, 'native.rs'), branding = resolve(root, 'branding.txt');
    mkdirSync(resolve(root, 'ios/src'), { recursive: true });
    writeFileSync(branding, 'first');
    writeFileSync(dependency, 'pub fn native_method() -> u8 { 1 }');
    writeFileSync(resolve(root, 'ios/src/lib.rs'), 'pub use native::native_method; pub const BRAND: &str = include_str!("../../branding.txt");');
    function receipt() {
      const inputs = new Map();
      for (const [name, source, deps] of [['native', 'native.rs', []], ['app', 'ios/src/lib.rs', ['--extern', 'native=libnative.rlib']]]) {
        const built = spawnSync('rustc', ['--edition=2021', '--crate-type=rlib', '--crate-name', name, '--emit=dep-info,link', ...deps, source], { cwd: root, encoding: 'utf8' });
        expect(built.status, built.stderr).toBe(0);
        for (const path of compilerPaths(readFileSync(resolve(root, name + '.d'), 'utf8'), root)) {
          inputs.set(path, { name: relative(root, path), sha256: createHash('sha256').update(readFileSync(path)).digest('hex') });
        }
      }
      return rustCompilationDigest({ inputs, absent: new Map(), directories: new Map(), links: new Map(), configuration: {} });
    }
    const base = receipt();
    writeFileSync(branding, 'second');
    expect(receipt()).not.toBe(base);
    writeFileSync(branding, 'first');
    expect(receipt()).toBe(base);
    writeFileSync(dependency, 'pub fn native_method() -> u8 { 2 }');
    expect(receipt()).not.toBe(base);
  } finally { rmSync(root, { recursive: true, force: true }); }
});
