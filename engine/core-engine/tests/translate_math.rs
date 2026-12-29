#![cfg(exact_native)]
//! A `translate` with viewport units on the rows of a native host.

use exact_core_engine::{CoreEngine, HostInputs};
use exact_core_plan::StyleColumn;
use exact_engine_api::{Answered, Engine, Event, Question, StyledPlatform, Verdict, Viewport};
use exact_scene::{Acknowledgement, Metrics, Snapshot, Transform};

struct Text;
impl StyledPlatform for Text {
    fn measure(&self, _: &exact_scene::text::Measurement<'_>) -> Metrics {
        Metrics::new(40., 20., 15.)
    }
}

const APP: &str = r##"component App:
  state open = false
  state wide = false
  action toggle:
    open = !open
  action widen:
    wide = true
  view:
    column:
      button "Toggle" testId="toggle" press=toggle
      button "Widen" testId="widen" press=widen
      view testId="sheet" width=100 height=40 translate=(open ? "0 10px" : "0 min(50vh, 320px)") transition="translate 200ms"
      view testId="half" width=(wide ? 300 : 100) height=40 translate="calc(50% - 10vw) max(25%, 4px)" transition="translate 200ms"
"##;

const fn window(width: f32, height: f32) -> Viewport {
    Viewport {
        width,
        height,
        font: 16.,
    }
}

struct App {
    engine: CoreEngine,
    scene: Snapshot,
}

impl App {
    fn open(viewport: Viewport) -> Self {
        let host = HostInputs {
            column: StyleColumn::Ios,
            platform: Box::new(Text),
            viewport,
        };
        let mut engine = CoreEngine::new(contract::compile(APP).unwrap(), 1, host).unwrap();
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

    fn press(&mut self, name: &str) {
        let node = self.find(name);
        assert_eq!(self.engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(self.engine.run(), Verdict::Accepted);
        self.publish();
    }

    fn resize(&mut self, width: f32, height: f32) {
        let verdict = self.engine.resize(window(width, height));
        assert_eq!(verdict, Verdict::Accepted);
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

    /// The box's offset, and whether its host plays the change to it.
    fn offset(&mut self, name: &str) -> ([f32; 2], bool) {
        let node = self.find(name);
        let row = self.scene.row::<Transform>(node).unwrap().0;
        assert_eq!([row.tx_pct, row.ty_pct], [0., 0.]);
        ([row.tx, row.ty], row.translate_timing.curve != u32::MAX)
    }
}

#[test]
fn a_resize_moves_the_box_without_its_transition() {
    let mut app = App::open(window(400., 500.));
    assert_eq!(app.offset("sheet"), ([0., 250.], true));

    // The cap, then below it again.
    app.resize(400., 900.);
    assert_eq!(app.offset("sheet"), ([0., 320.], false));
    app.resize(400., 300.);
    assert_eq!(app.offset("sheet"), ([0., 150.], false));

    // The app's own change plays, also right after a resize.
    app.press("toggle");
    assert_eq!(app.offset("sheet"), ([0., 10.], true));
    app.press("toggle");
    assert_eq!(app.offset("sheet"), ([0., 150.], true));
}

#[test]
fn a_percentage_reads_the_size_of_the_box() {
    let mut app = App::open(window(400., 500.));
    assert_eq!(app.offset("half"), ([10., 10.], true));
    app.press("widen");
    assert_eq!(app.offset("half"), ([110., 10.], false));
    app.resize(200., 500.);
    assert_eq!(app.offset("half"), ([130., 10.], false));
}
