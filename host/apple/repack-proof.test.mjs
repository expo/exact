import { expect, test } from 'bun:test';
import { RepackRefused } from '../../scripts/repack-refusal.mjs';
import { PROOF, appleToolchain, compareProof, proofEntries, swiftSelection } from './repack-proof.mjs';

const sdk = { DTXcode: '2720', DTXcodeBuild: 'X', DTSDKBuild: 'Y', DTPlatformBuild: 'Y', DTSDKName: 'iphoneos27.2' };
const values = () => ({
  toolchain: appleToolchain('Swift A', sdk), tools: 't', cargo: [],
  selection: swiftSelection({ extensions: new Set(['widgets', 'intents']), link: 'markdown,video', testing: false, intentFiles: false }),
  rustArchive: 'a', rustInputs: 'r', rustModules: { 'exact-svg-raster': 's' }, bakeInputs: 'b',
  swiftModule: 'm', nativeExtras: 'n', frameworks: [], privacy: null,
});
const refusal = (run) => { try { run(); } catch (error) { if (error instanceof RepackRefused) return error.message; throw error; } return null; };

test('a repack proof is complete on both sides, and a target matches only its own base', () => {
  const base = proofEntries(values());
  expect(Object.keys(base)).toEqual(['version', ...Object.keys(PROOF)]);
  compareProof(base, values());
  const { tools: _, ...partial } = values();
  expect(refusal(() => proofEntries(partial))).toContain(PROOF.tools);
  expect(() => proofEntries({ ...values(), surplus: 1 })).toThrow('surplus');
  expect(refusal(() => compareProof(undefined, values()))).toContain('--repack-base');
  expect(refusal(() => compareProof({ ...base, version: 0 }, values()))).toContain('another version');
});

test('each changed entry is named, and a value absent from the base still differs', () => {
  const base = proofEntries(values());
  const changes = {
    toolchain: appleToolchain('Swift B', sdk),
    selection: swiftSelection({ extensions: ['widgets'], link: 'markdown,video', testing: false, intentFiles: false }),
    rustModules: { 'exact-svg-raster': null }, privacy: 'p',
  };
  for (const [key, value] of Object.entries(changes)) expect(refusal(() => compareProof(base, { ...values(), [key]: value }))).toContain(PROOF[key]);
  for (const key of Object.keys(sdk)) expect(refusal(() => compareProof(base, { ...values(), toolchain: appleToolchain('Swift A', { ...sdk, [key]: 'other' }) }))).toContain(PROOF.toolchain);
  const both = refusal(() => compareProof(base, { ...values(), cargo: ['c'], frameworks: [['F', 'x']] }));
  expect(both).toContain(PROOF.cargo);
  expect(both).toContain(PROOF.frameworks);
  expect(refusal(() => appleToolchain('Swift A', { ...sdk, DTSDKBuild: undefined }))).toContain('did not report');
});
