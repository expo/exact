use super::*;
use exact_game_render_core::Renderer;
use exact_gpu_device::Capabilities;

struct Inspect(ScreenHud);

impl Producer for Inspect {
    fn register(&mut self, r: &mut Registrar<'_>) {
        self.0.register(r);
        assert_eq!(
            self.0.atlas.rgba.capacity(),
            0,
            "HUD retained a second pixel buffer"
        );
        assert_eq!(self.0.atlas.size(), [64, 32]);
        assert_eq!(self.0.atlas.cells(), 8);
    }

    fn sync(&mut self, changes: &Changes<'_>, out: &mut Records<'_>) {
        self.0.sync(changes, out);
    }

    fn draw(&self, role: Role, pass: &mut Pass<'_>) {
        self.0.draw(role, pass);
    }

    fn report(&self, view: &ViewMath, out: &mut Reported<'_>) {
        self.0.report(view, out);
    }
}

#[test]
fn screen_hud_releases_the_pixel_allocation_at_registration() {
    let atlas = Atlas::new([64, 32], [4, 2], vec![123; 64 * 32 * 4]);
    let mut renderer = Renderer::for_post(Capabilities::default(), 1, 1);
    renderer.add(Inspect(Sprites::screen_hud().atlas(atlas)));
}

#[test]
fn an_atlas_refuses_a_layer_or_picture_by_name() {
    let atlas = Atlas::flat(64, 1, &[[255; 4]]);
    let layer = Region::Layer {
        filter: exact_game_render_core::Filter::Nearest,
        layer: 0,
        rect: [0, 0, 64, 64],
    };
    let picture = Region::Picture {
        picture: crate::Picture(1),
        frame: 0,
    };
    for region in [layer, picture] {
        let refused = std::panic::catch_unwind(|| atlas.region_rect(region)).unwrap_err();
        // A delivery build raises the code; other builds panic with the sentence.
        if let Some(data) = refused.downcast_ref::<crate::refusal::Refusal>() {
            assert_eq!(data.code, "E0852");
        } else {
            let message = refused
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| refused.downcast_ref::<String>().map(String::as_str))
                .unwrap_or_default();
            assert!(
                message.starts_with("a sprite shows a `Region::Layer` or `Region::Picture`,"),
                "{message}"
            );
        }
    }
}
