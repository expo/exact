// A Rust-data app's plan-only edit (agent-build.mjs `makeOverride`): baked by the build's own registered baker, and
// run on the build only while the Contract still generates the Rust its data crate compiled.
import { test } from 'bun:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, resolve } from 'node:path';
import { appleArtifacts } from '../host/apple/build.mjs';
import { buildFirst, makeOverride, nativeBuild, overrideDir, planOverride } from './agent-build.mjs';
import { bakeOutput, developmentBuildEnv, resolveApp } from './app.mjs';
import { linkedBakeDir } from './linked-plan.mjs';

const sha = bytes => createHash('sha256').update(bytes).digest('hex');

test.skipIf(process.platform === 'win32')('a Rust-data app\'s plan-only edit runs on its build only as the build\'s own crate would bake it', async () => {
  const dir = realpathSync(mkdtempSync(resolve(tmpdir(), 'exact-agent-build-rust-')));
  const write = (path, text = '') => { mkdirSync(dirname(resolve(dir, path)), { recursive: true }); writeFileSync(resolve(dir, path), text); };
  const saved = Object.fromEntries(['EXACT_APP_DIR', 'EXACT_UPDATE_TRUST', 'EXACT_BUILD_CHECK_OUT'].map(name => [name, process.env[name]]));
  try {
    write('app.contract', 'component App\n  view\n    text "hello"\n');
    write('app.json', JSON.stringify({ name: 'plan-rust', app: { id: 'com.exact.plan-rust', name: 'plan-rust' }, rust: { data: { crate: 'plan-rust-data', type: 'plan_rust_data::PlanRust' } } }));
    write('exact.mjs', "// …\nconst built = await run(['scripts/agent-build.mjs', host]);\n");
    write('data/Cargo.toml', '[package]\nname = "plan-rust-data"\nversion = "0.1.0"\nworkspace = "../.exact/shells"\n');
    write('data/src/lib.rs', 'pub struct PlanRust;\n');
    process.env.EXACT_APP_DIR = dir;
    delete process.env.EXACT_UPDATE_TRUST;
    process.env.EXACT_BUILD_CHECK_OUT = resolve(dir, '.exact/checked');
    const app = resolveApp('plan-rust'), target = 'aarch64-apple-ios-sim';
    const at = offset => new Date(Date.now() + offset * 1000), stamp = (file, offset) => utimesSync(resolve(dir, file), at(offset), at(offset));
    // What the build compiled from its build scripts: the data crate's shapes, which the Contract generates, and the
    // archive's entry, which the bake writes.
    const shapes = resolve(dir, 'target/build/plan-rust-data/0123456789abcdef/out/shapes.rs');
    const entry = resolve(dir, 'target/build/plan-rust-apple/0123456789abcdef/out/entry.rs');
    write(shapes, 'shapes one'); write(entry, 'entry one');
    // The data crate's build script says it generated its shapes from the Contract (`contract::build_rust`).
    const script = resolve(dirname(dirname(shapes)), 'run/stdout'), declared = `cargo:metadata=exact-rust-shapes={"source":"${resolve(dir, 'app.contract')}"}\n`;
    write(script, declared);
    // The bake the build linked, with the build script's executable it registered: it bakes what `next/` holds.
    const linked = linkedBakeDir({ EXACT_BAKE_OUTPUT: bakeOutput(app, developmentBuildEnv()) }, 'ios', target), baker = resolve(dir, 'baker.sh');
    write(baker, '#!/bin/sh\n[ -e fail ] && { echo "app.contract:3:5: unknown tag" >&2; exit 1; }\nfor f in app.plan entry.rs; do cp "next/$f" "$OUT_DIR/$f"; done\n: > "$OUT_DIR/app.hbc"\necho {} > "$OUT_DIR/compat.json"\n');
    chmodSync(baker, 0o755);
    utimesSync(baker, at(-60), at(-60));
    const register = () => write(resolve(linked, 'rust-baker.json'), JSON.stringify({ executable: baker, cwd: dir, env: {}, sha256: sha(readFileSync(baker)) }));
    write(resolve(linked, 'app.plan'), 'plan one'); register();
    write('next/app.plan', 'plan two'); write('next/entry.rs', 'entry one');
    const bundle = appleArtifacts(app, { destination: 'ios-simulator' }).bundle, receipt = resolve(bundle, 'receipt.json');
    const inputs = [{ name: `generated:plan-rust-data:${target}/shapes.rs`, path: shapes, sha256: sha('shapes one') }, { name: `generated:plan-rust-apple:${target}/entry.rs`, path: entry, sha256: sha('entry one') }];
    const build = (binary = inputs) => {
      mkdirSync(bundle, { recursive: true });
      writeFileSync(receipt, JSON.stringify({ built: at(10).toISOString(), target, build: { compat: { inputs: { linked: ['markdown', 'router', 'io'], rustMode: 'off', dataCrate: { buildHost: target }, platform: 'ios' },
        embedded: { plan: { sha256: sha('plan one') } } }, graph: { uses: ['router'] }, binary: { inputs: binary, missing: [], directories: [] } } }));
      utimesSync(receipt, at(10), at(10));
    };
    write(resolve(app.target, target, `host-dev/libplan_rust_apple.d`), `${resolve(app.target, target, 'host-dev/libplan_rust_apple.a')}: ${resolve(dir, 'app.contract')}\n`);
    stamp('app.contract', -60); stamp('app.json', -60); stamp('exact.mjs', -60);
    build();
    write('app.contract', 'component App\n  view\n    text "hello again"\n');
    stamp('app.contract', 20);
    let shapesChange = false;
    const refresh = () => { if (shapesChange) writeFileSync(shapes, 'shapes two'); };
    const edit = (state = nativeBuild('ios', app)) => makeOverride('ios', app, state, { log: resolve(dir, '.exact/ios-plan.log'), refresh });

    // A view edit: baked by the registered baker, kept beside the build as its plan alone (a module pair beside a plan
    // is TypeScript's), and run by the drive.
    assert.deepEqual(await edit(), { made: true, output: '' });
    const kept = planOverride('ios', app, nativeBuild('ios', app));
    assert.equal(readFileSync(kept.plan, 'utf8'), 'plan two');
    assert.deepEqual(['app.hbc', 'app.module.json'].map(file => existsSync(resolve(kept.dir, file))), [false, false]);
    assert.equal(JSON.parse(readFileSync(resolve(kept.dir, 'override.json'), 'utf8')).rust, true);
    const said = [];
    assert.equal(await buildFirst('ios', app, { say: line => said.push(line), wait: () => {}, refresh, build: async () => assert.fail('built') }), 0);
    assert.equal(said.length, 0, 'the kept bake runs as it is');
    rmSync(overrideDir('ios', app), { recursive: true });
    assert.equal(await buildFirst('ios', app, { say: line => said.push(line), wait: () => {}, refresh, build: async () => assert.fail('built') }), 0);
    assert.match(said[0], /^iOS: app\.contract changed; running the new plan on the existing build \(no native rebuild\)/);
    rmSync(overrideDir('ios', app), { recursive: true });

    // What only a build can make: each refused before the drive runs a plan against the crate.
    const refusals = [
      [() => { shapesChange = true; }, () => { shapesChange = false; writeFileSync(shapes, 'shapes one'); }, /^the Contract changed the Rust plan-rust-data generates from it \(shapes\.rs\), which only a build compiles$/],
      [() => write('next/entry.rs', 'entry two'), () => write('next/entry.rs', 'entry one'), /^the new plan changes the Rust the archive compiled \(its generated entry\.rs\)$/],
      [() => write(baker, `${readFileSync(baker, 'utf8')}# rebuilt\n`), register, /^the data crate's baker was rebuilt after the build$/],
      // Linked again after the build ended (a later build that failed), though registered as it is now.
      [() => { utimesSync(baker, at(30), at(30)); register(); }, () => utimesSync(baker, at(-60), at(-60)), /^the data crate's baker was rebuilt after the build$/],
      [() => write(script, ''), () => write(script, declared), /^plan-rust-data's build script does not record shapes\.rs as generated from the Contract/],
      [() => write(resolve(linked, 'app.plan'), 'plan three'), () => write(resolve(linked, 'app.plan'), 'plan one'), /^the build did not link its plan from a bake this check can run again$/],
      [() => build(inputs.slice(1)), () => build(), /^the build records no Rust that plan-rust-data generated from the Contract/],
      [() => { process.env.EXACT_UPDATE_TRUST = 'production'; }, () => { delete process.env.EXACT_UPDATE_TRUST; }, /^the build is not a development build$/],
    ];
    for (const [setup, undo, why] of refusals) {
      const state = nativeBuild('ios', app);
      setup();
      const made = await edit(state);
      undo();
      assert.match(made.refusal ?? JSON.stringify(made), why);
      assert.equal(existsSync(overrideDir('ios', app)), false, String(why));
    }
    // A bake the compiler refuses fails the drive with what it said, as the build would have.
    write('fail');
    assert.match((await edit()).failed, /unknown tag/);
    rmSync(resolve(dir, 'fail'));
    assert.deepEqual(await edit(), { made: true, output: '' }, 'each refusal left the build as it was');
  } finally {
    for (const [name, value] of Object.entries(saved)) if (value === undefined) delete process.env[name]; else process.env[name] = value;
    rmSync(dir, { recursive: true, force: true });
  }
});
