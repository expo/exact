#![cfg(exact_background_layers)]
//! The rows a native host gets for a `background-image` with radial gradients or several layers.

use exact_core_engine::{CoreEngine, HostInputs};
use exact_core_plan::StyleColumn;
use exact_engine_api::{Answered, Engine, Event, Question, StyledPlatform, Verdict, Viewport};
use exact_scene::{Acknowledgement, GradientStop, LinearGradient, Metrics, Snapshot};

struct Text;
impl StyledPlatform for Text {
    fn measure(&self, _: &exact_scene::text::Measurement<'_>) -> Metrics {
        Metrics::new(40., 20., 15.)
    }
}

const APP: &str = r##"component App:
  state step = 0
  action next:
    step = step + 1
  view:
    column:
      button "Next" testId="next" press=next
      view testId="panel" width=(step == 0 ? 120 : 200) height=(step == 0 ? 80 : 100) background-image=(step < 2 ? "linear-gradient(45deg, red, blue), radial-gradient(circle at 25% 50%, lime, blue), radial-gradient(circle, white, light-dark(red, black) 70%)" : step == 2 ? "linear-gradient(90deg, red, blue)" : "none")
      view testId="flat" width=40 height=20 background-image="radial-gradient(0px 10px, red, blue)"
"##;

/// The start and end, in points, of a layer in a box.
fn points([x, y, u, v]: [f32; 4], [w, h]: [f32; 2]) -> [f32; 4] {
    [x * w, y * h, u * w, v * h]
}

fn near(got: [f32; 4], want: [f32; 4]) {
    assert!(
        got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-3),
        "{got:?} instead of {want:?}"
    );
}

/// An app and the scene of its last revision.
struct App {
    engine: CoreEngine,
    scene: Snapshot,
}

impl App {
    fn open(source: &str) -> Self {
        let host = HostInputs {
            column: StyleColumn::Ios,
            platform: Box::new(Text),
            viewport: Viewport {
                width: 390.,
                height: 844.,
                font: 16.,
            },
        };
        let mut engine = CoreEngine::new(contract::compile(source).unwrap(), 1, host).unwrap();
        engine.open("/").unwrap();
        let scene = Snapshot::default();
        let mut app = Self { engine, scene };
        app.publish();
        app
    }

    fn publish(&mut self) {
        let revision = self.engine.take_revision().unwrap().unwrap();
        self.scene.apply(&revision).unwrap();
        assert_eq!(
            self.engine.acknowledge(Acknowledgement {
                session: revision.header.session,
                generation: revision.header.generation,
                revision: revision.header.revision,
            }),
            Verdict::Accepted
        );
    }

    fn next(&mut self) {
        let node = self.find("next");
        assert_eq!(self.engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(self.engine.run(), Verdict::Accepted);
        self.publish();
    }

    fn find(&mut self, name: &str) -> u32 {
        match self.engine.sync(Question::Find {
            test_id: name.into(),
        }) {
            Ok(Answered::Node(Some(id))) => id,
            _ => panic!("missing {name}"),
        }
    }

    fn row(&mut self, name: &str) -> Option<LinearGradient> {
        let node = self.find(name);
        self.scene.row::<LinearGradient>(node).map(|row| row.0)
    }
}

#[test]
fn a_border_moves_every_layer_to_the_padding_box() {
    // `inner` has the size of the padding box of `framed`.
    let mut app = App::open(
        r##"component App:
  state wide = false
  action next:
    wide = true
  view:
    column:
      button "Next" testId="next" press=next
      view testId="framed" box-sizing="border-box" width=(wide ? 260 : 180) height=(wide ? 140 : 120) border-style="solid" border-color="black" border-width="10px 20px 30px 40px" background-image="linear-gradient(45deg, red, blue), linear-gradient(to top left, red, blue), radial-gradient(circle at 25% 10px, lime, blue)"
      view testId="inner" width=(wide ? 200 : 120) height=(wide ? 100 : 80) background-image="linear-gradient(45deg, red, blue), linear-gradient(to top left, red, blue), radial-gradient(circle at 25% 10px, lime, blue)"
"##,
    );
    for outer @ [w, h] in [[180., 120.], [260., 140.]] {
        let inner = [w - 60., h - 40.];
        let [framed, plain] = ["framed", "inner"].map(|name| app.row(name).unwrap());
        let ends = |row: LinearGradient| {
            let above = row.above.map(|l| [l.start_x, l.start_y, l.end_x, l.end_y]);
            let bottom = [row.start_x, row.start_y, row.end_x, row.end_y];
            [bottom, above[0], above[1]]
        };
        for (framed, plain) in ends(framed).into_iter().zip(ends(plain)) {
            let [x, y, u, v] = points(plain, inner);
            near(points(framed, outer), [x + 40., y + 10., u + 40., v + 10.]);
        }
        if w == 180. {
            app.next();
        }
    }
}

#[test]
fn a_resize_moves_every_layer_and_one_linear_gradient_drops_them() {
    let mut app = App::open(APP);
    // An ellipse without a width paints its last colour across the box.
    let row = app.row("flat").unwrap();
    assert_eq!((row.radial, row.above_count), (1, 0));
    near(
        points([row.start_x, row.start_y, row.end_x, row.end_y], [40., 20.]),
        [20., 10., 20.001, 10.001],
    );

    for size @ [w, h] in [[120., 80.], [200., 100.]] {
        let row = app.row("panel").unwrap();
        // The last declared layer is at the bottom, and the first one paints last.
        assert_eq!((row.radial, row.above_count), (0b011, 2));
        let far = f32::hypot(w / 2., h / 2.);
        near(
            points([row.start_x, row.start_y, row.end_x, row.end_y], size),
            [w / 2., h / 2., w / 2. + far, h / 2. + far],
        );
        assert_eq!(row.light.stops[1], GradientStop::new(0.7, 0xff0000ff));
        assert_eq!(row.dark.stops[1], GradientStop::new(0.7, 0x000000ff));
        let [middle, top, unused] = row.above;
        let far = f32::hypot(w * 0.75, h / 2.);
        near(
            points(
                [middle.start_x, middle.start_y, middle.end_x, middle.end_y],
                size,
            ),
            [w / 4., h / 2., w / 4. + far, h / 2. + far],
        );
        assert_eq!(middle.light.stops[0].rgba, 0x00ff00ff);
        // Both ends are as far from the centre along each axis as `45deg` asks.
        let reach = (w + h) / 4.;
        near(
            points([top.start_x, top.start_y, top.end_x, top.end_y], size),
            [
                w / 2. - reach,
                h / 2. + reach,
                w / 2. + reach,
                h / 2. - reach,
            ],
        );
        assert_eq!(top.light.stops[0].rgba, 0xff0000ff);
        assert_eq!(unused.light.count, 0);
        app.next();
    }
    let row = app.row("panel").unwrap();
    assert_eq!((row.radial, row.above_count), (0, 0));
    near(
        [row.start_x, row.start_y, row.end_x, row.end_y],
        [0., 0.5, 1., 0.5],
    );
    app.next();
    assert!(app.row("panel").is_none());
}
