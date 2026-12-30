//! Deformed triangle meshes (`Sprites::meshes`): their pixels among the sprites'
//! against a painter's reference, what a deformation writes, late pictures, the
//! budget and the refusals. The pixel checks report themselves not run where this
//! machine has no adapter.
#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::*;
use exact_game_2d::*;
use exact_game_asset::{catalogue, record, Arrival, Cells, Entry, Kind, Place, Sampling, Shelf};
use exact_game_core::math::{Pose, Vec2};
use exact_game_core::*;
use exact_game_fx::{Effect, Emit, Id, Named};
use exact_game_render_core::{Filter, Renderer};
use exact_gpu_device::{BlendFactor, Command};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};

/// The side of the view in pixels, and its pixels a world unit.
const SIDE: u32 = 64;
const UNIT: f32 = 8.0;

/// What an entity shows: an index into the case's looks.
#[derive(Clone, Copy, Debug, PartialEq, Data)]
struct Shown {
    index: u32,
    /// Changes with each edit, so that the scope runs again.
    edit: u32,
}
components! { saved: [Shown], }

#[derive(Clone)]
enum Look {
    Sprite(Sprite),
    Mesh(Mesh2d),
    /// A mesh in the view's overlay.
    Overlay(Mesh2d),
    Burst(Id, i32),
}
type Looks = Rc<RefCell<Vec<Option<Look>>>>;

thread_local! {
    // `Game` has no instance, so a case hands `present` its looks here.
    static LOOKS: Looks = Rc::default();
}

struct Stage;
impl Game for Stage {
    type Args = Vec<[f32; 2]>;
    fn registration() -> Registration {
        Registration::new()
            .list(list())
            .list(exact_game_2d::list())
            .list(mesh_list())
            .list(exact_game_fx::list())
    }
    fn setup(w: &mut World, places: &Vec<[f32; 2]>) {
        for (index, [x, y]) in places.iter().enumerate() {
            let index = index as u32;
            w.spawn((Shown { index, edit: 0 }, Transform(at(*x, *y, 0.0))));
        }
    }
    fn tick(_: &mut World, _: &Input, _: &Vec<[f32; 2]>) {}
    fn present(w: &Read, p: &mut Present, _: &Settings) {
        p.each::<Shown>(w, |_, shown, out| {
            let look = LOOKS.with(|l| l.borrow()[shown.index as usize].clone());
            match look {
                Some(Look::Sprite(s)) => drop(out.look(s)),
                Some(Look::Mesh(m)) => drop(out.look(m)),
                Some(Look::Burst(id, layer)) => drop(out.look(Emit::burst(id).layer(layer))),
                Some(Look::Overlay(_)) | None => {}
            }
        });
    }
    fn view(w: &Read, v: &mut ViewTick) {
        w.query::<&Shown>().for_each_entity(|e, shown| {
            let look = LOOKS.with(|l| l.borrow()[shown.index as usize].clone());
            if let Some(Look::Overlay(mesh)) = look {
                v.look(e, mesh);
            }
        });
        v.camera(Camera::new(
            Pose::IDENTITY,
            Lens::orthographic(SIDE as f32 / UNIT),
        ));
    }
}

/// Held while a device is open: a Vulkan loader can fail when one thread opens a
/// device as another closes one.
static DEVICE: Mutex<()> = Mutex::new(());

/// A world of looks, its renderer and one view.
struct Bench {
    sim: Sim,
    renderer: Renderer,
    view: View,
}
impl Bench {
    fn new(sprites: Sprites, looks: Vec<([f32; 2], Look)>) -> Bench {
        let (places, looks): (Vec<_>, Vec<_>) = looks.into_iter().unzip();
        LOOKS.with(|l| *l.borrow_mut() = looks.into_iter().map(Some).collect());
        let mut bench = Bench {
            sim: Sim::new::<Stage>(places, 1, Identity::default()).unwrap(),
            renderer: new_renderer(sprites, 1),
            view: view(SIDE, SIDE, 1.0),
        };
        bench.advance(0);
        bench
    }
    fn advance(&mut self, ticks: u64) {
        let views = &mut [&mut self.view];
        self.renderer
            .advance(&mut self.sim, views, ticks, &Settings::default());
    }
    fn show(&mut self, index: usize, look: Option<Look>) {
        LOOKS.with(|l| l.borrow_mut()[index] = look);
        self.sim.edit(|w| {
            let mut all = Vec::new();
            w.query::<&Shown>()
                .for_each_entity(|e, s| all.push((e, s.index)));
            let (entity, _) = all.into_iter().find(|(_, i)| *i as usize == index).unwrap();
            w.require_mut::<Shown>(entity).edit += 1;
        });
        self.advance(1);
    }
    /// The view's pixels, after `seed` has edited the frame's commands.
    fn draw(&mut self, test: &str, seed: fn(&mut [Command])) -> Option<Vec<[u8; 4]>> {
        let _one = DEVICE.lock().unwrap_or_else(PoisonError::into_inner);
        let mut device = gpu::open(test)?;
        gpu::attach(&mut device, 0, [SIDE; 2]).unwrap();
        let to = target(0, 1);
        let mut frame = self.renderer.frame(&self.sim, &self.view, 1.0, to);
        seed(&mut frame.commands);
        Some(gpu::draw(&mut device, frame, 0).unwrap())
    }
    /// The payload units written by `work`.
    #[cfg(debug_assertions)]
    fn written(&mut self, work: impl FnOnce(&mut Bench)) -> u64 {
        let before = self.renderer.counters().payloads_written;
        work(self);
        self.renderer.counters().payloads_written - before
    }
}

fn unseeded(_: &mut [Command]) {}

/// A quad between two corners in world units, its picture upright.
fn quad(region: Region, [x0, y0, x1, y1]: [f32; 4]) -> MeshPart {
    let v = Vec2::new;
    MeshPart::new(
        region,
        [v(x0, y1), v(x1, y1), v(x1, y0), v(x0, y0)],
        [v(0.0, 0.0), v(1.0, 0.0), v(1.0, 1.0), v(0.0, 1.0)],
        [0, 1, 2, 0, 2, 3],
    )
}

/// The colours as the blend states define them, one rectangle after another.
struct Painter(Vec<[f32; 3]>);
impl Painter {
    fn new() -> Painter {
        Painter(vec![[0.0; 3]; (SIDE * SIDE) as usize])
    }
    fn rect(&mut self, [x0, y0, x1, y1]: [f32; 4], colour: [u8; 4], blend: MeshBlend) {
        let middle = SIDE as f32 / 2.0;
        for (at, held) in self.0.iter_mut().enumerate() {
            let x = ((at as u32 % SIDE) as f32 + 0.5 - middle) / UNIT;
            let y = (middle - (at as u32 / SIDE) as f32 - 0.5) / UNIT;
            if !(x0..x1).contains(&x) || !(y0..y1).contains(&y) {
                continue;
            }
            let [r, g, b, a] = colour.map(|c| f32::from(c) / 255.0);
            for (held, source) in held.iter_mut().zip([r, g, b]) {
                *held = match blend {
                    MeshBlend::Add => *held + source * a,
                    MeshBlend::Multiply => *held * (source * a + 1.0 - a),
                    _ => source * a + *held * (1.0 - a),
                }
                .min(1.0);
            }
        }
    }
    fn check(&self, pixels: &[[u8; 4]]) -> Check {
        for (at, (want, got)) in self.0.iter().zip(pixels).enumerate() {
            let near = (0..3).all(|c| (want[c] * 255.0 - f32::from(got[c])).abs() <= 2.5);
            let at = [at as u32 % SIDE, at as u32 / SIDE];
            let want = want.map(|c| (c * 255.0).round() as u8);
            ensure!(
                near,
                "pixel {at:?} is {got:?}, and the painter's is {want:?}"
            );
        }
        Ok(())
    }
}

const WHITE: Region = Region::Cell(0);

fn sprite(tint: [u8; 4], size: f32, layer: i16) -> Look {
    let sprite = Sprite::cell(0, Vec2::splat(size)).tint(tint);
    Look::Sprite(sprite.blend(Blend::Alpha).layer(layer))
}

/// Blended parts of one mesh over a sprite and under another.
fn blends(test: &str, front: i16, seed: fn(&mut [Command])) -> Option<Check> {
    use MeshBlend::{Add, Alpha, Multiply};
    let parts = [
        ([-3.0, -3.0, 2.0, 2.0], [200, 80, 40, 180], Alpha),
        ([-2.0, -4.0, 1.0, 3.0], [60, 90, 120, 128], Add),
        ([-3.0, -1.0, 3.0, 1.0], [30, 200, 90, 150], Alpha),
        ([-1.0, -3.0, 3.0, 3.0], [250, 120, 60, 200], Multiply),
        ([0.0, -2.0, 4.0, 0.0], [90, 40, 10, 255], Add),
    ];
    let mesh = parts.map(|(rect, tint, blend)| quad(WHITE, rect).tint(tint).blend(blend));
    let (behind, over) = ([90, 120, 200, 255], [255, 255, 0, 100]);
    let mut bench = Bench::new(
        Sprites::without_atlas().meshes(),
        vec![
            ([1.0, 1.0], sprite(over, 3.0, front)),
            ([0.0, 0.0], Look::Mesh(Mesh2d::new(mesh))),
            ([0.0, 0.0], sprite(behind, 8.0, -1)),
        ],
    );
    let pixels = bench.draw(test, seed)?;
    let mut painter = Painter::new();
    painter.rect([-4.0, -4.0, 4.0, 4.0], behind, Alpha);
    for (rect, tint, blend) in parts {
        painter.rect(rect, tint, blend);
    }
    painter.rect([-0.5, -0.5, 2.5, 2.5], over, Alpha);
    Some(painter.check(&pixels))
}

#[test]
fn parts_blend_in_their_order_between_the_sprites_of_two_layers() {
    if let Some(check) = blends("mesh blends", 1, unseeded) {
        check.unwrap();
    }
}
#[test]
fn seeded_front_sprite_behind_the_mesh_is_refused() {
    let found = blends("seeded mesh layer", -1, unseeded);
    if let Some(check) = found {
        refused(check, "the painter's");
    }
}
#[test]
fn seeded_multiply_as_cover_is_refused() {
    let found = blends("seeded mesh blend", 1, |commands| {
        let mut seeded = 0;
        for command in commands {
            if let Command::CreateRenderPipeline(_, desc) = command {
                for blend in desc.targets.iter_mut().filter_map(|t| t.blend.as_mut()) {
                    if blend.color.src == BlendFactor::Dst {
                        blend.color.src = BlendFactor::One;
                        seeded += 1;
                    }
                }
            }
        }
        assert_eq!(seeded, 1, "one pipeline multiplies");
    });
    if let Some(check) = found {
        refused(check, "the painter's");
    }
}

/// A quad of a mesh is the sprite of its region at its pose, to the byte.
fn as_the_sprite(test: &str, install: fn() -> Sprites, region: Region, attach: Option<PixelArt>) {
    let place = [0.3, -0.7];
    let sprite = Sprite::cell(0, Vec2::splat(3.0));
    let sprite = sprite
        .region(region)
        .blend(Blend::Alpha)
        .tint([255, 200, 255, 230]);
    let part = quad(region, [-1.5, -1.5, 1.5, 1.5]).tint(sprite.tint);
    let mesh = Mesh2d::new([part]).layer(4);
    let drawn = [Look::Sprite(sprite.layer(4)), Look::Mesh(mesh)].map(|look| {
        let mut bench = Bench::new(install(), vec![(place, look)]);
        if let Some(pixel) = &attach {
            pixel.attach(&mut bench.renderer, bench.view.id());
        }
        for (filter, layer) in [(Filter::Nearest, 0), (Filter::Linear, 1)] {
            if matches!(region, Region::Layer { filter: f, .. } if f == filter) {
                let texels: Vec<u8> = (0..16)
                    .flat_map(|i| [i * 16, 255 - i * 9, 77, 255])
                    .collect();
                write(&mut bench.renderer, filter, layer, [0, 0, 4, 4], &texels);
            }
        }
        let report = bench.renderer.report(&bench.sim, &bench.view, 1.0);
        assert_eq!(report.seen.len(), 1);
        (report.seen[0].placed, bench.draw(test, unseeded))
    });
    let [(sprite_at, sprite), (mesh_at, mesh)] = drawn;
    for (a, b) in sprite_at.rect.iter().zip(mesh_at.rect) {
        assert!((a - b).abs() < 1e-3, "{sprite_at:?} {mesh_at:?}");
    }
    assert_eq!(
        (sprite_at.layer, sprite_at.tint),
        (mesh_at.layer, mesh_at.tint)
    );
    if let Some(pixels) = &sprite {
        assert!(pixels.iter().any(|p| p[..3] != pixels[0][..3]), "a sprite");
    }
    assert!(
        sprite == mesh,
        "{test}: the quad's pixels are not the sprite's"
    );
}

fn four() -> Atlas {
    let colours = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255; 4],
    ];
    Atlas::flat(2, 2, &colours)
}
const WHOLE: Region = Region::Rect {
    x: 0,
    y: 0,
    width: 4,
    height: 4,
};
fn grid() -> PixelArt {
    let art = PixelArt::new([32, 32]).integer_scale([9, 9, 9, 255]);
    art.snapping().parallax(4, 0.5)
}

#[test]
fn a_quad_of_an_atlas_region_is_its_sprite() {
    as_the_sprite("mesh atlas", || Sprites::new(four()).meshes(), WHOLE, None);
}
#[test]
fn a_quad_on_a_pixel_grid_is_its_sprite() {
    let install = || Sprites::new(four()).pixel_art(grid()).shapes().meshes();
    as_the_sprite("mesh pixel art", install, WHOLE, Some(grid()));
}
#[test]
fn a_quad_of_a_layer_of_either_array_is_its_sprite() {
    for (filter, layer) in [(Filter::Nearest, 0), (Filter::Linear, 1)] {
        let install = || {
            let sprites = Sprites::without_atlas().layers(Filter::Nearest, 1, [4; 2]);
            sprites.layers(Filter::Linear, 2, [4; 2]).text().meshes()
        };
        let rect = [0, 0, 4, 4];
        let region = Region::Layer {
            filter,
            layer,
            rect,
        };
        as_the_sprite("mesh layer", install, region, None);
    }
}

/// A strip of `n` columns whose right end is moved by `bend`.
fn strip(n: u16, bend: f32) -> MeshPart {
    let along = |i: u16| f32::from(i) / f32::from(n);
    let point = |i: u16, y| Vec2::new(-2.0 + along(i) * (4.0 + bend), y);
    let points: Vec<_> = (0..=n)
        .flat_map(|i| [point(i, -1.0), point(i, 1.0)])
        .collect();
    let uvs: Vec<_> = (0..=n)
        .flat_map(|i| [Vec2::new(along(i), 1.0), Vec2::new(along(i), 0.0)])
        .collect();
    let indices: Vec<_> = (0..n)
        .flat_map(|i| [0, 1, 2, 2, 1, 3].map(|c| i * 2 + c))
        .collect();
    MeshPart::new(WHITE, points, uvs, indices)
}

#[test]
fn a_deformation_draws_the_new_points_and_writes_no_others() {
    let still = quad(WHITE, [-3.0, -3.0, 3.0, -2.0]).tint([0, 0, 255, 255]);
    let mut bench = Bench::new(
        Sprites::without_atlas().meshes(),
        vec![(
            [0.0; 2],
            Look::Mesh(Mesh2d::new([strip(150, 0.0), still.clone()])),
        )],
    );
    let bent = Mesh2d::new([strip(150, 1.0), still.clone()]);
    #[cfg(debug_assertions)]
    {
        // 302 points are 51 units of six, and the strip's first unit holds its bounds.
        let deformed = bench.written(|b| b.show(0, Some(Look::Mesh(bent.clone()))));
        assert_eq!(deformed, 52);
        let same = Mesh2d::new([strip(150, 1.0), still.clone()]);
        assert_eq!(bench.written(|b| b.show(0, Some(Look::Mesh(same)))), 0);
        let tinted = bent.clone().tint([255, 255, 255, 128]);
        let tinted = bench.written(|b| b.show(0, Some(Look::Mesh(tinted))));
        assert_eq!(tinted, 0, "a tint is in the record");
    }
    bench.show(0, Some(Look::Mesh(bent)));
    let mut painter = Painter::new();
    painter.rect([-2.0, -1.0, 3.0, 1.0], [255; 4], MeshBlend::Alpha);
    painter.rect([-3.0, -3.0, 3.0, -2.0], still.tint, MeshBlend::Alpha);
    if let Some(pixels) = bench.draw("mesh deformation", unseeded) {
        painter.check(&pixels).unwrap();
        let before = Bench::new(
            Sprites::without_atlas().meshes(),
            vec![([0.0; 2], Look::Mesh(Mesh2d::new([strip(150, 0.0), still])))],
        )
        .draw("mesh deformation", unseeded);
        refused(painter.check(&before.unwrap()), "the painter's");
    }
}

#[test]
fn parts_come_go_and_change_size_without_keeping_payloads() {
    let mesh = |sizes: &[u16]| {
        let parts: Vec<_> = sizes.iter().map(|&n| strip(n, 0.0)).collect();
        Some(Look::Mesh(Mesh2d::new(parts)))
    };
    let mut bench = Bench::new(
        Sprites::without_atlas().meshes(),
        vec![([0.0; 2], mesh(&[3, 40, 7]).unwrap())],
    );
    for sizes in [&[3, 41, 7][..], &[90, 1], &[], &[1, 2, 3, 4], &[4, 3, 2, 1]] {
        bench.show(0, mesh(sizes));
        let report = bench.renderer.report(&bench.sim, &bench.view, 1.0);
        let triangles: Vec<_> = report
            .seen
            .iter()
            .map(|s| s.record.count.unwrap())
            .collect();
        let expected: Vec<_> = sizes.iter().map(|&n| u32::from(n) * 2).collect();
        assert_eq!(triangles, expected);
        for seen in &report.seen {
            let kind = describe(seen).unwrap().kind;
            assert_eq!(kind, DrawnKind::MeshPart(MeshBlend::Alpha));
        }
    }
    let mut painter = Painter::new();
    painter.rect([-2.0, -1.0, 2.0, 1.0], [255; 4], MeshBlend::Alpha);
    if let Some(pixels) = bench.draw("mesh sizes", unseeded) {
        painter.check(&pixels).unwrap();
    }
    bench.show(0, None);
    #[cfg(debug_assertions)]
    assert_eq!(bench.renderer.counters().payloads_live, 0);
}

#[test]
fn a_mesh_ordered_by_y_passes_a_sprite_as_it_moves() {
    let mesh = Mesh2d::new([quad(WHITE, [-2.0, -2.0, 2.0, 2.0])]).order(Order::Y);
    let cell = Sprite::cell(0, Vec2::splat(2.0)).tint([255, 0, 0, 255]);
    let cell = cell.blend(Blend::Alpha).order(Order::Y);
    let mut bench = Bench::new(
        Sprites::without_atlas().meshes(),
        vec![
            ([0.0, 0.5], Look::Mesh(mesh)),
            ([0.0; 2], Look::Sprite(cell)),
        ],
    );
    let order = |bench: &Bench| {
        let report = bench.renderer.report(&bench.sim, &bench.view, 1.0);
        let kinds = report.seen.iter().map(|s| describe(s).unwrap().kind);
        kinds.map(|k| k == DrawnKind::Sprite).collect::<Vec<_>>()
    };
    assert_eq!(order(&bench), [false, true]);
    bench.sim.edit(|w| {
        let mut moved = None;
        w.query::<&Shown>()
            .for_each_entity(|e, s| moved = moved.or((s.index == 0).then_some(e)));
        w.require_mut::<Transform>(moved.unwrap()).0.translation.y = -0.5;
    });
    bench.advance(1);
    assert_eq!(order(&bench), [true, false]);
}

#[test]
fn a_mesh_past_the_budget_is_left_out_whole_and_named() {
    let options = MeshOptions {
        points: 100,
        triangles: 60,
    };
    let mesh = |n| Look::Mesh(Mesh2d::new([strip(n, 0.0)]));
    let mut bench = Bench::new(
        Sprites::without_atlas().meshes_with(options),
        vec![
            ([0.0; 2], mesh(20)),
            ([0.0; 2], mesh(20)),
            ([0.0; 2], mesh(5)),
        ],
    );
    let seen = |bench: &Bench| {
        let report = bench.renderer.report(&bench.sim, &bench.view, 1.0);
        let counts: Vec<_> = report.seen.iter().filter_map(|s| s.record.count).collect();
        let named = report
            .rejected
            .iter()
            .all(|r| r.reason.contains("MeshOptions"));
        assert!(named);
        (counts, report.rejected.len())
    };
    assert_eq!(seen(&bench), (vec![40, 10], 1));
    bench.show(0, None);
    assert_eq!(seen(&bench), (vec![40, 10], 0));
    bench.show(2, Some(mesh(30)));
    assert_eq!(seen(&bench), (vec![40], 1));
}

#[test]
fn a_view_s_overlay_has_a_budget_of_its_own() {
    let options = MeshOptions {
        points: 50,
        triangles: 40,
    };
    let mesh = |n| Mesh2d::new([strip(n, 0.0)]);
    let mut bench = Bench::new(
        Sprites::without_atlas().meshes_with(options),
        vec![
            ([0.0; 2], Look::Mesh(mesh(20))),
            ([0.0; 2], Look::Overlay(mesh(15))),
        ],
    );
    let triangles = |bench: &Bench| {
        let report = bench.renderer.report(&bench.sim, &bench.view, 1.0);
        let counts: Vec<_> = report.seen.iter().filter_map(|s| s.record.count).collect();
        (counts, report.rejected.len())
    };
    assert_eq!(triangles(&bench), (vec![40, 30], 0));
    bench.show(1, Some(Look::Overlay(mesh(21))));
    assert_eq!(triangles(&bench), (vec![40], 1));
    bench.show(1, None);
    assert_eq!(triangles(&bench), (vec![40], 0));
}

#[test]
fn particles_and_meshes_share_the_blended_order() {
    let effects = [Named::new(
        "dot",
        Effect::burst(1).life(12).size(2.0, 2.0).definition(),
    )];
    let either_order: [fn(&[Named]) -> Sprites; 2] = [
        |effects| Sprites::without_atlas().particles(effects).meshes(),
        |effects| Sprites::without_atlas().meshes().particles(effects),
    ];
    for install in either_order {
        let mut centres = Vec::new();
        for layer in [-1, 1] {
            let mesh = quad(WHITE, [-2.0, -2.0, 2.0, 2.0]).tint([255, 0, 0, 255]);
            let mut bench = Bench::new(
                install(&effects),
                vec![
                    ([0.0; 2], Look::Burst(Id(0), layer)),
                    ([0.0; 2], Look::Mesh(Mesh2d::new([mesh]))),
                ],
            );
            let Some(pixels) = bench.draw("meshes and particles", unseeded) else {
                return;
            };
            let at = |x: u32, y: u32| pixels[(y * SIDE + x) as usize];
            assert_eq!(at(20, 20), [255, 0, 0, 255], "the mesh around the dot");
            centres.push(at(SIDE / 2, SIDE / 2));
        }
        assert_eq!(centres, [[255, 0, 0, 255], [255; 4]]);
    }
}

/// A host may run a view twice before it syncs the renderer once.
#[test]
fn a_mesh_changed_twice_before_a_sync_draws_its_last_points() {
    let bent = |bend| Some(Look::Overlay(Mesh2d::new([strip(4, bend)])));
    let mut bench = Bench::new(
        Sprites::without_atlas().meshes(),
        vec![([0.0; 2], bent(0.0).unwrap())],
    );
    #[cfg(debug_assertions)]
    let before = bench.renderer.counters().payloads_written;
    for bend in [0.5, 1.0] {
        LOOKS.with(|l| l.borrow_mut()[0] = bent(bend));
        bench.sim.view(&mut bench.view, &Settings::default());
    }
    bench.renderer.sync(&bench.sim, &[&bench.view]);
    // Ten points are two units, and the first unit holds their bounds.
    #[cfg(debug_assertions)]
    assert_eq!(bench.renderer.counters().payloads_written - before, 3);
    let mut painter = Painter::new();
    painter.rect([-2.0, -1.0, 3.0, 1.0], [255; 4], MeshBlend::Alpha);
    if let Some(pixels) = bench.draw("mesh changed twice", unseeded) {
        painter.check(&pixels).unwrap();
    }
}

#[cfg(debug_assertions)]
#[test]
fn a_refused_region_leaves_the_payloads_as_they_were() {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    let mut bench = Bench::new(
        Sprites::new(four()).meshes(),
        vec![([0.0; 2], Look::Mesh(Mesh2d::new([strip(3, 0.0)])))],
    );
    let before = bench.renderer.counters();
    let bad = strip(9, 0.0).region(Region::Cell(99));
    let bad = Look::Mesh(Mesh2d::new([strip(40, 0.0), bad]));
    let shown = catch_unwind(AssertUnwindSafe(|| bench.show(0, Some(bad))));
    assert!(shown.is_err(), "a cell the atlas has not");
    let after = bench.renderer.counters();
    assert_eq!(
        (after.payloads_live, after.payloads_written),
        (before.payloads_live, before.payloads_written)
    );
}

const LATE_COLOUR: [u8; 4] = [12, 230, 60, 255];

fn waiting(kept: bool) -> (Sprites, Arrival, u64, Vec<u8>, MeshPart) {
    let colour = LATE_COLOUR;
    let cut = record::Cut::Grid { cols: 1, rows: 1 };
    let data = record::write_picture([4, 4], Sampling::Nearest, 0, cut, &colour.repeat(16));
    let mut hash = data::Hasher::new();
    hash.bytes(&data);
    let digest = hash.finish();
    let entry = Entry {
        handle: 42,
        digest,
        group: exact_game_asset::START,
        bytes: data.len() as u32,
        kind: Kind::Picture,
        place: if kept { Place::Own } else { Place::Nearest },
        sampling: Sampling::Nearest,
        border: 0,
        layer: if kept { u32::MAX } else { 0 },
        origin: [0, 0],
        size: [4, 4],
        cells: Cells::Grid([1, 1]),
        keepers: u32::from(kept),
    };
    let shelf = Shelf::default();
    let catalogue = catalogue::write(4, [u32::from(!kept), 0], &[entry], &[]);
    let arrival = Arrival::begin(&shelf, catalogue, 4096).unwrap();
    let sprites = if kept {
        Sprites::kept(&shelf, exact_game_asset::Texture(42))
    } else {
        Sprites::without_atlas().pictures(&shelf)
    };
    let region = Region::Picture {
        picture: Picture(42),
        frame: 0,
    };
    let part = quad(region, [-2.0, -2.0, 2.0, 2.0]);
    (sprites, arrival, digest, data, part)
}

#[test]
fn only_the_last_mesh_or_particle_releases_the_shelf() {
    use exact_game_fx::Frame;
    const FRAMES: [Frame; 1] = [Frame::Picture {
        picture: Picture(42),
        frame: 0,
    }];
    let effects = [
        Named::new(
            "late",
            Effect::burst(1).life(12).frames(&FRAMES).definition(),
        ),
        Named::new("dot", Effect::burst(1).life(12).definition()),
    ];
    for first in [0, 1] {
        let (sprites, _arrival, _, _, part) = waiting(first == 0);
        let mut bench = Bench::new(
            sprites.meshes().particles(&effects),
            vec![
                ([0.0; 2], Look::Mesh(Mesh2d::new([part]))),
                ([0.0; 2], Look::Burst(Id(0), 0)),
                ([0.0; 2], Look::Burst(Id(1), 0)),
            ],
        );
        assert_eq!(bench.renderer.pending_scopes(0), [None]);
        bench.show(first, None);
        assert_eq!(bench.renderer.pending_scopes(0), [None]);
        bench.show(1 - first, None);
        assert!(bench.renderer.pending_scopes(0).is_empty());
    }
}

/// A picture that arrives after the mesh is shown, in a layer or kept as the atlas.
fn late(kept: bool, arrives: bool) -> Check {
    let (sprites, mut arrival, digest, data, part) = waiting(kept);
    let colour = LATE_COLOUR;
    let mut bench = Bench::new(
        sprites.meshes(),
        vec![([0.0; 2], Look::Mesh(Mesh2d::new([part]).order(Order::Y)))],
    );
    #[cfg(debug_assertions)]
    let before = bench.renderer.counters();
    if arrives {
        arrival.record(digest, data).unwrap();
        while !arrive(&mut bench.renderer, &mut arrival).unwrap() {}
    }
    for _ in 0..4 {
        bench.renderer.sync(&bench.sim, &[&bench.view]);
    }
    #[cfg(debug_assertions)]
    ensure!(
        bench.renderer.counters().payloads_written - before.payloads_written == u64::from(arrives),
        "an arrival writes one unit of the part, once"
    );
    let shown = match arrives {
        true => colour,
        false => [255, 0, 255, if cfg!(debug_assertions) { 255 } else { 0 }],
    };
    let mut painter = Painter::new();
    painter.rect([-2.0, -2.0, 2.0, 2.0], shown, MeshBlend::Alpha);
    match bench.draw("late mesh picture", unseeded) {
        Some(pixels) => painter.check(&pixels),
        None => Ok(()),
    }
}

#[test]
fn a_late_picture_is_shown_by_a_mesh_that_does_not_change() {
    for kept in [false, true] {
        late(kept, false).unwrap();
        late(kept, true).unwrap();
    }
}

#[test]
fn the_shader_is_valid_beside_every_kind() {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let none: &[Named] = &[];
    for bits in 0..1u32 << 6 {
        let on = |bit: u32| bits & 1 << bit != 0;
        let mut sprites = Sprites::new(four());
        if on(0) {
            sprites = sprites.shapes();
        }
        if on(1) {
            sprites = sprites.numbers();
        }
        if on(2) {
            sprites = sprites.text();
        }
        if on(3) {
            sprites = sprites.pixel_art(grid());
        }
        if on(4) {
            sprites = sprites.particles(none);
        }
        if on(5) {
            sprites = sprites.layers(Filter::Nearest, 1, [4; 2]);
            sprites = sprites.layers(Filter::Linear, 1, [4; 2]);
        }
        let shader = new_renderer(sprites.meshes(), 1).shaders().remove(0);
        let module = naga::front::wgsl::parse_str(&shader.text)
            .unwrap_or_else(|e| panic!("{bits:b}: {}", e.emit_to_string(&shader.text)));
        assert_eq!(module.entry_points.len(), if on(4) { 6 } else { 4 });
        Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{bits:b}: {e:?}"));
    }
}

fn shows(part: MeshPart) {
    Bench::new(
        Sprites::without_atlas().meshes(),
        vec![([0.0; 2], Look::Mesh(Mesh2d::new([part])))],
    );
}
fn broken(edit: impl FnOnce(&mut MeshPart)) {
    let mut part = quad(WHITE, [-1.0, -1.0, 1.0, 1.0]);
    edit(&mut part);
    shows(part);
}
#[test]
#[should_panic(expected = "give one coordinate for each point")]
fn a_point_without_a_coordinate_is_refused() {
    broken(|part| part.uvs = part.uvs[1..].into());
}
#[test]
#[should_panic(expected = "three indices for each triangle")]
fn half_a_triangle_is_refused() {
    broken(|part| part.indices = [0, 1].into());
}
#[test]
#[should_panic(expected = "has index 4, past its 4 points")]
fn an_index_past_the_points_is_refused() {
    broken(|part| part.indices = [0, 1, 4].into());
}
#[test]
#[should_panic(expected = "point 2 of part 0 of a mesh is not finite")]
fn a_point_that_is_not_finite_is_refused() {
    broken(|part| Rc::make_mut(&mut part.points)[2].x = f32::NAN);
}
#[test]
#[should_panic(expected = "past its limit of 1024")]
fn a_mesh_of_too_many_parts_is_refused() {
    let part = quad(WHITE, [-1.0, -1.0, 1.0, 1.0]);
    Bench::new(
        Sprites::without_atlas().meshes(),
        vec![([0.0; 2], Look::Mesh(Mesh2d::new(vec![part; 1_025])))],
    );
}
