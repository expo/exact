import { assertBunVersion } from '../../web/bun-pin.mjs';
assertBunVersion();
// Source mutations execute the same acceptance through the production sync and bake.
import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';

const model = 'game/3d/src/models.rs', bake = 'game/glb/src/gltf.rs';
const lifecycle = ['exact-game-3d', 'suite', 'model_lifecycle::replacing_models_and_removing_restoring_overrides_keeps_each_part'];
const normal = ['exact-game-asset-bake', 'all', 'gltf::mirrored_nodes_reverse_winding_and_use_the_inverse_normal_transform'];
const payload = 'let payload = overrides.then(';
const resolve = 'let next = look.map(';
const late = 'game/3d/src/model_late.rs';
const loaded = test => ['exact-game-3d', 'suite', `late_models::${test}`];
const [shown, refused, reserved, moving, stopped, stood, apart, early, split, attached, damaged, large] = [
  'a_loaded_model_draws_as_in_a_renderer_made_with_it', 'a_load_that_does_not_fit_leaves_the_old_model',
  'loading_and_unloading_keeps_what_is_reserved', 'animated_models_replace_one_another',
  'a_replaced_load_stops', 'a_stand_in_comes_back_when_its_model_goes',
  'a_load_does_not_wait_for_another', 'a_reservation_is_checked_before_the_renderer_is_made',
  'a_picture_row_wider_than_a_frames_bound_is_split', 'an_attached_model_waits_for_its_host',
  'a_damaged_upload_is_refused_by_name', 'a_large_picture_keeps_what_the_device_can_hold',
].map(loaded);
const partial = 'a frame shows a model that is not all there', opened = 'let c = Catalogue::read(catalogue)?;';
const cases = [
  ['override payload retained', model, 'own.filter(|p| Some(*p) != payload)', 'own.filter(|_| false)', lifecycle, 'removing an override must free its private payload'],
  ['missing part', model, 'm.payloads.iter().enumerate()', 'm.payloads.iter().take(1).enumerate()', lifecycle, 'all three parts must draw'],
  ['override skipped', model, payload, 'let payload = false.then(', lifecycle, 'all parts must share one private override'],
  ['override removal skipped', model, payload, 'if !overrides && had.is_some() { continue; }\n        ' + payload, lifecycle, 'removing an override must restore each shared material'],
  ['replacement leaves old parts', model, 'previous.filter(|i| Some(*i) != next)', 'previous.filter(|_| false)', lifecycle, 'model replacement must retire old parts'],
  ['refusal after removal', model, resolve, 'if look.is_some_and(|look| look.material == 1) { out.remove(owner, 3); }\n        ' + resolve, lifecycle, 'invalid override must refuse before changing any part'],
  ['forward normal', bake, 'inverse[j * 4] * n[0] + inverse[j * 4 + 1] * n[1] + inverse[j * 4 + 2] * n[2]', 'world[j] * n[0] + world[j + 4] * n[1] + world[j + 8] * n[2]', normal, 'assertion `left == right` failed'],
  ['untransformed normal', bake, 'inverse[j * 4] * n[0] + inverse[j * 4 + 1] * n[1] + inverse[j * 4 + 2] * n[2]', 'n[j]', normal, 'assertion `left == right` failed'],
  ['model path omitted', 'game/asset-bake/src/bake.rs', 'h.bytes(p.as_bytes());', '', ['exact-game-asset-bake', 'all', 'gltf::identical_models_in_different_folders_keep_their_own_picture_when_warm'], 'assertion `left == right` failed'],
  ['late room unchecked', late, 'match needs <= holds {', 'match true {', refused, 'left: None'],
  ['late model refused after the old one left', late, opened, 's.vacate(at);\n    ' + opened, refused, 'another frame'],
  ['late layer kept', late, '                *held = None;', '                let _ = held;', reserved, 'colour layers of 256 pixels'],
  ['late picture taken for the old one', late, '&= !(1 << (layer % 64));', '&= !0;', shown, 'each load shows its model once it is there'],
  ['late model shown before its picture', late, '!self.layers.iter().any(waits)', 'true', shown, partial],
  ['late model waits for another place', late, '!self.layers.iter().any(waits)', '!(0..9).any(|layer| NAMES[..COMMON].iter().any(|pool| renderer.writing_layer(pool, layer)))', apart, 'right: 1'],
  ['late targets uncounted', 'game/3d/src/animate_late.rs', 'found.1 != entry.origin', 'false', refused, 'right: Some(Record(Unlike))'],
  ['late picture named as the place', late, 'e.handle == model.handle', 'false', damaged, 'a catalogue the reader refuses'],
  ['late pictures on one layer', late, 'w[0].0 == w[1].0', 'false', damaged, 'right: Some(Record(Place))'],
  ['late damage named as a misfit', 'game/3d/src/animate_late.rs', 'hash.finish() != entry.digest', 'false', damaged, 'right: Some(Record(Digest))'],
  ['late room past the device limit', late, 'geometry, s.most)?', 'geometry, MOST)?', large, 'right: 2'],
  ['late place emptied before its producer is there', late, '!self.registered', 'false', early, 'index out of bounds'],
  ['picture row over the frame bound', 'game/3d/src/model_arrival.rs', '(renderer.layer_bound_now() / bpb).min(', '(u32::MAX).min(', split, 'keep a row within'],
  ['attached model shown before its host', 'game/3d/src/socket_motion.rs', '.filter(|n| error.is_none() && shown(n))', '.filter(|_| error.is_none())', attached, 'shows a part of the host'],
  ['late load goes on after another', late, '!= Some(self.turn)', '.is_none()', stopped, 'assertion `left == right` failed'],
  ['late motion kept', 'game/3d/src/animate.rs', '(model.record, model.arrived) = (None, false);', '', moving, 'mid > len'],
  ['late targets counted as the old ones', 'game/3d/src/morph_layer.rs', 'self.places[model][1..].copy_from_slice(&counts);', 'let _ = counts;', moving, 'Unlike'],
  ['late stand-in dropped', model, ' || s.models[i].late', '', stood, 'the stand-in covers'],
];
const env = { ...process.env, CARGO_BUILD_JOBS: '4', CARGO_PROFILE_DEV_DEBUG: '0', CARGO_INCREMENTAL: '0' };
async function run([crate, suite, test]) {
  const child = Bun.spawn(['cargo', 'test', '--manifest-path', 'game/Cargo.toml', '-p', crate, '--test', suite, test, '--', '--exact'], { env, stdout: 'pipe', stderr: 'pipe' });
  const [out, err, code] = await Promise.all([new Response(child.stdout).text(), new Response(child.stderr).text(), child.exited]);
  return { code, text: out + err };
}
for (const [name, path, from, to, command, refusal] of cases) {
  const original = await readFile(path, 'utf8');
  assert.equal(original.split(from).length, 2, `${name}: one mutation target`);
  try {
    await writeFile(path, original.replace(from, to));
    const result = await run(command);
    assert(result.code !== 0 && result.text.includes(refusal), `${name} escaped or failed before acceptance:\n${result.text}`);
    console.log(`${name}: REFUSED by ${command[2]}`);
  } finally { await writeFile(path, original); }
}
for (const command of [lifecycle, normal, shown, refused, reserved, moving, stopped, stood, apart, early, split, attached, damaged, large]) {
  const result = await run(command);
  assert.equal(result.code, 0, result.text);
}
