#![cfg(exact_native)]
//! A `translate` with viewport units on the rows of a native host.

use exact_core_engine::{CoreEngine, HostInputs};
use exact_core_plan::StyleColumn;
use exact_engine_api::{Answered, Engine, Event, Question, StyledPlatform, Verdict, Viewport};
use exact_kernel_style::style::Dimension;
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
  state share = 10
  action toggle:
    open = !open
  action widen:
    wide = true
  action raise:
    share = 20
  view:
    column:
      button "Toggle" testId="toggle" press=toggle
      button "Widen" testId="widen" press=widen
      button "Raise" testId="raise" press=raise
      view testId="sheet" width=100 height=40 translate=(open ? "0 10px" : "0 min(50vh, 320px)") transition="translate 200ms"
      view testId="half" width=(wide ? 300 : 100) height=40 translate="calc(50% - 10vw) max(25%, 4px)" transition="translate 200ms"
      view testId="share" width=(wide ? 200 : 100) height=40 translate=(wide ? "calc(100% - 100px)" : "50%") transition="translate 200ms"
      view testId="same" width=(wide ? 200 : 100) height=40 translate=(wide ? "calc(100% - 50px)" : "50px") transition="translate 200ms"
      view testId="computed" width=share height=40 translate=`0 ${share}vh`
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
        Self::boot(APP, viewport)
    }

    fn boot(source: &str, viewport: Viewport) -> Self {
        let host = HostInputs {
            column: StyleColumn::Ios,
            platform: Box::new(Text),
            viewport,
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

#[test]
fn a_new_calculation_plays_when_the_box_also_changes_size() {
    let mut app = App::open(window(400., 500.));
    app.press("widen");
    // The new calculation gives 0 px, the raw pixels of `50%`, for the old width.
    assert_eq!(app.offset("share"), ([100., 0.], true));
    // The new calculation gives the old 50 px for the old width.
    assert_eq!(app.offset("same"), ([150., 0.], true));
}

#[test]
fn a_computed_viewport_length_leaves_translate_unset() {
    let mut app = App::open(window(400., 500.));
    let node = app.find("computed");
    app.press("raise");
    assert!(app.scene.row::<Transform>(node).is_none());
    assert_eq!(app.scene.item(node).unwrap().node.width, 20.);
}

#[test]
fn a_changing_viewport_length_is_not_kept() {
    // No other test has viewport lengths this long.
    let app = APP.replace("share = 20", "share = share + 1");
    let app = app.replace("share = 10\n", "share = 90001\n");
    let mut app = App::boot(&app, window(400., 500.));
    for _ in 0..1000 {
        app.press("raise");
    }
    let table = (1..).map_while(exact_core_link::math_dimension);
    let kept = table.filter(|length| matches!(length, Dimension::Viewport(_, n) if *n > 90000.));
    assert_eq!(kept.count(), 0);
}

#[cfg(debug_assertions)]
#[test]
fn a_resize_compares_each_moved_box_a_fixed_number_of_times() {
    let compared = |boxes: usize| {
        // The row changes its size too, so the core has an edit of it between two moved boxes.
        let source = format!(
            r#"component App:
  view:
    column:
      for i in range({boxes}) key=i:
        view testId=`row-${{i}}` width="50%" height=10 translate="0 1vh":
          view width=10 height=10 translate="0 10vh"
"#
        );
        let mut app = App::boot(&source, window(400., 500.));
        let before = app.engine.table_work().unwrap().keys_compared;
        app.resize(300., 900.);
        assert_eq!(app.offset(&format!("row-{}", boxes - 1)).0, [0., 9.]);
        let last = app.find(&format!("row-{}", boxes - 1));
        let inner = app.scene.item(last).unwrap().children[0];
        assert_eq!(app.scene.row::<Transform>(inner).unwrap().0.ty, 90.);
        app.engine.table_work().unwrap().keys_compared - before
    };
    let (few, many) = (compared(200), compared(400));
    assert!(few >= 400, "{few} comparisons are not those of the merge");
    assert!(many <= 2 * few, "{few} comparisons became {many}");
}
