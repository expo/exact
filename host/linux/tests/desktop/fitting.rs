//! Lines and fields in a GTK window whose text layout measured with the window's own fonts.
use super::*;
use gtk4::{cairo, gdk};

/// A window that shows the first frame of these elements in an 800 by 400 column.
struct Shown {
    state: WindowState,
    controls: HashMap<String, (Target, crate::Rect)>,
}

impl Shown {
    fn open(elements: &str) -> Self {
        let mut state = super::semantics::button_window(mpsc::channel().0);
        state.window.set_default_size(800, 400);
        let context = state.window.pango_context();
        let [row, edges] = text::theme_row(false);
        let font = text::Font {
            row,
            edges,
            round: context.is_round_glyph_positions(),
            theme: context.font_description(),
        };
        let source = format!(
            "component App:\n  state note = \"jgÅ|\"\n  view:\n    column align-items=\"start\" background-color=\"#ffffff\":\n{elements}"
        );
        let plan = contract::compile(&source).unwrap();
        let start = work::<false, _, _>(plan, false, HashMap::new(), |_| {
            Ok((api::Images::default(), (), ()))
        });
        let actions = [Action::Size(800, 400), Action::End];
        let frames = worker_frames(Options::default(), actions, |channels| {
            start(font, channels)
        });
        let mut controls = HashMap::new();
        for frame in frames.unwrap() {
            for c in &frame.controls {
                if let Some(id) = &c.meta.test_id {
                    controls.insert(id.clone(), (c.target, c.rect));
                }
            }
            state.present(frame).unwrap();
        }
        state.window.present();
        composition::wait_for_editor_frame(&state.window);
        Self { state, controls }
    }

    fn widget(&self, id: &str) -> Widget {
        self.state.widgets[&self.controls[id].0].widget.clone()
    }

    /// The darkness of `width` by `height` pixels from the corner of an element.
    fn ink(&self, id: &str, width: usize, height: usize) -> Vec<u8> {
        let origin = gtk4::graphene::Point::new(0., 0.);
        let at = self.widget(id).compute_point(&self.state.fixed, &origin);
        let at = at.unwrap();
        let shot = gtk4::Snapshot::new();
        let paint = gtk4::WidgetPaintable::new(Some(&self.state.fixed));
        gdk::prelude::PaintableExt::snapshot(&paint, &shot, 800., 400.);
        let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, 800, 400).unwrap();
        shot.to_node()
            .unwrap()
            .draw(&cairo::Context::new(&image).unwrap());
        let stride = image.stride() as usize;
        let data = image.data().unwrap();
        let (x, y) = (at.x() as usize, at.y() as usize);
        let rows = (y..y + height).map(|row| &data[row * stride + 4 * x..][..4 * width]);
        rows.flat_map(|row| {
            row.chunks(4)
                .map(|p| if p[3] == 0 { 0 } else { 255 - p[1] })
        })
        .collect()
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.state.window.destroy();
    }
}

const LINE: &str = "Wednesday 25 December";

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_only_an_authored_ellipsis_takes_the_end_of_a_long_line() {
    let line = |id: &str, styles: &str| {
        format!("      text \"{LINE}\" testId=\"{id}\" font-size=20 color=\"#000000\" white-space=\"nowrap\" {styles}\n")
    };
    let own = Shown::open(&line("whole", "")).controls["whole"].1.w;
    let near = f64::from(own) - 1. / 64.;
    let cut = "width=100 overflow=\"hidden\"";
    let half = "margin-left=0.5 overflow=\"hidden\" text-overflow=\"ellipsis\"";
    let shown = Shown::open(
        &[
            line("whole", ""),
            line("past", "width=100"),
            line("centred", "width=100 text-align=\"center\""),
            line("cut", cut),
            line("clip", &format!("{cut} text-overflow=\"clip\"")),
            line("dots", &format!("{cut} text-overflow=\"ellipsis\"")),
            line("near", &format!("{half} width={near}")),
            line("free", &format!("{half} width={}", own + 40)),
        ]
        .concat(),
    );
    // Halfway through a pixel, the edges of the box are a pixel nearer than the line is long.
    assert_eq!(shown.controls["near"].1.w, own - 1);
    let wide = own as usize + 20;
    let height = shown.controls["whole"].1.h as usize;
    let ink = |id| shown.ink(id, wide, height);
    let whole = ink("whole");
    assert!(whole.iter().any(|&dark| dark > 200));
    for id in ["past", "centred"] {
        assert!(ink(id) == whole, "{id}");
    }
    let clipped: Vec<_> = (whole.iter().enumerate())
        .map(|(at, &dark)| if at % wide < 100 { dark } else { 0 })
        .collect();
    for id in ["cut", "clip"] {
        assert!(ink(id) == clipped, "{id}");
    }
    let dots = ink("dots");
    assert!(dots != clipped);
    assert!((0..dots.len()).all(|at| at % wide < 100 || dots[at] == 0));
    let line = |id| shown.ink(id, own as usize, height);
    assert!(line("near") == line("free"));
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_a_large_field_holds_its_line_and_the_border_of_the_theme() {
    let field = |size: u32| {
        format!("      input aria-label=\"Note\" bind=note testId=\"field{size}\" font-size={size} font-family=\"serif\" font-weight=700 width=200\n")
    };
    let shown = Shown::open(&[field(12), field(32), field(48)].concat());
    for size in [12, 32, 48] {
        let id = format!("field{size}");
        let entry = shown.widget(&id).downcast::<Entry>().unwrap();
        let text = entry.delegate().and_downcast::<gtk4::Text>().unwrap();
        let line = entry.create_pango_layout(Some("jgÅ|")).pixel_size().1;
        // GTK gives a widget more than its request when it needs more.
        let bounds = entry.compute_bounds(&shown.state.fixed).unwrap();
        assert_eq!(bounds.height(), shown.controls[&id].1.h as f32, "{id}");
        assert!(text.height() >= line, "{id}: {} of {line}", text.height());
    }
}
