import { expect } from 'bun:test';
import { spawnSync } from 'node:child_process';
import * as fs from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { generateKeyPairSync } from 'node:crypto';
import { need } from './coverage.mjs';
import { DirectoryOrigin, sha256 } from './origin.mjs';
import { EXE } from './paths.mjs';
import { streamCandidates } from './publisher.mjs';

const target = resolve(import.meta.dir, '..', process.env.CARGO_TARGET_DIR || 'target', 'debug');
const compiler = resolve(target, `contract${EXE}`), graph = resolve(target, `exact-bake${EXE}`);
const missing = [compiler, graph].filter(tool => !fs.existsSync(tool));

need('fixture', missing.length ? 'cargo build -p contract -p exact-bake' : null)('an app-only update carries the Live Activity fixture', async () => {
  const fixture = resolve(import.meta.dir, '../apps/activity-fixture');
  const { app: identity, live_activities } = JSON.parse(fs.readFileSync(resolve(fixture, 'app.json'), 'utf8'));
  const root = fs.mkdtempSync(resolve(tmpdir(), 'exact-push-activities-'));
  const env = { ...process.env, EXACT_UPDATE_TRUST: 'production', EXACT_GAME_PROOF_PROFILE: 'release' };
  const run = (tool, args) => {
    const result = spawnSync(tool, args, { env, encoding: 'utf8' });
    expect(result.status, result.error?.message ?? result.stderr).toBe(0);
    return result.stdout;
  };
  try {
    const { publicKey } = generateKeyPairSync('ed25519');
    const raw = publicKey.export({ type: 'spki', format: 'der' }).subarray(-32).toString('base64');
    const manifest = { app: identity, live_activities, deploy: { store: { ios: 'A' }, signing: { key: 'test', keys: { test: raw } } } };
    fs.writeFileSync(resolve(root, 'app.json'), JSON.stringify(manifest));
    const source = resolve(root, 'app.contract');
    fs.copyFileSync(resolve(fixture, 'app.contract'), source);
    fs.copyFileSync(resolve(fixture, 'activities.contract'), resolve(root, 'activities.contract'));
    const app = { id: identity.id, name: identity.name, dir: root, target: root, manifest };
    const compat = JSON.parse(run(graph, ['compat', root, '--platform', 'ios', '--target', 'aarch64-apple-ios', '--json']));
    const compile = (output, args = []) => {
      const path = resolve(root, output);
      run(compiler, ['build', source, '-o', path, ...args]);
      return fs.readFileSync(path);
    };
    const before = fs.readFileSync(source, 'utf8');
    const after = before.replace('text "Activity fixture"', 'text "Updated activity fixture"');
    expect(after).not.toEqual(before);
    fs.writeFileSync(source, after);
    const bytes = compile('app.plan');
    const assets = live_activities.map(({ kind }) => {
      const bytes = compile(`${kind}.plan`, ['--entry', kind]);
      return { name: `plans/${kind}.plan`, sha256: sha256(bytes), bytes };
    });
    const stream = { channel: 'prod', compatibilityId: compat.id };
    const cohort = { version: 1, compat, binary: '0'.repeat(64) };
    const origin = new DirectoryOrigin(resolve(root, 'origin'));
    const candidateFor = async assets => {
      const snapshot = { bundle: { plan: { bytes }, assets } };
      const [candidate] = await streamCandidates(app, origin, [{ stream, cohort, platform: 'ios' }], env, { snapshot, tools: { graph } });
      return candidate;
    };
    const candidate = await candidateFor(assets);
    expect(candidate.reason).toBeUndefined();
    expect(candidate.bundle.assets).toEqual(assets);
    expect(candidate.build.graph.artifacts.slice(1)).toEqual(assets.map(({ name, bytes, sha256 }) =>
      expect.objectContaining({ name, bytes: bytes.length, sha256 })));
    const renamed = { ...assets[0], name: 'plans/unknown.plan' };
    expect((await candidateFor([renamed])).reason).toBe('exact-bake graph: the plan: WrongEntry');
  } finally { fs.rmSync(root, { recursive: true, force: true }); }
});
