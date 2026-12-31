//! Morph targets as drawn, judged against a mesh whose vertices were moved by hand.
use crate::{animation_scene, device, model_scene::files as models};
use exact_game_3d::{
    Animate, AnimationState, AtJoint, JointTurn, JointTurns, ModelAssets, ModelLook, MorphWeights,
    Morphed, Solids, Turned,
};
use exact_game_asset::morph::{self, MorphModel};
use exact_game_asset::{skeleton::Matrix, Entry, Model, Refused, Shelf};
use exact_game_clips::{Clip, ClipId, FrameClips, Library, Mode, Playback, Playing, ONE};
use exact_game_core::math::{Pose, Quat, Vec3};
use exact_game_core::*;
use exact_game_post::ViewPost;
use exact_game_render_core::Renderer;
use face::Face;

#[path = "../../asset-bake/tests/models/morph.rs"]
pub(crate) mod face;

/// What the scene's one face shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Data)]
struct Control {
    listed: bool,
    smile: Option<f32>,
    blink: Option<f32>,
    absent: bool,
    /// Names the 52 targets of the head, at up to this weight.
    head: f32,
    /// Turns the shoulder by this angle about Z.
    turn: f32,
    clip: bool,
    held: bool,
    second: bool,
    shadows: bool,
    /// Attaches a second model to the wrist.
    hand: bool,
}
components! { resources: [Control] }
struct Scene;
impl Game for Scene {
    type Args = Control;
    fn registration() -> Registration {
        Registration::new()
            .list(list())
            .list(exact_game_clips::list())
            .list(exact_game_3d::list())
            .list(exact_game_3d::animation_list())
            .list(exact_game_3d::joint_list())
            .list(exact_game_3d::morph_list())
            .list(exact_game_3d::socket_list())
    }
    fn setup(w: &mut World, args: &Control) {
        w.insert_resource(*args);
        w.insert_resource(
            Library::new(vec![Clip::build("turn", 1).finish().unwrap()], vec![]).unwrap(),
        );
        let face = w.spawn(Transform::default());
        let mut playing = Playing::new(ClipId::of("turn"), Mode::Once);
        if args.held {
            playing.seek(ONE as u32);
            playing.set_rate(0);
        }
        w.insert(face, playing);
        w.spawn(Transform::default());
    }
    fn tick(w: &mut World, _: &Input, _: &Control) {
        exact_game_clips::advance_into(w, &mut Vec::new());
    }
    fn present(w: &Read, p: &mut Present, _: &Settings) {
        let c = *w.resource::<Control>();
        let library = w.resource::<Library>();
        p.global(|out| {
            out.instance("sun").look(
                exact_game_3d::Sun::new(Vec3::new(-0.7, -0.3, -1.0), 1000.0).shadows(c.shadows),
            );
            if c.shadows {
                out.instance("receiver").look(exact_game_3d::Solid::new(
                    exact_game_3d::ShapeId(0),
                    exact_game_3d::MaterialId(0),
                ));
            }
        });
        p.each::<Transform>(w, |e, _, out| {
            let model = ModelLook::of(Model(1 + u64::from(c.second)));
            let Some(playing) = w.get::<Playing>(e) else {
                if c.hand {
                    out.look(model).look(AtJoint::new(face(), "wrist"));
                }
                return;
            };
            out.look(model);
            if c.clip {
                out.look(Animate(FrameClips::read(
                    &library,
                    Playback::Playing(&playing),
                )));
            }
            if c.turn != 0.0 {
                let turn = Quat::from_axis_angle(Vec3::Z, c.turn);
                out.look(JointTurns::from([JointTurn::add("shoulder", turn)]));
            }
            if c.head != 0.0 {
                let named = (0..52).map(|t| (format!("shape{t}"), share(t, c.head)));
                out.look(named.collect::<MorphWeights>());
            }
            if c.listed {
                let named = [
                    c.smile.map(|w| ("smile", w)),
                    c.blink.map(|w| ("blink", w)),
                    c.absent.then_some(("frown", 1.0)),
                ];
                out.look(named.into_iter().flatten().collect::<MorphWeights>());
            }
        });
    }
    fn view(_: &Read, v: &mut ViewTick) {
        v.camera(Camera::new(
            Pose {
                translation: Vec3::new(0.0, 0.0, 5.0),
                ..Pose::IDENTITY
            },
            Lens::orthographic(3.0),
        ));
        // Brings the sun into range, so a shadow shows on what it lights.
        v.post(exact_game_post::Grade {
            exposure: -8.0,
            ..Default::default()
        });
    }
}
fn face() -> Entity {
    Entity {
        index: 0,
        generation: 0,
    }
}

/// The records and their catalogue rows, with what each has of morph targets.
fn listed_records(records: Vec<Vec<u8>>) -> (Vec<(u64, Vec<u8>)>, Vec<Entry>) {
    let records: Vec<_> = (1..).zip(records).collect();
    let entries = records.iter().map(|(handle, bytes)| {
        let motion = morph::motion(bytes).unwrap();
        let mut entry = animation_scene::entry(*handle, motion);
        let mut hash = data::Hasher::new();
        hash.bytes(bytes);
        entry.digest = hash.finish();
        entry.bytes = bytes.len() as u32;
        if let Ok(m) = MorphModel::read(bytes) {
            entry.origin = [m.weight_count(), m.words()];
        }
        entry
    });
    let entries = entries.collect();
    (records, entries)
}

struct Run {
    sim: Sim,
    view: View,
    renderer: Renderer,
    state: AnimationState<Morphed<Turned>>,
    drawn: bool,
    control: Control,
}
impl Run {
    fn new(control: Control) -> Self {
        Self::with(control, vec![Face::small().record()])
    }
    fn with(control: Control, records: Vec<Vec<u8>>) -> Self {
        let args = animation_scene::Args {
            shadows: control.shadows,
            ..Default::default()
        };
        let build = |solids: Solids, assets| {
            let built = if control.hand {
                solids.morphed_socket_models::<Turned>(assets, 2, 6)
            } else {
                solids.morphed_models::<Turned>(assets, 2, 6)
            };
            let (solids, state) = built.unwrap();
            let assets = state.assets().clone();
            (solids, state, assets)
        };
        let records = listed_records(records);
        let (renderer, state, refused) =
            animation_scene::renderer_listed(args, records, Some(build), false, false);
        assert!(refused.is_none(), "{refused:?}");
        Self::of(control, renderer, state.unwrap())
    }
    fn of(control: Control, renderer: Renderer, state: AnimationState<Morphed<Turned>>) -> Self {
        let size = Size {
            width: 96.0,
            height: 64.0,
        };
        let mut run = Self {
            sim: Sim::new::<Scene>(control, 1, Identity::default()).unwrap(),
            view: View::new(ViewId(0), size, 1.0).lit(),
            renderer,
            state,
            drawn: false,
            control,
        };
        run.advance(0);
        run
    }
    fn advance(&mut self, ticks: u64) {
        self.renderer.advance(
            &mut self.sim,
            &mut [&mut self.view],
            ticks,
            &Settings::default(),
        );
    }
    /// The next tick shows `change`.
    fn change(&mut self, change: impl FnOnce(&mut Control)) {
        change(&mut self.control);
        let control = self.control;
        self.sim.edit(|w| *w.resource_mut::<Control>() = control);
        self.advance(1);
    }
    fn draw(&mut self, phase: f32) -> exact_gpu_device::Frame {
        let create = !std::mem::replace(&mut self.drawn, true);
        animation_scene::frame(&self.sim, &self.view, &mut self.renderer, phase, create)
    }
    /// Where the report places each part of an entity's model.
    fn places(&self, phase: f32, index: u32) -> Vec<[f32; 4]> {
        let owner = Owner::Entity(Entity {
            index,
            generation: 0,
        });
        let report = self.renderer.report(&self.sim, &self.view, phase);
        let seen = report.seen.iter().filter(|s| s.owner == owner);
        seen.map(|s| s.placed.rect).collect()
    }
    fn place(&self, phase: f32, index: u32) -> [f32; 4] {
        self.places(phase, index)[0]
    }
    /// The report places the face as one moved by hand to `weights`.
    fn is(&self, phase: f32, weights: [f32; 2]) {
        let by_hand = Run::with(
            Control {
                listed: false,
                clip: false,
                ..self.control
            },
            vec![Face::small().moved(&weights).record()],
        );
        let (drawn, expected) = (self.place(phase, 0), by_hand.place(1.0, 0));
        assert!(
            drawn
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 1e-2),
            "phase {phase}: {drawn:?}, expected {expected:?}"
        );
    }
    fn rejected(&self) -> Vec<&'static str> {
        self.renderer
            .report(&self.sim, &self.view, 1.0)
            .rejected
            .iter()
            .filter(|r| r.owner == Owner::Entity(face()))
            .map(|r| r.reason)
            .collect()
    }
}
fn listed(smile: f32, blink: f32) -> Control {
    Control {
        listed: true,
        smile: Some(smile),
        blink: Some(blink),
        ..Control::default()
    }
}

fn pictures(frames: impl IntoIterator<Item = exact_gpu_device::Frame>) -> Vec<Vec<u8>> {
    let picture = |frame| {
        // Each renderer numbers its handles from the first, so each has a device.
        let mut gpu = device::device().expect("animation needs an adapter");
        device::draw(&mut gpu, &[frame]).remove(0)
    };
    frames.into_iter().map(picture).collect()
}
fn differing(a: &[u8], b: &[u8]) -> usize {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 2).count()
}

/// Colour, depth and the cast shadow, on a skinned mesh and on one that follows
/// its node, with a joint turned.
#[test]
#[ignore = "animation device laws run hourly"]
fn targets_draw_as_the_vertices_moved_by_hand() {
    for rigid in [false, true] {
        let small = Face {
            rigid,
            ..Face::small()
        };
        for shadows in [false, true] {
            let mut rest = None;
            for weights in [[0.0, 0.0], [0.5, 0.0], [0.0, 0.5], [1.0, 0.0], [1.0, 1.0]] {
                let [smile, blink] = weights;
                let control = Control {
                    shadows,
                    turn: 0.6,
                    ..listed(smile, blink)
                };
                let unlisted = Control {
                    listed: false,
                    ..control
                };
                let [morphed, by_hand] = pictures([
                    Run::with(control, vec![small.record()]).draw(1.0),
                    Run::with(unlisted, vec![small.moved(&weights).record()]).draw(1.0),
                ])
                .try_into()
                .unwrap();
                assert_eq!(differing(&morphed, &by_hand), 0, "{weights:?} {shadows}");
                let rest = rest.get_or_insert_with(|| morphed.clone());
                if weights != [0.0; 2] {
                    assert!(differing(&morphed, rest) > 100, "{weights:?} moved nothing");
                }
            }
        }
    }
}

/// Of the receiver that no face covers, a smile lights or shades some.
#[test]
#[ignore = "animation device laws run hourly"]
fn the_shadow_follows_the_targets() {
    let picture = |shadows, blink| {
        let control = Control {
            shadows,
            ..listed(0.0, blink)
        };
        pictures([Run::new(control).draw(1.0)]).remove(0)
    };
    let bare = [picture(false, 0.0), picture(false, 1.0)];
    let cast = [picture(true, 0.0), picture(true, 1.0)];
    let moved = (0..bare[0].len())
        .filter(|&at| bare[0][at] == 0 && bare[1][at] == 0)
        .filter(|&at| cast[0][at].abs_diff(cast[1][at]) > 2)
        .count();
    assert!(moved > 100, "the shadow kept the file's face: {moved}");
}

#[test]
#[ignore = "animation device laws run hourly"]
fn frames_between_ticks_and_of_a_clip_draw_their_mixed_weights() {
    let keyed = Face {
        keys: vec![0.0, 0.0, 0.5, 1.0],
        ..Face::small()
    };
    let by_hand = |weights: [f32; 2], turn| {
        let control = Control {
            turn,
            ..Control::default()
        };
        Run::with(control, vec![Face::small().moved(&weights).record()]).draw(1.0)
    };
    let mut ticks = Run::new(listed(0.0, 1.0));
    ticks.change(|c| (c.smile, c.blink) = (Some(1.0), Some(0.0)));
    let mut clip = Run::with(
        Control {
            clip: true,
            ..Control::default()
        },
        vec![keyed.record()],
    );
    clip.advance(1);
    let half = std::f32::consts::FRAC_PI_4;
    let [drawn, expected, played, expected_clip] = pictures([
        ticks.draw(0.5),
        by_hand([0.5, 0.5], 0.0),
        clip.draw(0.5),
        by_hand([0.25, 0.5], half),
    ])
    .try_into()
    .unwrap();
    assert_eq!(differing(&drawn, &expected), 0);
    assert_eq!(differing(&played, &expected_clip), 0);
}

#[test]
fn a_report_places_the_face_at_its_weights() {
    for weights in [[0.0, 0.0], [0.5, 0.0], [0.0, 1.0], [1.0, 1.0], [-0.5, 1.5]] {
        let control = Control {
            turn: 0.6,
            ..listed(weights[0], weights[1])
        };
        Run::new(control).is(1.0, weights);
    }
}

#[test]
fn weights_mix_between_ticks_and_rest_when_they_hold() {
    let mut run = Run::new(listed(0.0, 1.0));
    run.change(|c| (c.smile, c.blink) = (Some(1.0), Some(0.5)));
    run.is(0.0, [0.0, 1.0]);
    run.is(0.5, [0.5, 0.75]);
    run.is(1.0, [1.0, 0.5]);
    // A target no longer named eases to the file's default.
    run.change(|c| c.smile = None);
    run.is(0.25, [0.75, 0.5]);
    run.is(1.0, [0.0, 0.5]);
    run.advance(1);
    for _ in 0..3 {
        run.draw(0.5);
    }
    assert!(!run.renderer.wants_frame(&run.sim, &run.view));
    // Adding or removing the look is a cut.
    run.change(|c| c.listed = false);
    run.is(0.0, [0.0; 2]);
    run.change(|c| c.listed = true);
    run.is(0.0, [0.0, 0.5]);
}

#[test]
fn a_named_weight_stands_in_for_the_clips_and_the_files() {
    let face = Face {
        mesh_weights: vec![0.25, 0.5],
        ..Face::small()
    };
    let mut run = Run::with(Control::default(), vec![face.record()]);
    run.is(1.0, [0.25, 0.5]);
    run.change(|c| (c.listed, c.blink) = (true, Some(1.0)));
    run.is(1.0, [0.25, 1.0]);
    let keyed = Face {
        keys: vec![0.0, 0.0, 0.75, 0.5],
        ..face
    };
    let held = Control {
        clip: true,
        held: true,
        ..Control::default()
    };
    let control = |c| Control {
        turn: std::f32::consts::FRAC_PI_2,
        clip: false,
        ..c
    };
    for (listed, weights) in [(false, [0.75, 0.5]), (true, [0.75, 1.0])] {
        let held = Control {
            listed,
            blink: Some(1.0),
            ..held
        };
        let run = Run::with(held, vec![keyed.record()]);
        let by_hand = Control {
            listed: false,
            ..control(held)
        };
        let expected = Run::with(by_hand, vec![Face::small().moved(&weights).record()]);
        let (drawn, expected) = (run.place(1.0, 0), expected.place(1.0, 0));
        assert!(
            drawn
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 1e-2),
            "{drawn:?}, expected {expected:?}"
        );
    }
}

/// The record of a rigid face whose mesh another mesh repeats, on a node beside it.
fn twice(face: Face) -> Vec<u8> {
    let face = Face {
        rigid: true,
        ..face
    };
    let (json, bin) = models::split(&face.glb());
    let meshes = json.find(r#""meshes":["#).unwrap() + 10;
    let end = json.find(r#"],"nodes""#).unwrap();
    let mesh = &json[meshes..end];
    let json = json
        .replacen(mesh, &format!("{mesh},{mesh}"), 1)
        .replacen(
            r#""mesh":0}"#,
            r#""mesh":0},{"name":"lashes","mesh":1,"translation":[0.5,-0.5,0]}"#,
            1,
        )
        .replacen("[0,2]}],\"scene\"", "[0,2,3]}],\"scene\"", 1);
    let baked = exact_game_asset_bake::gltf::bake_at(&models::glb(&json, bin), "face.glb", 1);
    baked.unwrap().record
}

/// Two meshes of a model each have a `smile` and a `blink`.
#[test]
fn a_name_sets_its_target_on_every_mesh() {
    let record = twice(Face::small());
    assert_eq!(MorphModel::read(&record).unwrap().weight_count(), 4);
    for weights in [[1.0, 0.0], [0.0, 1.0], [0.5, 1.0]] {
        let drawn = Run::with(listed(weights[0], weights[1]), vec![record.clone()]);
        let by_hand = vec![twice(Face::small().moved(&weights))];
        let by_hand = Run::with(Control::default(), by_hand).places(1.0, 0);
        let drawn = drawn.places(1.0, 0);
        assert_eq!([drawn.len(), by_hand.len()], [2, 2]);
        let mut sides = drawn.as_flattened().iter().zip(by_hand.as_flattened());
        assert!(
            sides.all(|(a, b)| (a - b).abs() < 1e-2),
            "{weights:?}: {drawn:?}, expected {by_hand:?}"
        );
    }
}

#[test]
fn faults_name_their_cause_and_leave_the_other_targets_set() {
    let mut run = Run::new(Control {
        absent: true,
        ..listed(1.0, 0.0)
    });
    assert_eq!(run.rejected(), ["A-morph-name"]);
    run.is(1.0, [1.0, 0.0]);
    run.change(|c| (c.absent, c.blink) = (false, Some(f32::NAN)));
    assert_eq!(run.rejected(), ["A-morph-value"]);
    run.advance(1);
    run.is(1.0, [1.0, 0.0]);
    run.change(|c| c.blink = Some(0.5));
    assert!(run.rejected().is_empty());
    // A model without targets has none to name.
    let plain = Face::small().moved(&[0.0; 2]).record();
    let run = Run::with(listed(1.0, 0.0), vec![plain.clone()]);
    assert_eq!(run.rejected(), ["A-morph-targets"]);
    // An owner given another model finds the names again.
    let mut run = Run::with(listed(1.0, 0.0), vec![Face::small().record(), plain]);
    run.change(|c| c.second = true);
    assert_eq!(run.rejected(), ["A-morph-targets"]);
    run.change(|c| c.second = false);
    assert!(run.rejected().is_empty());
    run.is(1.0, [1.0, 0.0]);
}

#[test]
#[ignore = "animation device laws run hourly"]
fn a_face_with_sockets_draws_the_same_and_carries_its_hand() {
    let control = Control {
        turn: 0.6,
        ..listed(1.0, 0.5)
    };
    let with_hand = Control {
        hand: true,
        ..control
    };
    let mut held = Run::with(with_hand, vec![Face::small().record()]);
    let hand = held.place(1.0, 1);
    let owner = Owner::Entity(face());
    let wrist = |run: &Run| {
        let at = run.state.node(None, &owner, (run.sim.tick(), 1.0), 1);
        at.unwrap()
    };
    assert_eq!(wrist(&held), wrist(&Run::new(control)));
    assert_ne!(wrist(&held), Matrix::IDENTITY);
    held.is(1.0, [1.0, 0.5]);
    // The hand is the same model with no weights of its own, at the wrist.
    assert_ne!(hand, held.place(1.0, 0));
    let [both, face] = pictures([held.draw(1.0), Run::new(control).draw(1.0)])
        .try_into()
        .unwrap();
    assert!(differing(&both, &face) > 100);
    let covered = |p: &[u8]| {
        let lit = p.as_chunks::<4>().0.iter();
        lit.map(|p| p[..3] != [0; 3]).collect::<Vec<_>>()
    };
    let missing = covered(&face)
        .into_iter()
        .zip(covered(&both))
        .filter(|(face, both)| *face && !both)
        .count();
    assert_eq!(missing, 0, "the face lost pixels beside its hand");
}

#[test]
fn a_producer_without_targets_refuses_the_model_and_names_the_fix() {
    let record = Face::small().record();
    let build = |solids: Solids, assets| {
        let (solids, state) = solids.animated_models(assets, 2, 8).unwrap();
        let assets = state.assets().clone();
        (solids, state, assets)
    };
    let records = listed_records(vec![record]);
    let (_, _, refused) =
        animation_scene::renderer_listed(Default::default(), records, Some(build), false, false);
    let (code, _) = refused.unwrap();
    assert_eq!(code, exact_game_asset::Refused::Version);
    #[cfg(debug_assertions)]
    assert!(code.fix().contains("morphed_models"));
}

fn assets(entries: &[Entry]) -> ModelAssets {
    let catalogue = exact_game_asset::catalogue::write(256, [0; 2], entries, &[]);
    ModelAssets::new(Shelf::default(), &catalogue).unwrap()
}

#[test]
fn a_reservation_without_rows_or_past_64_mib_is_refused() {
    let (_, entries) = listed_records(vec![Face::small().record()]);
    let reserve = |words, rows| {
        let mut entry = entries[0];
        entry.bytes = 128 << 20;
        entry.origin[1] = words;
        let built = Solids::new().morphed_models::<()>(assets(&[entry]), 1, rows);
        built.err()
    };
    // Three vertices' joint weights and the row's number come before the targets.
    let most = (1 << 24) - 1 - 3 * 5 - 1;
    assert_eq!(reserve(most, 5), None);
    assert_eq!(reserve(most + 1, 5), Some("A-morph-capacity"));
    assert_eq!(reserve(most, 0), Some("A-animate-capacity"));
}

#[test]
fn a_refused_model_leaves_no_targets() {
    let small = Face::small().record();
    let plain = Face::small().moved(&[0.0; 2]).record();
    let geometry = u32::from_le_bytes(plain[8..12].try_into().unwrap()) as usize;
    let rigid = plain[40..40 + geometry].to_vec();
    for (record, origin, rows, code) in [
        (small.clone(), None, 4, Refused::AnimationRows),
        (small, Some([1, 5]), 5, Refused::Unlike),
        (plain, Some([1, 5]), 5, Refused::Unlike),
        (rigid, Some([1, 5]), 5, Refused::Unlike),
    ] {
        let (records, mut entries) = listed_records(vec![record]);
        entries[0].origin = origin.unwrap_or(entries[0].origin);
        let built = Solids::new().morphed_models::<Turned>(assets(&entries), 1, rows);
        let (solids, state) = built.unwrap();
        let mut renderer = Renderer::new(Default::default(), 1, 1);
        renderer.add(solids);
        renderer.add(exact_game_post::Post::builtins().lit());
        let mut arrival = state.assets().group("start", 65536).unwrap();
        arrival
            .record(entries[0].digest, records[0].1.clone())
            .unwrap();
        let refused = loop {
            match arrival.step(&mut renderer) {
                Ok(done) => assert!(!done, "{code:?}: the model arrived"),
                Err(why) => break why,
            }
        };
        assert_eq!(refused, code);
        let control = Control {
            absent: true,
            ..Control::default()
        };
        let run = Run::of(
            Control {
                listed: true,
                ..control
            },
            renderer,
            state,
        );
        assert!(run.rejected().is_empty(), "{:?}", run.rejected());
    }
}

/// The rows that hold a face's weights are no room for another model's joints.
#[test]
fn a_models_rows_are_counted_without_the_weights_of_another() {
    // The face needs five rows for nodes and joints, and the other model six.
    let other = twice(Face::small().moved(&[0.0; 2]));
    let (records, entries) = listed_records(vec![Face::small().record(), other]);
    let arrive = |rows| {
        let built = Solids::new().morphed_models::<Turned>(assets(&entries), 1, rows);
        let (solids, state) = built.unwrap();
        let mut renderer = Renderer::new(Default::default(), 1, 1);
        renderer.add(solids);
        renderer.add(exact_game_post::Post::builtins().lit());
        let mut arrival = state.assets().group("start", 65536).unwrap();
        for (entry, (_, bytes)) in entries.iter().zip(&records) {
            arrival.record(entry.digest, bytes.clone()).unwrap();
        }
        loop {
            match arrival.step(&mut renderer) {
                Ok(true) => break None,
                Ok(false) => {}
                Err(why) => break Some(why),
            }
        }
    };
    assert_eq!(arrive(6), None);
    assert_eq!(arrive(5), Some(Refused::AnimationRows));
}

/// What the scene gives a target of the head at the control's `head`.
fn share(target: usize, head: f32) -> f32 {
    head * (target % 5) as f32 / 4.0
}

/// A frame with the weights of a 15,000-vertex head moving writes that head's
/// matrix rows and nothing of its targets, and ends as the head moved by hand.
#[test]
#[ignore = "animation device laws run hourly"]
fn a_moving_head_with_52_targets_writes_only_its_weights() {
    let targets = Face::head(52);
    let weights: Vec<_> = (0..52).map(|t| share(t, 0.5)).collect();
    let pictures = [&targets, &targets.moved(&weights)].map(|face| {
        let record = face.record();
        let bytes = record.len();
        let control = Control {
            head: 0.1,
            ..Control::default()
        };
        let mut run = Run::with(control, vec![record]);
        let mut gpu = device::device().expect("animation needs an adapter");
        run.change(|c| c.head = 0.5);
        let mut times = [Vec::new(), Vec::new()];
        let mut drawn = Vec::new();
        for n in 0..=60 {
            let start = std::time::Instant::now();
            let frame = run.draw(n as f32 / 60.0);
            times[0].push(start.elapsed());
            let start = std::time::Instant::now();
            drawn.push(device::draw(&mut gpu, &[frame]).remove(0));
            times[1].push(start.elapsed());
            #[cfg(debug_assertions)]
            if n == 0 {
                run.state.clear_work();
            }
        }
        // Two joints and the five rows that hold 52 weights.
        let moves = !face.targets.is_empty();
        #[cfg(debug_assertions)]
        assert_eq!(run.state.work().bytes, u64::from(moves) * 60 * 7 * 48);
        assert_eq!(differing(&drawn[0], &drawn[60]) > 100, moves);
        let [built, seen] = times.map(|mut times| {
            times.sort();
            times[30]
        });
        println!(
            "{} targets, record {bytes} bytes; median frame: built {built:?}, drawn and read back {seen:?}",
            face.targets.len(),
        );
        drawn.remove(60)
    });
    assert_eq!(differing(&pictures[0], &pictures[1]), 0);
}
