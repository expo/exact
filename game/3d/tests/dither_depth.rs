//! Camera depth must keep the same fragments as lit colour.
#![cfg(not(target_arch = "wasm32"))]

use crate::{device, target};
use exact_game_3d::{AlphaMode, Material, MaterialId, Shape, ShapeId, Solid, Solids};
use exact_game_core::math::{Pose, Vec3};
use exact_game_core::*;
use exact_game_post::{Effect, Parameters, Post, SnippetField, ViewPost};
use exact_game_render_core::{Place, Renderer};
use exact_gpu_device::{Capabilities, Handle, PresentTarget};

#[derive(Clone, Copy, Debug, PartialEq, Data)]
struct Coverage;

impl Effect for Coverage {
    const NAME: &'static str = "coverage";
    const DEPTH: bool = true;
    const WGSL: &'static str = r#"
fn effect(colour: vec4f, depth: vec4f, size: vec2f, point: vec2f, p: array<vec4f, 8>) -> vec4f {
    return vec4f(select(0., 1., colour.r > 0.), select(0., 1., depth.x > 0.), 0., 1.);
}"#;
    const FIELDS: &'static [SnippetField] = &[];
    fn parameters(&self, _: &mut Parameters) {}
}

components! { looks: [Coverage] }

struct Strips;
impl Game for Strips {
    type Args = ();
    fn registration() -> Registration {
        Registration::new()
            .list(list())
            .list(exact_game_render_core::list())
            .list(exact_game_3d::list())
            .list(exact_game_3d::effects_list())
            .list(exact_game_post::list())
    }
    fn setup(_: &mut World, _: &()) {}
    fn tick(_: &mut World, _: &Input, _: &()) {}
    fn present(_: &Read, p: &mut Present, _: &Settings) {
        p.global(|out| {
            for (i, name) in ["invisible", "opaque", "cutout", "hole"]
                .into_iter()
                .enumerate()
            {
                let pose = Pose {
                    translation: Vec3::new(i as f32 - 1.5, 0.0, -3.0),
                    ..Pose::IDENTITY
                };
                out.instance(name)
                    .look(Place(pose))
                    .look(Solid::new(ShapeId(0), MaterialId(i as u32)));
            }
        });
    }
    fn view(_: &Read, v: &mut ViewTick) {
        v.camera(Camera::new(Pose::IDENTITY, Lens::orthographic(4.0)));
        v.post(Coverage);
    }
}

#[test]
fn camera_depth_matches_dithered_colour() {
    let Some(mut gpu) = device::device() else {
        return eprintln!("not run: no adapter");
    };
    let mut sim = Sim::new::<Strips>((), 1, Identity::default()).unwrap();
    let side = target::SIDE;
    let size = Size {
        width: side as f32,
        height: side as f32,
    };
    let mut view = View::new(ViewId(0), size, 1.0).lit();
    let mut renderer = Renderer::new(Capabilities::default(), 1, 1);
    let mut solids = Solids::new();
    solids.effects();
    solids.no_sky();
    solids.shape(Shape::cuboid(Vec3::new(0.5, 2.0, 0.1)));
    let red = Material::new([0.0; 3])
        .emissive([10.0, 0.0, 0.0])
        .opacity(0.5);
    let mut cutout = red.alpha(AlphaMode::CutOut(0.5));
    solids.material(red.opacity(0.0));
    solids.material(red);
    solids.material(cutout);
    cutout.base[3] = 0.0;
    solids.material(cutout);
    renderer.add(solids);
    renderer.add(Post::new().lit().effect::<Coverage>());
    renderer.advance(&mut sim, &mut [&mut view], 1, &Settings::default());
    let tex = Handle::new(0, 1);
    let mut frame = renderer.frame(&sim, &view, 1.0, PresentTarget::SharedTexture(tex));
    target::read_scene(&mut frame, tex);
    let pixels = device::draw(&mut gpu, &[frame]);
    let mut covered = [0; 4];
    for (i, pixel) in pixels[0].as_chunks::<4>().0.iter().enumerate() {
        let strip = i % side as usize * 4 / side as usize;
        assert_eq!(pixel[0], pixel[1], "colour and depth disagree at pixel {i}");
        covered[strip] += u32::from(pixel[0] > 0);
    }
    assert_eq!([covered[0], covered[3]], [0, 0]);
    for count in &covered[1..3] {
        assert!((1..side * side / 4).contains(count), "{covered:?}");
    }
}
