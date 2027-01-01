import { createHash, createPrivateKey, createPublicKey, sign as edSign } from 'node:crypto';

const DOMAIN = 'app.test';
const CHANNEL = 'prod';
const TARGET = 'web-static';
const T0 = 1_700_000_000;
const NOW = T0 + 1_000;
const PKCS8_ED25519 = Buffer.from('302e020100300506032b657004220420', 'hex');
const sha256hex = (data) => createHash('sha256').update(data).digest('hex');

function signer(seed) {
  const priv = createPrivateKey({
    key: Buffer.concat([PKCS8_ED25519, Buffer.alloc(32, seed)]),
    format: 'der',
    type: 'pkcs8',
  });
  const pub = createPublicKey(priv).export({ format: 'der', type: 'spki' }).subarray(12);
  return { priv, pubHex: pub.toString('hex'), kid: sha256hex(pub) };
}

const R1 = signer(1);
const K1 = signer(2);
const K2 = signer(3);
const S1 = signer(4);
const S2 = signer(5);
const S3 = signer(6);

function envelope(payload, signers) {
  const sigs = signers.map((s) => `sig ${s.kid} ${edSign(null, Buffer.from(payload), s.priv).toString('hex')}`);
  return `${payload}\n---\n${sigs.join('\n')}\n`;
}

function roleLines(name, keys) {
  const sorted = [...keys].sort((a, b) => (a.kid < b.kid ? -1 : 1));
  return [
    `${name}_threshold ${sorted.length ? 1 : 0}`,
    `${name}_keys ${sorted.length}`,
    ...sorted.map((k) => `${k.kid} ${k.pubHex}`),
  ];
}

function makeRoot({
  version = 1,
  root = [R1],
  targets = [K1],
  timestamp = [S1],
  signers = [R1],
  domain = DOMAIN,
  channel = CHANNEL,
  expiresAt = T0 + 90 * 86_400,
} = {}) {
  const payload = [
    'exact-trust-v1:root',
    `domain ${domain}`,
    `channel ${channel}`,
    `version ${version}`,
    `issued_at ${T0}`,
    `expires_at ${expiresAt}`,
    'freshness automated:86400',
    'max_targets_validity 86400',
    ...roleLines('root', root),
    ...roleLines('targets', targets),
    ...roleLines('timestamp', timestamp),
  ].join('\n');
  return envelope(payload, signers);
}

const ROOT1 = makeRoot();

function makeRelease({
  seq,
  tsSeq = seq,
  payloads = { 'app.html': `<h1>v${seq}</h1>` },
  schema = { min_read: 1, max_read: 1, writes: 1 },
  targetsKey = K1,
  tsKey = S1,
  editTargets = (lines) => lines,
  rootChain = [],
}) {
  const issuedAt = T0 + seq;
  const assets = {};
  const blobs = {};
  for (const [name, text] of Object.entries(payloads)) {
    const bytes = Buffer.from(text);
    const digest = sha256hex(bytes);
    assets[name] = { sha256: digest, bytes: bytes.length };
    blobs[digest] = bytes.toString('base64');
  }
  const manifest = JSON.stringify({
    target: TARGET,
    runtime_abi: 1,
    plan_format: 1,
    grants: [],
    linked_capabilities: [],
    schema,
    assets,
  });
  const lines = editTargets([
    'exact-trust-v1:targets',
    `domain ${DOMAIN}`,
    `channel ${CHANNEL}`,
    `sequence ${seq}`,
    `issued_at ${issuedAt}`,
    `expires_at ${issuedAt + 3_600}`,
    `target ${TARGET}`,
    `commit ${'c'.repeat(40)}`,
    `manifest_sha256 ${sha256hex(manifest)}`,
    `manifest_bytes ${Buffer.byteLength(manifest)}`,
  ]);
  const targets = envelope(lines.join('\n'), [targetsKey]);
  const timestamp = envelope(
    [
      'exact-trust-v1:timestamp',
      `domain ${DOMAIN}`,
      `channel ${CHANNEL}`,
      `timestamp_seq ${tsSeq}`,
      `issued_at ${issuedAt}`,
      `expires_at ${issuedAt + 3_600}`,
      `targets_sequence ${seq}`,
      `targets_sha256 ${sha256hex(targets)}`,
    ].join('\n'),
    [tsKey],
  );
  return { root_chain: rootChain, timestamp, targets, manifest, blobs };
}

function bootstrapFor(extra = {}) {
  return {
    domain: DOMAIN,
    channel: CHANNEL,
    origin: 'https://updates.example/update.json',
    root_version: 1,
    root_text: ROOT1,
    targets_seq_floor: 0,
    time_floor: T0,
    target: TARGET,
    runtime_abi: 1,
    plan_format: 1,
    schema_version: 1,
    grants: [],
    linked_capabilities: [],
    ...extra,
  };
}

export { DOMAIN, CHANNEL, T0, NOW, sha256hex, signer, R1, K1, K2, S1, S2, S3, envelope, makeRoot, makeRelease, bootstrapFor };
