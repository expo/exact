//! Games on a Vulkan device, as a window drives them. ChronoBounce draws its text as an overlay. The
//! starter that `game new` copies rests until something moves its marker.
#![cfg(target_os = "linux")]
use exact_game_bake::{bake_spec, BakeSpec, RenderShaderDecl, RendererKind, TargetKind};
use exact_game_host::ViewFacts;
use exact_game_web::WebGame;
use exact_gpu_surface::{Input, Key, Phase, Pointer};
use exact_linux_surface::ffi::Row;
use exact_linux_surface::{games::Game, Again, Canvas};
use std::sync::Arc;

const PERIOD: u64 = 16_666_667;
const SIZE: [u32; 2] = [320, 200];

const VIEW: ViewFacts = ViewFacts {
    points: [320.0, 200.0],
    scale: 1.0,
    safe: [0.0; 4],
};

fn overlay_shaders(_: exact_gpu_device::Capabilities) -> Vec<RenderShaderDecl> {
    use chronobounce::{blur_selection, glyph_selection, painter_layout, painter_selection};
    use exact_gpu_painter::{BLUR_WGSL, GLYPH_WGSL, PAINTER_WGSL};
    let layout = || vec![vec![painter_layout()]];
    [
        (painter_selection(), PAINTER_WGSL, layout()),
        (glyph_selection(), GLYPH_WGSL, layout()),
        (blur_selection(), BLUR_WGSL, vec![vec![]]),
    ]
    .map(|(selection, wgsl, layouts)| RenderShaderDecl {
        name: selection.name,
        words: selection.words,
        wgsl: wgsl.into(),
        layouts,
    })
    .into()
}

fn canvas(game: Game, spec: BakeSpec) -> Canvas {
    let shaders = bake_spec(&spec, TargetKind::Vulkan).unwrap().bundle;
    // SAFETY: They were just baked.
    let rows = Vec::leak(vec![unsafe {
        Row::game("arena", game, Vec::leak(shaders))
    }]);
    Canvas::open(rows, "arena", Arc::new(|| ())).unwrap()
}

fn starter() -> Canvas {
    use exact_game_starter_2d::{hosted_world, hosted_world_for, TheGame};
    let game = Game {
        hosted: hosted_world,
        hosted_with_assets: None,
        assets: None,
    };
    canvas(
        game,
        BakeSpec {
            name: "starter",
            renderer: RendererKind::Standard,
            producers: <TheGame as WebGame>::producers,
            make_world: |caps, eager| hosted_world_for(None, caps, eager),
            view: VIEW,
            frames: 4,
            period_ns: PERIOD,
            probes: &[],
            compute_shaders: None,
            render_shaders: None,
        },
    )
}

fn arena() -> Canvas {
    use chronobounce::{hosted_with_bundle_for, hosted_world, hosted_world_with_assets, Args};
    let game = Game {
        hosted: hosted_world,
        hosted_with_assets: Some(hosted_world_with_assets),
        assets: None,
    };
    canvas(
        game,
        BakeSpec {
            name: "chronobounce",
            renderer: RendererKind::Standard,
            producers: chronobounce::producers,
            make_world: |caps, eager| hosted_with_bundle_for(Args::default(), None, caps, eager),
            view: VIEW,
            frames: 4,
            period_ns: PERIOD,
            probes: &[],
            compute_shaders: None,
            render_shaders: Some(overlay_shaders),
        },
    )
}

/// A canvas and the time on its window's clock.
struct Window {
    canvas: Canvas,
    at: u64,
    picture: Vec<u8>,
}
impl Window {
    fn new(mut canvas: Canvas) -> Self {
        // A window says so of each canvas before it asks for a frame.
        canvas.show(true).unwrap();
        Self {
            canvas,
            at: 0,
            picture: Vec::new(),
        }
    }
    fn frame(&mut self) -> Again {
        self.at += PERIOD;
        // A window knows no period before its first picture.
        let period = if self.canvas.copies == 0 { 0 } else { PERIOD };
        let (picture, again) = self.canvas.frame(SIZE, 1.0, self.at, period).unwrap();
        if let Some(picture) = picture {
            self.picture = picture.to_vec();
        }
        again
    }
    /// Draws until the game rests and answers how many pictures that took.
    fn rest(&mut self) -> u64 {
        let before = self.canvas.copies;
        for _ in 0..240 {
            if self.frame() == Again::Rest {
                return self.canvas.copies - before;
            }
        }
        panic!("the game does not rest");
    }
    fn record(&mut self) -> String {
        self.canvas.take_record().unwrap()
    }
    /// Where the marker of the starter is: the mean column of its orange pixels.
    fn marker(&self) -> f32 {
        let pixels = self.picture.as_chunks::<4>().0.iter().enumerate();
        let orange = pixels.filter(|(_, p)| p[0] > 230 && (80..140).contains(&p[1]) && p[2] < 100);
        let columns: Vec<_> = orange.map(|(i, _)| i % SIZE[0] as usize).collect();
        assert!(columns.len() > 20, "{} orange pixels", columns.len());
        columns.iter().sum::<usize>() as f32 / columns.len() as f32
    }
}

#[test]
#[ignore = "requires SPIRV-Tools 2025.1 and a Vulkan device"]
fn a_game_draws_hears_its_page_and_answers() {
    let mut window = Window::new(starter());
    window.rest();
    assert_eq!(window.record(), r#"{"at":0}"#);
    let centre = window.marker();

    window.canvas.post(window.at, "right").unwrap();
    assert!(window.rest() > 0);
    assert_eq!(window.record(), r#"{"at":4}"#);
    assert!(window.marker() > centre);

    // A game at rest draws nothing, and one word that it does not know does not end it.
    assert_eq!(window.rest(), 0);
    window.canvas.post(window.at, "up").unwrap();
    window.canvas.post(window.at, "left").unwrap();
    window.rest();
    assert_eq!(window.record(), r#"{"at":0}"#);
    assert_eq!(window.marker(), centre);
}

#[test]
#[ignore = "requires SPIRV-Tools 2025.1 and a Vulkan device"]
fn a_held_key_goes_on_until_the_focus_leaves() {
    let mut window = Window::new(starter());
    window.rest();
    let key = |window: &mut Window, down| {
        let key = Input::Key(Key::new("ArrowRight", down));
        window.canvas.input(window.at, key).unwrap();
    };
    key(&mut window, true);
    for _ in 0..10 {
        // The window repeats the press of a key that stays down.
        key(&mut window, true);
        assert_ne!(window.frame(), Again::Rest);
    }
    window.canvas.input(window.at, Input::Focus(false)).unwrap();
    window.rest();
    let at = window.record();
    window.canvas.input(window.at, Input::Focus(true)).unwrap();
    key(&mut window, false);
    window.rest();
    assert!(window.canvas.take_record().is_none_or(|now| now == at));
    key(&mut window, true);
    key(&mut window, false);
    window.rest();
    assert_ne!(window.record(), at);
}

#[test]
#[ignore = "requires SPIRV-Tools 2025.1 and a Vulkan device"]
fn a_hidden_game_stands_still() {
    let mut window = Window::new(starter());
    window.rest();
    let key = Input::Key(Key::new("ArrowRight", true));
    window.canvas.input(window.at, key).unwrap();
    window.frame();
    window.frame();
    window.canvas.show(false).unwrap();
    let pictures = window.canvas.copies;
    for _ in 0..10 {
        window.frame();
    }
    assert_eq!(window.canvas.copies, pictures);
    window.canvas.show(true).unwrap();
    window.rest();
    let shown = window.record();
    let at: i32 = shown[6..shown.len() - 1].parse().unwrap();
    assert!((4..=16).contains(&at), "the hidden game went on to {at}");
}

#[test]
#[ignore = "requires SPIRV-Tools 2025.1 and a Vulkan device"]
fn an_overlay_with_text_is_whole_in_the_picture() {
    let mut window = Window::new(arena());
    for _ in 0..8 {
        window.frame();
    }
    let record = window.record();
    assert!(record.contains(r#""shotsLeft":5"#), "{record}");
    let first = window.picture.clone();
    let bright = first
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 200 && p[1] > 200);
    assert!(bright.count() > 50);

    window.canvas.post(window.at, "aim_right").unwrap();
    window.canvas.post(window.at, "fire").unwrap();
    for _ in 0..4 {
        window.frame();
    }
    let record = window.record();
    assert!(record.contains(r#""shotsLeft":4"#), "{record}");
    assert_ne!(window.picture, first);
    let press = Pointer::new(Phase::Down, [20.0, 20.0]);
    window
        .canvas
        .input(window.at, Input::Pointer(press))
        .unwrap();
    window.frame();
}
