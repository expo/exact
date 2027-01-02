//! `pinch` and `pinchrelease` on a grid of the canvas, from the wire to the actions.

use super::*;
use exact_scene::NativeEvent::{Pinch as PINCH, PinchRelease as RELEASE};

const GRID: &str = r#"component App:
  state log = ""
  state fixed = false
  state covered = false
  action zooming(scale: number, x: number, y: number):
    log = `${log}${scale} at ${x},${y};`
  action settled(scale: number, x: number, y: number):
    log = `${log}end ${scale} at ${x},${y};`
  action fix:
    fixed = true
  action cover:
    covered = true
  view:
    main width=390 height="100%":
      text log testId="log"
      button "Fix" press=fix testId="fix"
      button "Cover" press=cover testId="cover"
      column inert=covered:
        column width=200 height=200 gesture=(fixed ? "" : "pinch(min-delta=0.05)") pinch=zooming pinchrelease=settled testId="grid"
"#;

struct App {
    session: Session,
    scene: wire::Mirror,
    grid: (u32, u32),
}

impl App {
    fn open() -> Self {
        Self::mount(GRID, "grid")
    }

    fn mount(source: &str, target: &str) -> Self {
        let plan = contract::compile(source).unwrap();
        let mut session = Session::boot(
            &plan.encode(),
            1,
            exact_engine_api::DEFAULT_VIEWPORT,
            SafeAreaInsets::default(),
            FixedMeasure,
        )
        .unwrap();
        let mut scene = wire::Mirror::default();
        scene.apply(&session.take_and_acknowledge_delta().unwrap());
        let mut app = Self {
            session,
            scene,
            grid: (0, 0),
        };
        app.grid = app.node(target);
        app
    }

    fn show(&mut self) {
        while let Some(delta) = self.session.take_and_acknowledge_delta() {
            self.scene.apply(&delta);
        }
    }

    fn node(&self, name: &str) -> (u32, u32) {
        let id = self.scene.by_test_id(name).unwrap();
        (id, self.scene.nodes[&id].generation)
    }

    /// The canvas names the element that the fingers went down on.
    fn hear(&mut self, kind: exact_scene::NativeEvent, value: &str) -> bool {
        let (id, generation) = self.grid;
        let revision = self.scene.revision;
        let sent =
            (self.session).native_event(revision, id, generation, kind as u32, value.into(), 1);
        self.show();
        sent
    }

    fn press(&mut self, name: &str) {
        let (id, generation) = self.node(name);
        assert!(self.session.press(self.scene.revision, id, generation, 1));
        self.show();
    }

    fn log(&self) -> String {
        let id = self.scene.by_test_id("log").unwrap();
        self.scene.texts_under(id).concat()
    }
}

#[test]
fn a_pinch_gives_its_scale_and_its_midpoint() {
    use exact_motion::gesture::{COMMIT_WIRE_PINCH, COMMIT_WIRE_PINCH_RELEASE};
    let gesture = [COMMIT_WIRE_PINCH, COMMIT_WIRE_PINCH_RELEASE];
    assert_eq!(gesture, [PINCH as u32, RELEASE as u32]);
    let mut app = App::open();
    assert!(app.hear(PINCH, "1.5,130,270.5"));
    assert!(app.hear(RELEASE, "0.5,131,271"));
    assert_eq!(app.log(), "1.5 at 130,270.5;end 0.5 at 131,271;");
    for value in [
        "", "1.5", "1.5,130", "0,1,1", "NaN,1,1", "1,inf,1", "1,1,1,1",
    ] {
        assert!(!app.hear(PINCH, value), "{value}");
    }
}

#[test]
fn a_pinch_ends_after_the_app_covers_the_grid_or_takes_its_gesture() {
    for control in ["fix", "cover"] {
        let mut app = App::open();
        assert!(app.hear(PINCH, "2,130,270"));
        app.press(control);
        assert!(app.hear(RELEASE, "1,130,270"), "{control}");
        assert_eq!(app.log(), "2 at 130,270;end 1 at 130,270;", "{control}");
    }
}

#[test]
fn winning_pan_resizes_the_sibling_until_cancel_or_release() {
    let mut app = App::mount(
        include_str!("../../../../apple/tool/tests/gestures/photo-pan/app.contract"),
        "photo",
    );
    let photo = app.grid.0;
    let sheet = app.node("sheet").0;
    let height = |app: &App, id| app.scene.nodes[&id].frame[3];
    let full = height(&app, photo);
    let mut gestures = exact_android::gestures::HybridGestureSession::new(8.);
    let (_, spec) = app
        .session
        .snapshot()
        .row::<exact_scene::Gesture>(photo)
        .unwrap();
    assert_ne!(gestures.register_dsl(photo.into(), &spec), 0);
    let mut time = 0.;
    for (phase, x, y, panel) in [
        (0, 100., 300., 0.),
        (1, 140., 300., 0.),
        (1, 200., 180., 0.),
        (2, 200., 180., 0.),
        (0, 100., 300., 0.),
        (1, 100., 260., 0.),
        (1, 100., 220., 40.),
        (1, 200., 180., 80.),
        (3, 200., 180., 0.),
        (0, 100., 300., 0.),
        (1, 100., 260., 0.),
        (1, 200., 180., 80.),
        (2, 200., 180., 240.),
    ] {
        time += 0.02;
        gestures.step_pointer(1, phase, x, y, time, 100., 100., &[photo.into()]);
        for commit in gestures.take_commits() {
            let wire = commit.wire_id();
            let value = commit.format_payload();
            assert!(
                app.session
                    .native_event(app.scene.revision, photo, app.grid.1, wire, value, 1),
                "{commit:?}"
            );
            app.show();
        }
        assert_eq!(height(&app, sheet), panel, "{time}");
        assert_eq!(height(&app, photo), full - panel, "{time}");
    }
}

#[test]
fn a_refused_frame_still_ends_the_preview() {
    use exact_android::flight::FlightState;
    let mut app = App::mount(
        include_str!("../../../../apple/tool/tests/gestures/photo-pan/app.contract"),
        "photo",
    );
    let (id, generation) = app.grid;
    let update = exact_motion::gesture::COMMIT_WIRE_PAN_UPDATE;
    assert_eq!(update, exact_scene::NativeEvent::PanUpdate as u32);
    assert!(app.session.native_event(
        app.scene.revision,
        id,
        generation,
        update,
        "0,-80,1,0".into(),
        1
    ));
    assert!(app.session.take_delta().is_some());
    let FlightState::InFlight {
        flight_seq,
        revision,
        generation: epoch,
        ..
    } = app.session.flight_state()
    else {
        panic!()
    };
    assert!(app.session.refuse_delta(flight_seq, revision, epoch));
    assert!(app
        .session
        .native_event(revision, id, generation, update, "0,-80,1,1".into(), 1));
    app.show();
    assert_eq!(app.scene.nodes[&app.node("sheet").0].frame[3], 0.);
}
