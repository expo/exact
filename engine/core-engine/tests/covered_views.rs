#![cfg(exact_native)]
//! A view under another page reports on its own and takes no person's input.

use crate::native_views::{apply_next, compile_app, FixedMeasure};
use exact_core_engine::{CoreEngine, HostInputs};
use exact_core_plan::StyleColumn;
use exact_engine_api::{Answered, Engine, Event, Question, ShownInput, ShownInputs, Verdict};
use exact_scene::{NativeEvent, Snapshot, Target, Text};

const APP: &str = r#"routes nav:
  home "/" Home:
    list "/list" List

component App:
  view:
    main width="100%" height="100%" position="relative":
      outlet

component List:
  view:
    text "List"

component Home:
  state log = ""
  state locked = false
  action open:
    nav = push(nav, "/list")
  action lock:
    locked = true
  action loaded:
    log = log + "L"
  action message(value: string):
    log = log + value
  action submit:
    log = log + "S"
  action change(value: string):
    log = log + value
  view:
    column inert=locked:
      button "Open" press=open testId="open"
      button "Lock" press=lock testId="lock"
      map-view load=loaded message=message submit=submit change=change width=240 height=160 testId="map"
      canvas surface=meter() error=message message=message width=240 height=160 testId="meter"
      text log testId="log"
"#;

#[test]
fn a_view_on_a_covered_page_reports_and_takes_no_input() {
    use NativeEvent::{ControlChange, ImageError, Load, Message, Submit};
    let manifest =
        r#"{"name":"Map","app":{"id":"dev.exact.map","name":"Map"},"modules":["map-view"]}"#;
    for (view, own, button, expected, log) in [
        ("map", Load, "open", Verdict::Accepted, "LM"),
        ("map", Load, "lock", Verdict::Dropped, ""),
        ("meter", ImageError, "open", Verdict::Accepted, "MM"),
        ("meter", ImageError, "lock", Verdict::Dropped, ""),
    ] {
        let host = HostInputs {
            viewport: exact_engine_api::DEFAULT_VIEWPORT,
            platform: Box::new(FixedMeasure),
            column: StyleColumn::Ios,
        };
        let mut engine = CoreEngine::new(compile_app(manifest, APP).unwrap(), 1, host).unwrap();
        let shown = engine.shown_identity();
        let mut scene = Snapshot::default();
        engine.open("/").unwrap();
        apply_next(&mut engine, &mut scene);
        let mut find = |id: &str| {
            let found = engine.sync(Question::Find { test_id: id.into() });
            let Ok(Answered::Node(Some(node))) = found else {
                panic!("missing {id}")
            };
            node
        };
        let (id, text, node) = (find(view), find("log"), find(button));
        assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(engine.run(), Verdict::Accepted);
        apply_next(&mut engine, &mut scene);
        assert!(scene.inert(id));
        for (kind, expected) in [
            (own, expected),
            (Message, expected),
            (Submit, Verdict::Dropped),
            (ControlChange, Verdict::Dropped),
        ] {
            let generation = scene.item(id).unwrap().node.generation;
            let target = Target::new(scene.header.revision, id, generation);
            let event = Event::Native {
                target,
                kind,
                request: 0,
                value: "M".into(),
            };
            let input = ShownInput::from(event);
            let posted = engine.post_shown(shown, target.revision, generation, input);
            assert_eq!(posted, Verdict::Queued);
            assert_eq!(engine.run(), expected, "{view} {button} {kind:?}");
            apply_next(&mut engine, &mut scene);
        }
        assert_eq!(scene.row::<Text>(text).map_or("", |(_, s)| s), log);
    }
}

#[test]
fn messages_that_wait_together_all_arrive() {
    let host = HostInputs {
        viewport: exact_engine_api::DEFAULT_VIEWPORT,
        platform: Box::new(FixedMeasure),
        column: StyleColumn::Ios,
    };
    let manifest =
        r#"{"name":"Map","app":{"id":"dev.exact.map","name":"Map"},"modules":["map-view"]}"#;
    let mut engine = CoreEngine::new(compile_app(manifest, APP).unwrap(), 1, host).unwrap();
    let shown = engine.shown_identity();
    let mut scene = Snapshot::default();
    engine.open("/").unwrap();
    apply_next(&mut engine, &mut scene);
    let mut find = |id: &str| {
        let found = engine.sync(Question::Find { test_id: id.into() });
        let Ok(Answered::Node(Some(node))) = found else {
            panic!("missing {id}")
        };
        node
    };
    let (id, text) = (find("meter"), find("log"));
    let generation = scene.item(id).unwrap().node.generation;
    let target = Target::new(scene.header.revision, id, generation);
    for value in ["1", "2", "3"] {
        let event = Event::Native {
            target,
            kind: NativeEvent::Message,
            request: 0,
            value: value.into(),
        };
        let input = ShownInput::from(event);
        let posted = engine.post_shown(shown, target.revision, generation, input);
        assert_eq!(posted, Verdict::Queued);
    }
    // Each turn changes the page before the next one runs.
    for _ in 0..3 {
        assert_eq!(engine.run(), Verdict::Accepted);
        apply_next(&mut engine, &mut scene);
    }
    assert_eq!(scene.row::<Text>(text).unwrap().1, "123");
}
