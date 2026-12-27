use crate::{atlas::Atlas, *};
use exact_canonical_text::InterShaper;
use exact_gpu_device::*;
use exact_layout::{
    BidiLevel, FeatureSetId, FontId, FontStyle, Lang, Script, ShapeRequest, Shaper,
};
use exact_painted::{Clip, Drawing};
use exact_scene::{
    Paint, Role, TextColour,
    exgl::{ExglDocument, ExglGlyph, ExglLine, ExglRun},
};

fn boxed(paint: Paint) -> Drawing {
    Drawing {
        node: 7,
        rectangle: (10., 20., 100., 40.),
        paint: Some(paint),
        patterns: 0,
        text: None,
        glyphs: None,
        font: None,
        heading: None,
        colour: None,
        drawn_by_role: None,
        clip: Clip::Unclipped,
    }
}

fn filled() -> Paint {
    Paint {
        background_light: 0x11223344,
        background_dark: 0x55667788,
        ..Paint::default()
    }
}

/// Uniform borders of one colour.
fn bordered(width: f32) -> Paint {
    let colour = 0x000000ff;
    Paint {
        top: width,
        right: width,
        bottom: width,
        left: width,
        top_light: colour,
        right_light: colour,
        bottom_light: colour,
        left_light: colour,
        ..Paint::default()
    }
}

fn one(drawing: Drawing, scheme: Scheme) -> Quad {
    match lower(&[drawing], scheme, 2.).unwrap()[..] {
        [Item::Quad(quad)] => quad,
        ref items => panic!("not one box: {items:?}"),
    }
}

/// `text` on one line with its baseline 30 below the box's top, as the engine publishes it.
fn written(text: &str, style: &FontStyle) -> Drawing {
    let mut shaper = InterShaper::default();
    let font = shaper.fallback(text, style, Lang(0))[0].1;
    let run = shaper.shape(&ShapeRequest {
        paragraph: text,
        shared: None,
        target: 0..text.len(),
        context: 0..text.len(),
        font,
        features: FeatureSetId(0),
        level: BidiLevel(0),
        script: Script(0),
        lang: Lang(0),
    });
    let mut x = 0.;
    let glyphs = run.glyphs.iter().map(|glyph| {
        let at = x;
        x += glyph.advance;
        ExglGlyph {
            gid: glyph.id as u16,
            x: at + glyph.x_offset,
            y: 30. - glyph.y_offset,
            source_start: glyph.cluster,
            ..ExglGlyph::default()
        }
    });
    let run = ExglRun {
        face_index: font.0,
        size_bits: font.size().to_bits(),
        glyphs: glyphs.collect(),
        ..ExglRun::default()
    };
    Drawing {
        text: Some(text.into()),
        glyphs: Some(Box::new(ExglDocument {
            source_text: text.into(),
            lines: vec![ExglLine {
                runs: vec![run],
                ..ExglLine::default()
            }],
            ..ExglDocument::default()
        })),
        ..boxed(Paint::default())
    }
}

fn run(drawing: &mut Drawing) -> &mut ExglRun {
    &mut drawing.glyphs.as_mut().unwrap().lines[0].runs[0]
}

fn glyphs(drawing: Drawing, scheme: Scheme, scale: f32) -> Vec<Glyph> {
    let glyph = |item| match item {
        Item::Glyph(glyph) => glyph,
        Item::Quad(quad) => panic!("a box: {quad:?}"),
    };
    let items = lower(&[drawing], scheme, scale).unwrap();
    items.into_iter().map(glyph).collect()
}

#[test]
fn a_glyph_stands_on_a_quarter_pixel_across_and_a_whole_one_down() {
    let mut text = written("I", &FontStyle::default());
    run(&mut text).glyphs[0].x = 0.4;
    run(&mut text).glyphs[0].y = 30.3;
    let [glyph] = glyphs(text, Scheme::Light, 2.)[..] else {
        panic!("not one glyph")
    };
    // 20.8 across is nearest 20 and three quarters, and 100.6 down is nearest 101.
    assert_eq!((glyph.origin, glyph.key.quarter), ([20, 101], 3));
}

#[test]
fn a_text_is_in_its_own_colour_or_in_its_schemes() {
    let text = |scheme| glyphs(written("I", &FontStyle::default()), scheme, 1.)[0].colour;
    assert_eq!(text(Scheme::Light), [0, 0, 0, 255]);
    assert_eq!(text(Scheme::Dark), [255; 4]);
    let mut text = written("I", &FontStyle::default());
    text.colour = Some(TextColour::new(7, 0x112233ff, 0x445566ff));
    assert_eq!(
        glyphs(text.clone(), Scheme::Dark, 1.)[0].colour,
        [0x44, 0x55, 0x66, 0xff]
    );
    run(&mut text).color_rgba = 0x778899ff;
    assert_eq!(
        glyphs(text, Scheme::Dark, 1.)[0].colour,
        [0x77, 0x88, 0x99, 0xff]
    );
}

#[test]
fn a_box_is_in_device_pixels_and_in_its_schemes_colour() {
    let light = one(boxed(filled()), Scheme::Light);
    assert_eq!(light.outer.edges, [20., 40., 220., 120.]);
    assert_eq!(light.colour, [0x11, 0x22, 0x33, 0x44]);
    assert_eq!(
        one(boxed(filled()), Scheme::Dark).colour,
        [0x55, 0x66, 0x77, 0x88]
    );
}

#[test]
fn radii_that_overlap_are_reduced_together() {
    // CSS Backgrounds 3 §5.5: 60 and 20 on a side of 40 halve, and so does every radius.
    let paint = Paint {
        top_left_x: 10.,
        top_left_y: 60.,
        bottom_left_y: 20.,
        ..filled()
    };
    let corners = one(boxed(paint), Scheme::Light).outer.corners;
    assert_eq!(
        (corners.x, corners.y),
        ([10., 0., 0., 0.], [60., 0., 0., 20.])
    );
}

#[test]
fn a_borders_inner_radii_are_less_its_widths() {
    let paint = Paint {
        top_left_x: 9.,
        top_left_y: 3.,
        ..bordered(4.)
    };
    let hole = one(boxed(paint), Scheme::Light).hole;
    assert_eq!(hole.edges, [28., 48., 212., 112.]);
    assert_eq!((hole.corners.x[0], hole.corners.y[0]), (10., 0.));
}

#[test]
fn borders_wider_than_the_box_leave_no_hole() {
    let hole = one(boxed(bordered(30.)), Scheme::Light).hole;
    assert_eq!(hole.edges[3] - hole.edges[1], 0.);
}

#[test]
fn seeded_undrawn_parts_are_refused_by_name() {
    let refused = |change: &dyn Fn(&mut Drawing), part: &str| {
        let mut drawing = boxed(bordered(4.));
        change(&mut drawing);
        let why = lower(&[drawing], Scheme::Light, 1.).unwrap_err();
        assert!(
            why.starts_with("node 7: ") && why.contains(part) && why.contains("fix: "),
            "{why}"
        );
    };
    refused(&|d| d.text = Some("Hello".into()), "text");
    refused(&|d| d.patterns = 1, "dashed");
    refused(&|d| d.clip = Clip::Unspecified, "clip");
    refused(
        &|d| d.paint.as_mut().unwrap().left_light = 0xff0000ff,
        "differ in colour",
    );
    let control = exact_painted::RoleDrawing {
        role: Role::Checkbox,
        flags: 0,
    };
    refused(&|d| d.drawn_by_role = Some(control), "control");
    let style = |font: FontId, size| FontStyle {
        font,
        size,
        ..FontStyle::default()
    };
    for (font, part) in [
        (FontId::generic(0, true), "italics"),
        (FontId::generic(1, false), "serif"),
        (FontId::generic(2, false), "monospaced"),
        (FontId::custom_stack(8, false), "own font"),
    ] {
        refused(
            &|d| d.clone_from(&written("Hello", &style(font, 16.))),
            part,
        );
    }
    let upright = style(FontId(0), 16.);
    refused(&|d| d.clone_from(&written("a 字", &upright)), "'字'");
    refused(
        &|d| d.clone_from(&written("I", &style(FontId(0), 600.))),
        "taller",
    );
    let underlined = |d: &mut Drawing| {
        *d = written("Hello", &upright);
        run(d).decorations = 1;
    };
    refused(&underlined, "underlined");
}

struct Host {
    table: ResourceTable,
    renderer: Renderer,
}

impl Host {
    const VIEW: Handle<TextureView> = Handle::new(90, 1);

    fn new() -> Self {
        let mut table = ResourceTable::new(1, Capabilities::default());
        let size = Size {
            width: 64,
            height: 64,
        };
        let texture = Handle::new(90, 1);
        let target = TextureDesc {
            size,
            format: Format::Rgba8Unorm,
            usage: TextureUsage::RENDER_ATTACHMENT,
            samples: SampleCount::One,
            layers: 0,
        };
        let commands = vec![
            Command::CreateTexture(texture, target),
            Command::CreateTextureView(Self::VIEW, texture),
        ];
        table.commit(
            validate(
                &Frame {
                    commands,
                    bytes: vec![],
                },
                &table,
            )
            .unwrap(),
        );
        Self {
            table,
            renderer: Renderer::new(ShaderKey([0; 32]), Format::Rgba8Unorm, 1),
        }
    }

    /// Draws `count` boxes.
    fn boxes(&mut self, count: usize) -> Frame {
        self.draw(&vec![
            Item::Quad(one(boxed(filled()), Scheme::Light));
            count
        ])
    }

    /// Draws items in a frame the device layer accepts.
    fn draw(&mut self, items: &[Item]) -> Frame {
        let size = Size {
            width: 64,
            height: 64,
        };
        let frame = self
            .renderer
            .draw(Self::VIEW, size, [255; 3], items)
            .unwrap();
        self.table
            .commit(validate_native(&frame, &self.table, |_, _| Ok(())).unwrap());
        frame
    }
}

fn count(frame: &Frame, what: impl Fn(&Command) -> bool) -> usize {
    frame
        .commands
        .iter()
        .filter(|command| what(command))
        .count()
}

#[test]
fn a_later_frame_makes_nothing_and_draws_once() {
    for quads in [10, 1000] {
        let mut host = Host::new();
        host.boxes(quads);
        let frame = host.boxes(quads);
        // Two writes: the viewport and the quads.
        assert_eq!(
            count(&frame, |c| matches!(c, Command::WriteBuffer { .. })),
            2
        );
        assert_eq!(count(&frame, |c| matches!(c, Command::Draw(..))), 1);
        assert_eq!(frame.commands.len(), 8);
        assert_eq!(frame.bytes.len(), 16 + quads * 120);
    }
}

#[test]
fn a_growing_page_replaces_its_buffer_and_an_empty_one_only_clears() {
    let mut host = Host::new();
    let empty = host.boxes(0);
    assert_eq!(count(&empty, |c| matches!(c, Command::Draw(..))), 0);
    for quads in [1, 65, 64, 5000] {
        host.boxes(quads);
    }
}

fn uploads(frame: &Frame) -> usize {
    count(frame, |c| matches!(c, Command::WriteTexture(..)))
}

/// `text` in `style`, moved down by `offset` device pixels.
fn scrolled(text: &str, style: &FontStyle, offset: i32) -> Vec<Item> {
    let mut items = lower(&[written(text, style)], Scheme::Light, 2.).unwrap();
    for item in &mut items {
        if let Item::Glyph(glyph) = item {
            glyph.origin[1] += offset;
        }
    }
    items
}

#[test]
fn a_scroll_that_shows_no_new_glyph_draws_and_uploads_none() {
    let style = FontStyle::default();
    let mut host = Host::new();
    let first = host.draw(&scrolled("one two one two", &style, 0));
    let kept = host.renderer.atlas.places.len();
    assert!((5..=kept).contains(&uploads(&first)));
    let later = host.draw(&scrolled("one two one two", &style, -3));
    assert_eq!(
        (uploads(&later), host.renderer.atlas.places.len()),
        (0, kept)
    );
    // Only the new letter.
    let mut more = scrolled("one two one two", &style, -6);
    more.extend(scrolled("x", &style, -6));
    assert_eq!(uploads(&host.draw(&more)), 1);
}

#[test]
fn masks_on_the_atlas_never_overlap() {
    let mut atlas = Atlas::new(1024);
    for size in [11., 17., 34., 60.] {
        let style = FontStyle {
            size,
            ..FontStyle::default()
        };
        let items = scrolled(
            "The quick brown fox, jumps: (over) @ the lazy dog!",
            &style,
            0,
        );
        assert!(atlas.add(&items).is_some());
    }
    let mut taken = vec![false; 1024 * 1024];
    for place in atlas.places.values().flatten() {
        for y in place.at[1]..place.at[1] + place.size[1] {
            for x in place.at[0]..place.at[0] + place.size[0] {
                let texel = &mut taken[(y * 1024 + x) as usize];
                assert!(!std::mem::replace(texel, true), "{x}, {y} is held twice");
            }
        }
    }
}

#[test]
fn a_full_atlas_grows_and_keeps_the_frame() {
    let mut host = Host::new();
    let text = |size: usize| {
        let style = FontStyle {
            size: size as f32,
            ..FontStyle::default()
        };
        scrolled("ABCDEFGHIJKLMNOPQRSTUVWXYZ", &style, 0)
    };
    let mut sides = vec![];
    for size in 100..112 {
        let items = text(size);
        host.draw(&items);
        let held = |item: &Item| match item {
            Item::Glyph(glyph) => host.renderer.atlas.places.contains_key(&glyph.key),
            Item::Quad(_) => false,
        };
        assert!(items.iter().all(held));
        sides.push(host.renderer.atlas.side);
    }
    assert_eq!((sides[0], sides[11]), (1024, 4096));
}
