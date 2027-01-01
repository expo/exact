//! The tickets of `motion("id", then=action)` on their way to the canvas and back.
#![cfg(all(exact_native, exact_android_canvas, exact_motion_results))]

mod wire;

use exact_android::{FixedMeasure, Session};
use exact_engine_api::{SafeAreaInsets, Viewport};
use wire::Mirror;

const DECK: &str = r#"component App
  state log = ""
  state graded = false
  action advance(how: string)
    log = `${log}${how}, `
  action grade
    graded = true
    motion("card", then=advance("graded"))
  action undo
    graded = false
  action tick
    log = `${log}tick, `
  view
    column
      button "Grade" testId="grade" press=grade
      button "Undo" testId="undo" press=undo
      button "Tick" testId="tick" press=tick
      text log testId="log"
      box id="card" testId="card" height=40 STYLE
"#;

struct App {
    session: Session,
    scene: Mirror,
}

impl App {
    fn open(style: &str) -> Self {
        Self::open_source(&DECK.replace("STYLE", style))
    }

    fn open_source(source: &str) -> Self {
        let plan = contract::compile(source).unwrap();
        exact_core_link::emit(&plan).unwrap();
        let viewport = Viewport {
            width: 412.,
            height: 915.,
            font: 16.,
        };
        let insets = SafeAreaInsets::default();
        let mut app = Self {
            session: Session::boot(&plan.encode(), 1, viewport, insets, FixedMeasure).unwrap(),
            scene: Mirror::default(),
        };
        app.show();
        app
    }

    fn press(&mut self, id: &str) {
        let node = self.scene.by_test_id(id).unwrap();
        let generation = self.scene.nodes[&node].generation;
        assert!(self
            .session
            .press(self.scene.revision, node, generation, 10));
    }

    /// Shows every scene that waits, and returns the tickets that came with them.
    fn show(&mut self) -> Vec<(u32, u32)> {
        let mut tickets = Vec::new();
        while let Some(delta) = self.session.take_and_acknowledge_delta() {
            tickets.extend(self.scene.apply(&delta).awaited);
        }
        tickets
    }

    /// The canvas answers for a motion that ended while it showed `revision`.
    fn answer(&mut self, ticket: u32, outcome: &str, revision: u64) -> bool {
        const MOTION_END: u32 = exact_scene::NativeEvent::RevealEnd as u32;
        let root = self.scene.by_test_id("grade").unwrap();
        let generation = self.scene.nodes[&root].generation;
        let answer = format!("{ticket} {outcome}");
        self.session
            .native_event(revision, root, generation, MOTION_END, answer, 20)
    }

    fn log(&mut self) -> &str {
        assert!(self.show().is_empty());
        let log = self.scene.by_test_id("log").unwrap();
        &self.scene.nodes[&log].text
    }
}

const FADE: &str = r#"opacity=(graded ? 0 : 1) transition="opacity 200ms""#;
const SLIDE: &str = r#"translate=(graded ? "240px 0px" : "0px 0px") transition="translate 200ms""#;

#[test]
fn the_scene_that_starts_a_motion_carries_its_ticket_and_one_answer_runs_the_action() {
    for style in [
        FADE,
        SLIDE,
        r#"margin-left=(graded ? 80 : 0) -exact-layout-transition="200ms ease""#,
    ] {
        if style.contains("layout-transition") && !cfg!(exact_layout_motion) {
            continue;
        }
        let mut app = App::open(style);
        let card = app.scene.by_test_id("card").unwrap();
        app.press("grade");
        let [(ticket, node)] = app.show()[..] else {
            panic!("one ticket for {style}");
        };
        assert_eq!(node, card);
        app.press("tick");
        assert!(app.show().is_empty());
        let shown = app.scene.revision;
        assert!(app.answer(ticket, "finished", shown));
        assert_eq!(app.log(), "tick, graded, ");
        assert!(!app.answer(ticket, "finished", shown));
        assert_eq!(app.log(), "tick, graded, ");
    }
}

#[test]
fn an_action_that_changes_nothing_has_a_ticket_without_an_element() {
    let mut app = App::open(FADE);
    app.press("grade");
    app.show();
    app.press("grade");
    let [(ticket, 0)] = app.show()[..] else {
        panic!("a ticket for no element");
    };
    let shown = app.scene.revision;
    assert!(app.answer(ticket, "finished", shown));
    assert_eq!(app.log(), "graded, ");
}

#[test]
fn a_motion_that_an_undo_turned_around_never_runs_its_action() {
    for style in [FADE, SLIDE] {
        for (outcome, before) in [("cancelled", false), ("finished", true)] {
            let mut app = App::open(style);
            app.press("grade");
            let ticket = app.show()[0].0;
            let graded = app.scene.revision;
            app.press("undo");
            app.show();
            assert!(app.scene.revision > graded);
            // The motion can end just before the canvas shows the undo, and answer after it.
            let revision = if before { graded } else { app.scene.revision };
            assert!(!app.answer(ticket, outcome, revision), "{outcome} {style}");
            assert_eq!(app.log(), "");
        }
    }
}

/// The canvas drops the players with the scene that it cannot read.
#[test]
fn a_refused_scene_takes_its_ticket_with_it() {
    let mut app = App::open(FADE);
    app.press("grade");
    let refused = app.session.take_delta().unwrap().to_vec();
    assert!(app.session.rollback_failed_take());
    let mut unread = Mirror::default();
    std::mem::swap(&mut unread, &mut app.scene);
    let ticket = unread.apply(&refused).awaited[0].0;
    assert!(app.show().is_empty());
    let shown = app.scene.revision;
    assert!(!app.answer(ticket, "finished", shown));
    assert_eq!(app.log(), "");
}

#[test]
fn a_ticket_without_a_revision_reaches_the_recovered_canvas_once() {
    let mut app = App::open(FADE);
    app.press("grade");
    app.show();
    app.press("grade");
    let refused = app.session.take_delta().unwrap().to_vec();
    let tickets = app.scene.apply(&refused).awaited;
    let [(ticket, 0)] = tickets[..] else {
        panic!("one ticket without a revision");
    };
    for _ in 0..2 {
        assert!(app.session.rollback_failed_take());
        app.scene = Mirror::default();
        let recovery = app.session.take_delta().unwrap();
        assert_eq!(app.scene.apply(recovery).awaited, tickets);
    }
    assert!(app.session.acknowledge_in_flight());
    assert!(app.show().is_empty());
    assert!(app.answer(ticket, "finished", app.scene.revision));
    assert_eq!(app.log(), "graded, ");
}

/// The canvas plays the exit of a row in the item that a list has around it.
#[test]
fn the_ticket_of_a_list_row_names_the_element_that_plays_its_exit() {
    let mut app = App::open_source(
        r#"keyframes leave
  to opacity=0

component App
  state graded = false
  state log = ""
  action advance
    log = "gone"
  action grade
    graded = true
    motion("card-1", then=advance)
  view
    column
      button "Grade" testId="grade" press=grade
      text log testId="log"
      list height=100 virtualized=true estimated-item-height=40
        for n in [1, 2].filter(n => !graded || n != 1) key=n
          row id=`card-${n}` testId=`row-${n}` height=40 -exact-exit-animation="leave 200ms"
"#,
    );
    let row = app.scene.by_test_id("row-1").unwrap();
    let item = app.scene.nodes[&row].parent;
    app.press("grade");
    let [(ticket, node)] = app.show()[..] else {
        panic!("one ticket");
    };
    assert_eq!(app.scene.leaving.len(), 1);
    assert_eq!(node, item);
    let shown = app.scene.revision;
    assert!(app.answer(ticket, "finished", shown));
    assert_eq!(app.log(), "gone");
}

/// Without its rule R8 can drop a parameter that every caller gives the same value.
#[test]
fn a_release_build_keeps_the_signature_of_the_track_reader() {
    let rules = include_str!("../app/proguard-rules.pro");
    let rule =
        "-keep class exact.android.MotionResultsNative {\n    public static native <methods>;\n}\n";
    assert!(rules.contains(rule));
}
