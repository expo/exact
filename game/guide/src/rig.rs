//! The guide's example of a mesh whose parts clip others (GUIDE.md, "Meshes and masks").

// guide:masks
use exact_game_2d::{Mesh2d, MeshPart, Region, Sprites};
use exact_game_core::math::Vec2;

pub fn rig_sprites() -> Sprites {
    Sprites::new(crate::guide_atlas()).mesh_masks()
}

/// A rectangle of one atlas cell; a rig runtime gives a drawable's arrays here.
fn drawable(cell: u16, centre: Vec2, half: Vec2) -> MeshPart {
    let corners = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
    let points = corners.map(|(x, y)| centre + Vec2::new(x * half.x, y * half.y));
    let uvs = corners.map(|(x, y)| Vec2::new(0.5 + x * 0.5, 0.5 - y * 0.5));
    MeshPart::new(Region::Cell(cell), points, uvs, [0, 1, 2, 0, 2, 3])
}

/// An eye that looks towards `gaze`. Parts 0 and 1 mask the iris together, and part 1
/// is not drawn. The shadow falls only where the white is not.
pub fn eye(gaze: Vec2) -> Mesh2d {
    let white = drawable(0, Vec2::ZERO, Vec2::new(0.5, 0.3));
    let corner = drawable(0, Vec2::new(0.5, 0.0), Vec2::new(0.2, 0.1)).tint([0; 4]);
    let iris = drawable(2, gaze, Vec2::splat(0.35)).masks([0, 1]);
    let shadow = drawable(3, Vec2::ZERO, Vec2::splat(0.6)).masks([0]);
    Mesh2d::new([white, corner, iris, shadow.inverted(true)]).layer(2)
}
// guide:masks:end

#[cfg(test)]
mod tests {
    use super::*;
    use exact_game_core::*;
    use exact_game_render_core::Renderer;
    use exact_gpu_device::Capabilities;

    struct Rig;
    impl Game for Rig {
        type Args = ();
        fn registration() -> Registration {
            Registration::new()
                .list(exact_game_2d::list())
                .list(exact_game_2d::mesh_list())
        }
        fn setup(world: &mut World, _: &()) {
            world.spawn((Transform::default(),));
        }
        fn tick(_: &mut World, _: &Input, _: &()) {}
        fn present(_: &Read, _: &mut Present, _: &Settings) {}
        fn view(read: &Read, view: &mut ViewTick) {
            view.camera(Camera::new(math::Pose::IDENTITY, Lens::orthographic(2.0)));
            read.query::<&Transform>().for_each_entity(|entity, _| {
                view.look(entity, eye(Vec2::new(0.3, 0.0)));
            });
        }
    }

    #[test]
    fn the_eye_draws_its_parts_in_order() {
        let mut sim = Sim::new::<Rig>((), 1, Identity::default()).unwrap();
        let size = Size {
            width: 64.0,
            height: 64.0,
        };
        let mut view = View::new(ViewId(0), size, 1.0);
        let mut renderer = Renderer::new(Capabilities::default(), 1, 1);
        renderer.add(rig_sprites());
        renderer.advance(&mut sim, &mut [&mut view], 0, &Settings::default());
        let report = renderer.report(&sim, &view, 1.0);
        let drawn: Vec<_> = report.seen.iter().map(|s| s.record.count).collect();
        assert_eq!(drawn, [Some(2), Some(0), Some(2), Some(2)]);
    }
}
