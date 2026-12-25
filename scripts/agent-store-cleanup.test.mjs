import { expect, test } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { driveStore, exclusiveWebStore, removeDriveStore } from './agent-launch.mjs';
import { sweepTestStores } from './agent-test.mjs';
import { resolveApp } from './app.mjs';

test('exclusiveWebStore removes browser-owner on failed launch once Chrome exit is confirmed, and keeps it when unconfirmed', async () => {
  const base = mkdtempSync(resolve(tmpdir(), 'exact-web-store-cleanup-'));
  const env = { XDG_CACHE_HOME: base, HOME: base };
  const app = resolveApp('caltrain');
  try {
    // Launch fails AFTER Chrome started, and Chrome's exit is confirmed -> browser-owner is removed so removeDriveStore cleans up.
    const confirmedOpts = { app: 'caltrain', browser: 'chrome', storage: 'failed-exited', env };
    const confirmedStore = driveStore(app, confirmedOpts.storage, env);
    mkdirSync(confirmedStore.profile, { recursive: true });
    await expect(exclusiveWebStore(confirmedOpts, async ({ beforeSpawn, onProcess, onExitConfirmed }) => {
      beforeSpawn();
      onProcess({ pid: 999999 });
      onExitConfirmed();
      throw new Error('page never booted');
    })).rejects.toThrow('page never booted');
    expect(existsSync(resolve(`${confirmedStore.base}-locks`, confirmedOpts.storage, 'browser-owner'))).toBe(false);
    expect(await removeDriveStore(confirmedStore, confirmedOpts.storage)).toBe(true);
    expect(existsSync(confirmedStore.profile)).toBe(false);
    expect(existsSync(resolve(`${confirmedStore.base}-locks`, confirmedOpts.storage))).toBe(false);

    // Launch fails AFTER Chrome started, and exit is NOT confirmed -> browser-owner stays so removeDriveStore retains the profile.
    const survivingOpts = { app: 'caltrain', browser: 'chrome', storage: 'failed-alive', env };
    const survivingStore = driveStore(app, survivingOpts.storage, env);
    mkdirSync(survivingStore.profile, { recursive: true });
    await expect(exclusiveWebStore(survivingOpts, async ({ beforeSpawn, onProcess }) => {
      beforeSpawn();
      onProcess({ pid: process.pid });
      throw new Error('Chrome did not exit');
    })).rejects.toThrow('Chrome did not exit');
    expect(existsSync(resolve(`${survivingStore.base}-locks`, survivingOpts.storage, 'browser-owner'))).toBe(true);
    expect(await removeDriveStore(survivingStore, survivingOpts.storage)).toBe(false);
    expect(existsSync(survivingStore.profile)).toBe(true);
  } finally {
    rmSync(base, { recursive: true, force: true });
  }
});

test('a browser that does not exit after a test leaves the results of the file standing', () => {
  const dir = mkdtempSync(resolve(tmpdir(), 'exact-unclean-close-'));
  const script = resolve(dir, 'check.mjs'), module = name => JSON.stringify(new URL(name, import.meta.url).href);
  writeFileSync(resolve(dir, 'app.contract'), 'component App\n  view\n    button "Press" testId="p"\n');
  writeFileSync(resolve(dir, 'app.test.contract'), 'test "first"\n  tap "p"\n\ntest "second"\n  tap "p"\n');
  writeFileSync(script, `
    import { mock } from 'bun:test';
    import * as agent from ${module('./agent.mjs')};
    let opened = 0;
    mock.module(${module('./agent.mjs')}, () => ({
      ...agent,
      open: async () => {
        const first = !opened++;
        return {
          host: 'web', session: 'main', now: 0,
          op: async () => ({ clock: 0, lines: [] }), tap: async () => ({ tapped: 1 }),
          clock: async () => ({ clock: 0, settled: true }), logs: async () => ({ lines: [] }),
          state: async () => ({ mutationRequests: 0, slots: {}, pending: [], failed: {} }),
          close: async () => { if (first) throw new Error('Chrome 7 did not exit'); },
        };
      },
    }));
    const { runTests } = await import(${module('./agent-test.mjs')});
    const { passed, failed, results, unclean } = await runTests({
      host: 'web', app: ${JSON.stringify(dir)}, file: ${JSON.stringify(resolve(dir, 'app.test.contract'))}, noCache: true });
    console.log(JSON.stringify({ passed, failed, names: results.map(r => r.name), unclean }));
  `);
  try {
    const run = spawnSync(process.execPath, [script], { encoding: 'utf8', timeout: 180_000 });
    expect(run.status, run.stdout + run.stderr).toBe(0);
    expect(JSON.parse(run.stdout.trim().split('\n').at(-1))).toEqual({
      passed: 2, failed: 0, names: ['first', 'second'], unclean: ['first: Chrome 7 did not exit'],
    });
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}, 180_000);

test('sweepTestStores preserves dead-driver stores held by a live browser-owner or SingletonLock and sweeps unheld ones', () => {
  const root = mkdtempSync(resolve(tmpdir(), 'exact-sweep-stores-'));
  const base = resolve(root, 'agent-web-abc'), locks = `${base}-locks`;
  const deadDriver = 2147483000;
  const host = hostname();
  const liveOwner = `${host}-${process.pid}`;
  const deadOwner = `${host}-${deadDriver}`;
  try {
    const ownedByRecord = `app.test.r${deadDriver}-aaaaaa.t0`;
    const ownedBySingleton = `app.test.r${deadDriver}-bbbbbb.t0`;
    const staleStore = `app.test.r${deadDriver}-cccccc.t0`;
    const liveDriver = `app.test.r${process.pid}-dddddd.t0`;

    for (const name of [ownedByRecord, ownedBySingleton, staleStore, liveDriver]) {
      mkdirSync(resolve(base, name), { recursive: true });
      mkdirSync(resolve(locks, name), { recursive: true });
    }
    writeFileSync(resolve(locks, ownedByRecord, 'browser-owner'), liveOwner);
    // Empty browser-owner (driver died before recording PID), live SingletonLock.
    writeFileSync(resolve(locks, ownedBySingleton, 'browser-owner'), '');
    symlinkSync(liveOwner, resolve(base, ownedBySingleton, 'SingletonLock'));
    // Dead browser-owner and dead SingletonLock -> safe to sweep.
    writeFileSync(resolve(locks, staleStore, 'browser-owner'), deadOwner);
    symlinkSync(deadOwner, resolve(base, staleStore, 'SingletonLock'));

    sweepTestStores(base, 'app.test');

    expect(existsSync(resolve(base, ownedByRecord))).toBe(true);
    expect(existsSync(resolve(locks, ownedByRecord))).toBe(true);
    expect(existsSync(resolve(base, ownedBySingleton))).toBe(true);
    expect(existsSync(resolve(locks, ownedBySingleton))).toBe(true);
    expect(existsSync(resolve(base, liveDriver))).toBe(true);
    expect(existsSync(resolve(base, staleStore))).toBe(false);
    expect(existsSync(resolve(locks, staleStore))).toBe(false);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
