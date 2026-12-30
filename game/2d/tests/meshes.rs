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
        // The next draw is on another device.
        self.renderer.rebuild(1);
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
    fn rect(&mut self, rect: [f32; 4], colour: [u8; 4], blend: MeshBlend) {
        self.clipped(rect, colour, blend, |_, _| 1.0);
    }
    /// A rectangle that shows as far as `cover` says at each pixel's centre.
    fn clipped(
        &mut self,
        [x0, y0, x1, y1]: [f32; 4],
        colour: [u8; 4],
        blend: MeshBlend,
        cover: impl Fn(f32, f32) -> f32,
    ) {
        let middle = SIDE as f32 / 2.0;
        for (at, held) in self.0.iter_mut().enumerate() {
            let x = ((at as u32 % SIDE) as f32 + 0.5 - middle) / UNIT;
            let y = (middle - (at as u32 / SIDE) as f32 - 0.5) / UNIT;
            if !(x0..x1).contains(&x) || !(y0..y1).contains(&y) {
                continue;
            }
            let [r, g, b, a] = colour.map(|c| f32::from(c) / 255.0);
            let a = a * cover(x, y);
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

/// A picture of 4x4 pixels, in a layer or kept by its producer.
fn picture(place: Place, sampling: Sampling, digest: u64, bytes: u32) -> Entry {
    let kept = place == Place::Own;
    Entry {
        handle: 42,
        digest,
        group: exact_game_asset::START,
        bytes,
        kind: Kind::Picture,
        place,
        sampling,
        border: 0,
        layer: if kept { u32::MAX } else { 0 },
        origin: [0, 0],
        size: [4, 4],
        cells: Cells::Grid([1, 1]),
        keepers: u32::from(kept),
    }
}

const LATE_COLOUR: [u8; 4] = [12, 230, 60, 255];

/// A producer that waits for a picture of one colour, and a part that shows it.
fn waiting(place: Place, colour: [u8; 4]) -> (Sprites, Arrival, u64, Vec<u8>, MeshPart) {
    let kept = place == Place::Own;
    let sampling = match place {
        Place::Linear => Sampling::Linear,
        _ => Sampling::Nearest,
    };
    let cut = record::Cut::Grid { cols: 1, rows: 1 };
    let data = record::write_picture([4, 4], sampling, 0, cut, &colour.repeat(16));
    let mut hash = data::Hasher::new();
    hash.bytes(&data);
    let digest = hash.finish();
    let entry = picture(place, sampling, digest, data.len() as u32);
    let shelf = Shelf::default();
    let layers = [Place::Nearest, Place::Linear].map(|p| u32::from(p == place));
    let catalogue = catalogue::write(4, layers, &[entry], &[]);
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
        let (sprites, _arrival, _, _, part) = waiting(
            if first == 0 {
                Place::Own
            } else {
                Place::Nearest
            },
            LATE_COLOUR,
        );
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

/// A picture that arrives after the mesh is shown, in a layer or kept as the atlas: a
/// part's own, or that of a mask which is not drawn.
fn late(place: Place, arrives: bool, mask: bool) -> Check {
    let colour = [12, 230, 60, if mask { 100 } else { 255 }];
    let (sprites, mut arrival, digest, data, part) = waiting(place, colour);
    let parts = match mask {
        // The clipped part has the same picture, so its own alpha counts too.
        true => vec![
            part.clone().tint([0; 4]),
            quad(part.region, [-3.0, -3.0, 3.0, 3.0]).masks([0]),
        ],
        false => vec![part],
    };
    let mut bench = Bench::new(
        sprites.mesh_masks(),
        vec![([0.0; 2], Look::Mesh(Mesh2d::new(parts).order(Order::Y)))],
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
        bench.renderer.counters().payloads_written - before.payloads_written
            == u64::from(arrives) * if mask { 2 } else { 1 },
        "an arrival writes one unit of each part, once"
    );
    let shown = match arrives {
        true => colour,
        false => [255, 0, 255, if cfg!(debug_assertions) { 255 } else { 0 }],
    };
    let mut painter = Painter::new();
    let cover = if mask {
        f32::from(shown[3]) / 255.0
    } else {
        1.0
    };
    let square = [-2.0, -2.0, 2.0, 2.0];
    painter.clipped(square, shown, MeshBlend::Alpha, |_, _| cover);
    match bench.draw("late mesh picture", unseeded) {
        Some(pixels) => painter.check(&pixels),
        None => Ok(()),
    }
}

#[test]
fn a_late_picture_is_shown_by_a_mesh_that_does_not_change() {
    for place in [Place::Own, Place::Nearest, Place::Linear] {
        for mask in [false, true] {
            late(place, false, mask).unwrap();
            late(place, true, mask).unwrap();
        }
    }
}

#[test]
fn the_shader_is_valid_beside_every_kind() {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let none: &[Named] = &[];
    let letters = picture(Place::Own, Sampling::Nearest, 1, 0);
    let letters = catalogue::write(4, [0; 2], &[letters], &[]);
    for bits in 0..1u32 << 8 {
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
        sprites = if on(6) {
            sprites.mesh_masks()
        } else {
            sprites.meshes()
        };
        if on(7) {
            let shelf = Shelf::default();
            Arrival::begin(&shelf, letters.clone(), 4096).unwrap();
            let glyphs = vec![Glyph::new('?', [0, 0, 1, 1], 1.0, Vec2::ZERO)];
            let id = GlyphSetId::new(30);
            let set = GlyphSet::new(id, [0; 2], vec![], 8.0, 7.0, '?', glyphs);
            sprites = sprites.glyph_picture(&shelf, exact_game_asset::Texture(42), set);
        }
        let shader = new_renderer(sprites, 1).shaders().remove(0);
        let module = naga::front::wgsl::parse_str(&shader.text)
            .unwrap_or_else(|e| panic!("{bits:b}: {}", e.emit_to_string(&shader.text)));
        let entries = 4 + 2 * usize::from(on(4)) + 3 * usize::from(on(6));
        assert_eq!(module.entry_points.len(), entries);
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

/// Four columns of white, of alpha 255, 128, 64 and 0.
fn fading() -> Atlas {
    Atlas::flat(1, 4, &[255, 128, 64, 0].map(|a| [255, 255, 255, a]))
}
const COLUMNS: Region = Region::Rect {
    x: 0,
    y: 0,
    width: 4,
    height: 1,
};
/// The alpha of `fading` over a rectangle, and none outside it.
fn fade([x0, y0, x1, y1]: [f32; 4], x: f32, y: f32) -> f32 {
    if !(x0..x1).contains(&x) || !(y0..y1).contains(&y) {
        return 0.0;
    }
    [255.0, 128.0, 64.0, 0.0][((x - x0) / (x1 - x0) * 4.0) as usize] / 255.0
}

const EYE: [f32; 4] = [-3.0, -2.0, 1.0, 2.0];
const LID: [f32; 4] = [-1.0, -3.0, 3.0, 1.0];
const IRIS: [f32; 4] = [-3.5, -3.5, 3.5, 3.5];
const SHOWN: [u8; 4] = [200, 90, 40, 230];

/// A part larger than its masks, over a sprite: clipped by the masks given, which are
/// not drawn themselves. The painter clips it by `union`.
fn clip(
    test: &str,
    masks: &[u16],
    blend: MeshBlend,
    inverted: bool,
    union: impl Fn(f32, f32) -> f32,
) -> Check {
    let hidden = |rect| quad(COLUMNS, rect).tint([0; 4]);
    let iris = quad(Region::Cell(0), IRIS).tint(SHOWN).blend(blend);
    let iris = iris.masks(masks).inverted(inverted);
    let behind = [90, 120, 200, 255];
    let back = quad(Region::Cell(0), [-4.0, -4.0, 4.0, 4.0]).tint(behind);
    // The clipped part comes first, so its masks' runs are later than its own.
    let mesh = Mesh2d::new([iris, hidden(EYE), hidden(LID)]);
    let mut bench = Bench::new(
        Sprites::new(fading()).mesh_masks(),
        vec![
            ([0.0; 2], Look::Mesh(Mesh2d::new([back]).layer(-1))),
            ([0.0; 2], Look::Mesh(mesh)),
        ],
    );
    let Some(pixels) = bench.draw(test, unseeded) else {
        return Ok(());
    };
    let mut painter = Painter::new();
    painter.rect([-4.0, -4.0, 4.0, 4.0], behind, MeshBlend::Alpha);
    painter.clipped(IRIS, SHOWN, blend, |x, y| match inverted {
        true => 1.0 - union(x, y),
        false => union(x, y),
    });
    painter.check(&pixels)
}

#[test]
fn a_part_shows_as_far_as_its_masks_pictures_say() {
    use MeshBlend::{Add, Alpha, Multiply};
    for blend in [Alpha, Add, Multiply] {
        for inverted in [false, true] {
            let eye = |x, y| fade(EYE, x, y);
            let lid = |x, y| fade(LID, x, y);
            let both = |x, y| eye(x, y).max(lid(x, y));
            clip("one mask", &[1], blend, inverted, eye).unwrap();
            clip("two masks", &[1, 2], blend, inverted, both).unwrap();
            clip("no mask", &[], blend, false, |_, _| 1.0).unwrap();
        }
    }
}
/// Eight masks side by side, the most a part may have: each alone clips its own strip.
#[test]
fn each_of_eight_masks_clips() {
    let strips = [0, 1, 2, 3, 4, 5, 6, 7].map(|n| n as f32 - 4.0);
    let strips = strips.map(|x| [x, -2.0, x + 1.0, 2.0]);
    let mut parts = strips.map(|rect| quad(COLUMNS, rect).tint([0; 4])).to_vec();
    let sheet = quad(Region::Cell(0), [-4.0, -4.0, 4.0, 4.0]).tint(SHOWN);
    parts.push(sheet.masks([0, 1, 2, 3, 4, 5, 6, 7]));
    let shown = Look::Mesh(Mesh2d::new(parts));
    let mut bench = Bench::new(Sprites::new(fading()).mesh_masks(), vec![([0.0; 2], shown)]);
    let Some(pixels) = bench.draw("eight masks", unseeded) else {
        return;
    };
    let mut painter = Painter::new();
    painter.clipped([-4.0, -4.0, 4.0, 4.0], SHOWN, MeshBlend::Alpha, |x, y| {
        strips
            .iter()
            .map(|&rect| fade(rect, x, y))
            .fold(0.0, f32::max)
    });
    painter.check(&pixels).unwrap();
}
#[test]
fn seeded_masks_against_another_rule_are_refused() {
    let Some(_) = gpu::open("seeded masks") else {
        return;
    };
    let alpha = MeshBlend::Alpha;
    let eye = |x, y| fade(EYE, x, y);
    let lid = |x, y| fade(LID, x, y);
    let refused = |check| refused(check, "the painter's");
    refused(clip("unclipped", &[], alpha, false, eye));
    refused(clip("second mask left out", &[1], alpha, false, |x, y| {
        eye(x, y).max(lid(x, y))
    }));
    refused(clip("masks intersected", &[1, 2], alpha, false, |x, y| {
        eye(x, y).min(lid(x, y))
    }));
    refused(clip("not inverted", &[1], alpha, false, |x, y| {
        1.0 - eye(x, y)
    }));
    refused(clip("one bit of alpha", &[1], alpha, false, |x, y| {
        eye(x, y).round()
    }));
}

/// A white disc of `n` triangles about a centre, as an eye's white is.
fn disc(n: u16, [x, y]: [f32; 2], radius: f32) -> MeshPart {
    let around = |i: u16| f32::from(i) / f32::from(n) * std::f32::consts::TAU;
    let mut points = vec![Vec2::new(x, y)];
    points.extend((0..n).map(|i| {
        let (sin, cos) = around(i).sin_cos();
        Vec2::new(x + cos * radius, y + sin * radius)
    }));
    let indices: Vec<_> = (0..n).flat_map(|i| [0, i + 1, (i + 1) % n + 1]).collect();
    let uvs = vec![Vec2::splat(0.5); points.len()];
    MeshPart::new(WHITE, points, uvs, indices)
}

/// The edge of a mask is the edge that the rasterizer gives the mask's own triangles. A
/// driver moves each point to a grid of at least 16 steps a pixel (Vulkan's least
/// `subPixelPrecisionBits` is 4), so a pixel whose centre is that near the outline may differ.
#[test]
fn a_part_clipped_by_a_shape_is_the_shape() {
    let place = [0.13, -0.21];
    let draw = |parts: Vec<MeshPart>| {
        let shown = Look::Mesh(Mesh2d::new(parts));
        let mut bench = Bench::new(Sprites::without_atlas().mesh_masks(), vec![(place, shown)]);
        bench.draw("mask edges", unseeded)
    };
    let colour = [240, 180, 20, 255];
    for n in [3, 7, 64, 900] {
        let shape = disc(n, [0.2, 0.1], 2.9);
        let rim: Vec<_> = shape.points[1..]
            .iter()
            .map(|p| {
                let middle = SIDE as f32 / 2.0;
                let [x, y] = [p.x + place[0], p.y + place[1]].map(|at| at * UNIT);
                Vec2::new(middle + x, middle - y)
            })
            .collect();
        // How far a pixel's centre is from the outline, in pixels.
        let from_rim = |at: usize| {
            let at = Vec2::new((at as u32 % SIDE) as f32, (at as u32 / SIDE) as f32);
            let at = at + Vec2::splat(0.5);
            let next = rim.iter().cycle().skip(1);
            let sides = rim.iter().zip(next).map(|(&a, &b)| {
                let along = ((at - a).dot(b - a) / (b - a).dot(b - a)).clamp(0.0, 1.0);
                (at - a - (b - a) * along).length()
            });
            sides.fold(f32::MAX, f32::min)
        };
        let Some(drawn) = draw(vec![shape.clone().tint(colour)]) else {
            return;
        };
        let sheet = quad(WHITE, [-3.9, -3.9, 3.9, 3.9]).tint(colour);
        let clipped = draw(vec![shape.tint([0; 4]), sheet.masks([0])]).unwrap();
        let area = drawn.iter().filter(|p| p[0] > 0).count();
        assert!(area > 500, "{area} pixels of a shape of {n} triangles");
        for at in (0..drawn.len()).filter(|&at| drawn[at] != clipped[at]) {
            let far = from_rim(at);
            assert!(
                far <= 1.0 / 16.0,
                "pixel {at}, {far} from the edge, by a mask of {n} triangles"
            );
        }
    }
}

/// An eye's white of 64 triangles, drawn, and an iris it clips.
fn eye_at(x: f32) -> Mesh2d {
    let iris = quad(WHITE, [-3.0, -1.0, 3.0, 1.0]).tint([20, 60, 200, 255]);
    Mesh2d::new([disc(64, [x, 0.0], 2.0), iris.masks([0])])
}
#[test]
fn a_mask_that_moves_clips_at_its_new_place_and_writes_itself_alone() {
    let mut bench = Bench::new(
        Sprites::without_atlas().mesh_masks(),
        vec![([0.0; 2], Look::Mesh(eye_at(-1.0)))],
    );
    let before = bench.draw("mask before", unseeded);
    #[cfg(debug_assertions)]
    {
        let same = bench.written(|b| b.show(0, Some(Look::Mesh(eye_at(-1.0)))));
        assert_eq!(same, 0);
        // 65 points are 11 units, the bounds one, and the grid its run's last units.
        let moved = bench.written(|b| b.show(0, Some(Look::Mesh(eye_at(1.0)))));
        assert!((13..=12 + 48).contains(&moved), "{moved} units");
    }
    bench.show(0, Some(Look::Mesh(eye_at(1.0))));
    let (Some(before), Some(after)) = (before, bench.draw("mask after", unseeded)) else {
        return;
    };
    // The iris is a band of the rows about the middle: blue inside the disc alone.
    let row = |pixels: &[[u8; 4]]| {
        let blue = |x: &u32| pixels[(SIDE / 2 * SIDE + x) as usize] == [20, 60, 200, 255];
        let found: Vec<_> = (0..SIDE).filter(blue).collect();
        (found[0], found[found.len() - 1], found.len())
    };
    assert_eq!(row(&before), (8, 39, 32), "a disc from -3 to 1");
    assert_eq!(row(&after), (24, 55, 32), "a disc from -1 to 3");
}

#[test]
fn masks_come_and_go_without_keeping_payloads() {
    let part = |rect, masks: &[u16]| quad(WHITE, rect).masks(masks);
    let small = [-1.0, -1.0, 1.0, 1.0];
    let shown = |parts: &[MeshPart]| Some(Look::Mesh(Mesh2d::new(parts)));
    let red = |masks| part(EYE, masks).tint([255, 0, 0, 255]);
    let hidden = |rect, masks| part(rect, masks).tint([0; 4]);
    let mut bench = Bench::new(
        Sprites::without_atlas()
            .mesh_masks()
            .meshes_with(MeshOptions {
                points: 32,
                triangles: 64,
            }),
        vec![([0.0; 2], shown(&[red(&[1]), hidden(small, &[])]).unwrap())],
    );
    let steps = [
        (vec![red(&[]), hidden(small, &[])], EYE),
        (vec![red(&[1]), hidden(small, &[])], small),
        // A mask of more triangles has another run, which the first part names.
        (vec![red(&[1]), disc(9, [0.0; 2], 9.0).tint([0; 4])], EYE),
        // The clipped part becomes the mask, and the mask what it clips.
        (vec![hidden(small, &[]), red(&[0])], small),
        (vec![hidden(small, &[]), red(&[0]), hidden(EYE, &[])], small),
        (vec![hidden(small, &[]), red(&[2]), hidden(EYE, &[])], EYE),
        // Past the budget the mesh is left out, and its payloads are given back.
        (vec![red(&[1]), disc(64, [0.0; 2], 9.0)], [0.0; 4]),
        (vec![hidden(small, &[]), red(&[2]), hidden(EYE, &[])], EYE),
        (vec![red(&[1]), disc(64, [0.0; 2], 9.0)], [0.0; 4]),
        (vec![hidden(small, &[]), red(&[2]), hidden(EYE, &[])], EYE),
    ];
    for (n, (parts, rect)) in steps.into_iter().enumerate() {
        bench.show(0, shown(&parts));
        let mut painter = Painter::new();
        painter.rect(rect, [255, 0, 0, 255], MeshBlend::Alpha);
        if let Some(pixels) = bench.draw("masks come and go", unseeded) {
            painter
                .check(&pixels)
                .unwrap_or_else(|e| panic!("step {n}: {e}"));
        }
    }
    bench.show(0, None);
    #[cfg(debug_assertions)]
    assert_eq!(bench.renderer.counters().payloads_live, 0);
}

/// Masks clip in the mesh's own plane, so a pixel grid and a layer's picture clip as
/// the plain camera and the atlas do.
#[test]
fn a_mask_of_a_layer_clips_on_a_pixel_grid() {
    for (filter, layer) in [(Filter::Nearest, 0), (Filter::Linear, 1)] {
        let sprites = Sprites::without_atlas().layers(Filter::Nearest, 1, [4; 2]);
        let sprites = sprites.layers(Filter::Linear, 2, [4; 2]).shapes().text();
        let region = Region::Layer {
            filter,
            layer,
            rect: [0, 0, 4, 4],
        };
        let square = [-1.5, -1.5, 1.5, 1.5];
        let mask = quad(region, square).tint([0; 4]);
        let sheet = quad(WHITE, [-3.0, -3.0, 3.0, 3.0]).tint([0, 200, 0, 255]);
        let mesh = Mesh2d::new([mask, sheet.masks([0])]).layer(4);
        let mut bench = Bench::new(
            sprites.pixel_art(grid()).mesh_masks(),
            vec![([0.3, -0.7], Look::Mesh(mesh))],
        );
        grid().attach(&mut bench.renderer, bench.view.id());
        let mut texels = [255; 64];
        // The right half of the picture is clear.
        for (at, texel) in texels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            texel[3] = if at % 4 < 2 { 255 } else { 0 };
        }
        write(&mut bench.renderer, filter, layer, [0, 0, 4, 4], &texels);
        let Some(pixels) = bench.draw("layer mask", unseeded) else {
            return;
        };
        let full = pixels.iter().filter(|p| p[1] == 200).count();
        let part = pixels
            .iter()
            .filter(|p| (1..200).contains(&p[1]) && p[0] == 0)
            .count();
        // Twelve columns of 24, and a linear picture fades over one texel's six.
        match filter {
            Filter::Nearest => assert_eq!((full, part), (12 * 24, 0)),
            _ => assert_eq!((full, part), (9 * 24, 6 * 24)),
        }
    }
}

#[test]
fn a_clipped_part_is_in_the_look_report() {
    let bench = Bench::new(
        Sprites::without_atlas().mesh_masks(),
        vec![([0.0; 2], Look::Mesh(eye_at(0.0)))],
    );
    let report = bench.renderer.report(&bench.sim, &bench.view, 1.0);
    let seen: Vec<_> = report.seen.iter().map(|s| describe(s).unwrap()).collect();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].kind, DrawnKind::MeshPart(MeshBlend::Alpha));
    assert_eq!(seen[1].colour, [20, 60, 200, 255]);
    // The rectangle of its own points, not of what its masks leave of it.
    let wide = seen[1].rect[2] - seen[1].rect[0];
    assert!((wide - 6.0 * UNIT).abs() < 1e-3, "{:?}", seen[1].rect);
}

/// A mesh without masks draws the same frame whether or not its producer has masks,
/// but for the shader, in one pass and with no texture more than a sprite's.
#[test]
fn a_mesh_without_masks_costs_nothing_for_them() {
    let frame = |sprites: Sprites, look: Look| {
        let mut bench = Bench::new(sprites, vec![([0.0; 2], look)]);
        let to = target(0, 1);
        let frame = bench.renderer.frame(&bench.sim, &bench.view, 1.0, to);
        let count = |of: fn(&Command) -> bool| frame.commands.iter().filter(|c| of(c)).count();
        let passes = count(|c| matches!(c, Command::BeginRenderPass(_)));
        let textures = count(|c| matches!(c, Command::CreateTexture(..)));
        ([passes, textures], written(&frame))
    };
    let mesh = |masks: &[u16]| {
        let white = disc(64, [0.0; 2], 2.0);
        Look::Mesh(Mesh2d::new([white, strip(3, 0.0).masks(masks)]))
    };
    let sprites = || Sprites::new(four());
    let ([passes, textures], _) = frame(sprites(), sprite([255; 4], 1.0, 0));
    assert_eq!(passes, 1);
    let without = frame(sprites().meshes(), mesh(&[]));
    assert_eq!(without.0, [passes, textures]);
    assert_eq!(without, frame(sprites().mesh_masks(), mesh(&[])));
    let with = frame(sprites().mesh_masks(), mesh(&[0]));
    assert_eq!(with.0, [passes, textures], "masks take no pass");
    assert!(with.1 > without.1, "a mask writes its grid");
}

fn masked(parts: impl Into<Vec<MeshPart>>) {
    Bench::new(
        Sprites::without_atlas().meshes().mesh_masks(),
        vec![([0.0; 2], Look::Mesh(Mesh2d::new(parts.into())))],
    );
}
fn square(masks: &[u16]) -> MeshPart {
    quad(WHITE, [-1.0, -1.0, 1.0, 1.0]).masks(masks)
}
#[test]
#[should_panic(expected = "part 0 of a mesh has masks, and its producer draws none")]
fn masks_without_mesh_masks_are_refused() {
    Bench::new(
        Sprites::without_atlas().meshes(),
        vec![(
            [0.0; 2],
            Look::Mesh(Mesh2d::new([square(&[1]), square(&[])])),
        )],
    );
}
#[test]
#[should_panic(expected = "part 1 of a mesh is its own mask")]
fn a_part_that_masks_itself_is_refused() {
    masked([square(&[]), square(&[0, 1])]);
}
#[test]
#[should_panic(expected = "has part 2 as a mask, past its 2 parts")]
fn a_mask_past_the_mesh_is_refused() {
    masked([square(&[]), square(&[2])]);
}
#[test]
#[should_panic(expected = "part 0 of a mesh has part 1 as a mask, which has masks of its own")]
fn a_chain_of_masks_is_refused() {
    masked([square(&[1]), square(&[2]), square(&[])]);
}
#[test]
#[should_panic(expected = "part 9 of a mesh has 9 masks, past its limit of 8")]
fn more_masks_than_a_part_may_have_are_refused() {
    let mut parts = vec![square(&[]); 9];
    parts.push(square(&[0, 1, 2, 3, 4, 5, 6, 7, 8]));
    masked(parts);
}
