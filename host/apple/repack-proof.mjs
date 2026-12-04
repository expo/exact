// What a production repack base records about its native build, and the one comparison a repack makes against it.
//
// Each entry is a value that a full archive of the target would compile or link differently if it changed. The base
// records every entry while it builds (build.mjs, bundle.mjs). Repack computes the same entries for the target and
// refuses on any difference, naming each one. Both sides go through `proofEntries`, so neither can leave an entry out.
// The compiler and linker records (`build.appleInputs`, repack-inputs.mjs) and the bundle's image inventory are
// checked beside this: they name files, which repack hashes again in place.
import { refuse } from '../../scripts/repack-refusal.mjs';

export const PROOF_VERSION = 1;

/** Each entry, and what a difference means. */
export const PROOF = {
  toolchain: 'the Swift compiler, Xcode or iPhoneOS SDK version',
  tools: 'the bytes of the Apple compiler, linker or SDK',
  cargo: 'the Cargo configuration',
  selection: 'the selected extensions, capabilities or Swift compile conditions',
  rustArchive: 'the compiled Rust static library (each app directory compiles its own crate: --cross-app reuses a base of the same app source)',
  rustInputs: 'the linked Rust compilation inputs',
  rustModules: 'the selected or compiled Rust frameworks',
  bakeInputs: "the bake's compiled Rust inputs",
  swiftModule: "the app's Swift module sources or configuration",
  nativeExtras: "the app's Swift packages, launch or service Swift, package configuration, data words or theme",
  frameworks: "the app's prebuilt framework inputs",
  privacy: "the app's privacy manifest",
  svgFilter: 'the SVG filter Metal library, or whether the Metal toolchain is installed',
};

/** Entries a base always records as a digest. The others may be null: no privacy manifest, no Metal toolchain. */
const DIGESTS = ['tools', 'rustArchive', 'rustInputs', 'bakeInputs', 'swiftModule', 'nativeExtras'];

const DISTRIBUTION_KEYS = ['DTXcode', 'DTXcodeBuild', 'DTSDKBuild', 'DTPlatformBuild', 'DTSDKName'];

/** The compiler version and the toolchain keys a full archive writes into Info.plist. */
export function appleToolchain(swift, distribution) {
  if (!swift?.trim() || DISTRIBUTION_KEYS.some(key => !distribution[key])) refuse('the Swift compiler or iPhoneOS SDK did not report its version');
  return { swift, ...Object.fromEntries(DISTRIBUTION_KEYS.map(key => [key, distribution[key]])) };
}

/** What selects the Swift products and their compile conditions (Package.swift reads these from the environment). */
export const swiftSelection = ({ extensions, link, testing, intentFiles }) => ({ extensions: [...extensions].sort(), link, testing, intentFiles });

/** A complete proof: exactly the entries of `PROOF`, none undefined. */
export function proofEntries(values) {
  const missing = Object.keys(PROOF).filter(key => values[key] === undefined);
  if (missing.length) refuse(`no record of ${missing.map(key => PROOF[key]).join('; ')}`);
  const extra = Object.keys(values).filter(key => !Object.hasOwn(PROOF, key));
  if (extra.length) throw new Error(`unknown repack proof entries: ${extra.join(', ')}`);
  return { version: PROOF_VERSION, ...Object.fromEntries(Object.keys(PROOF).map(key => [key, values[key]])) };
}

/** The entries whose values differ between the base's proof and the target's. */
export const proofChanges = (base, target) => Object.keys(PROOF).filter(key => canonical(base[key]) !== canonical(target[key]));

/** Refuse unless the target's native build would be the base's. */
export function compareProof(base, values) {
  if (!base) refuse('the production base must have been built with --repack-base');
  if (base.version !== PROOF_VERSION) refuse('the production base was built by another version of Exact');
  const { version: _, ...recorded } = base;
  const missing = Object.keys(PROOF).filter(key => DIGESTS.includes(key) ? typeof recorded[key] !== 'string' || !recorded[key] : !Object.hasOwn(recorded, key));
  const extra = Object.keys(recorded).filter(key => !Object.hasOwn(PROOF, key));
  if (missing.length || extra.length) refuse(`the production base's proof is incomplete: ${[...missing.map(key => `no record of ${PROOF[key]}`), ...extra.map(key => `an unknown entry ${key}`)].join('; ')}`);
  const changed = proofChanges(base, proofEntries(values));
  if (changed.length) refuse(`a full archive would compile or link differently from the production base: ${changed.map(key => PROOF[key]).join('; ')}`);
}

export const canonical = (value) => Array.isArray(value) ? `[${value.map(canonical).join(',')}]`
  : value && typeof value === 'object' ? `{${Object.keys(value).sort().map(key => `${JSON.stringify(key)}:${canonical(value[key])}`).join(',')}}`
  : JSON.stringify(value ?? null);
