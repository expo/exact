import { expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { createBuildCache } from './build-cache.mjs';

// A save under a key whose entry went stale (a dependency changed) used to keep the stale entry and discard the new one.
test('a plan saved under a stale entry\'s key replaces it', () => {
  const dir = mkdtempSync(resolve(tmpdir(), 'exact-dx-cache-'));
  try {
    const appDir = resolve(dir, 'app');
    const gen1 = resolve(dir, 'gen1');
    const gen2 = resolve(dir, 'gen2');
    const restoreDir = resolve(dir, 'restore');
    const cacheDir = resolve(dir, 'cache');
    mkdirSync(appDir, { recursive: true });
    mkdirSync(gen1, { recursive: true });
    mkdirSync(gen2, { recursive: true });
    mkdirSync(restoreDir, { recursive: true });

    const dep = resolve(appDir, 'dep.contract');
    writeFileSync(resolve(appDir, 'app.contract'), 'component App\n  view\n    text "hi"\n');
    writeFileSync(resolve(appDir, 'app.json'), '{"name":"t"}');
    writeFileSync(dep, '// v1\n');

    const cache = createBuildCache(resolve(import.meta.dir, '../..'), { EXACT_WEB_CACHE_DIR: cacheDir });
    const key = 'test-root-key';

    // Save v1
    writeFileSync(resolve(gen1, 'app.js'), 'v1');
    writeFileSync(resolve(gen1, 'plan-sources.json'), JSON.stringify([[dep, 'sha-v1']]));
    cache.savePlan(key, { gen: gen1, appDir, manifest: {}, stdout: 'out-v1', stderr: '' });

    // Edit dep -> v2 (root key unchanged, dep sha changed)
    writeFileSync(dep, '// v2\n');
    expect(cache.restorePlan(key, restoreDir)).toBeNull();

    // Save v2 under same root key; must overwrite stale v1 entry rather than discarding tmpDir
    writeFileSync(resolve(gen2, 'app.js'), 'v2');
    writeFileSync(resolve(gen2, 'plan-sources.json'), JSON.stringify([[dep, null]]));
    cache.savePlan(key, { gen: gen2, appDir, manifest: {}, stdout: 'out-v2', stderr: '' });

    const hit = cache.restorePlan(key, restoreDir);
    expect(hit).not.toBeNull();
    expect(hit.stdout).toBe('out-v2');
    expect(readFileSync(resolve(restoreDir, 'app.js'), 'utf8')).toBe('v2');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

