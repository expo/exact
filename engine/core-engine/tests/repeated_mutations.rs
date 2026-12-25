//! Canonical state of mutations that a keyed row owns (LLP 1172.005).
use exact_core_engine::{CoreEngine, HostInputs};
use exact_engine_api::*;

struct Fixed;
impl StyledPlatform for Fixed {
    fn measure(&self, _: &exact_scene::text::Measurement<'_>) -> Metrics {
        Metrics::new(20., 10., 8.)
    }
}

const ROWS: &str = r#"source save(id: string) -> string:
  url "https://example.test/{id}"
  method "POST"
component App:
  state both = true
  action toggle:
    both = !both
  view:
    column:
      button "Toggle" press=toggle testId="toggle"
      for id in (both ? ["one", "two"] : ["one"]) key=id:
        Editor(id=id)
component Editor(id: string):
  state level = 1
  state zero = 0
  mutation first as shape string
  mutation second as shape string
  action saveFirst:
    send first = save(id)
  action saveSecond:
    send second = save(id)
  action refused:
    send first = save(id)
    level = level / zero
  view:
    column:
      button "First" press=saveFirst testId=`first-${id}`
      button "Second" press=saveSecond testId=`second-${id}`
      button "Refused" press=refused testId=`refused-${id}`
      text `${level}`
"#;

fn boot() -> CoreEngine {
    let host = HostInputs {
        viewport: Viewport {
            width: 320.,
            height: 240.,
            font: 16.,
        },
        platform: Box::new(Fixed),
        column: exact_core_plan::StyleColumn::Web,
    };
    let mut engine = CoreEngine::new(&contract::compile(ROWS).unwrap(), 4, host).unwrap();
    engine.open("/").unwrap();
    settle(&mut engine);
    engine
}

/// A canonical state leaves no revision waiting for its host.
fn settle(engine: &mut CoreEngine) {
    while let Some(revision) = engine.take_revision().unwrap() {
        let h = revision.header;
        assert_eq!(
            engine.acknowledge(Acknowledgement::new(h.session, h.revision, h.generation)),
            Verdict::Accepted
        );
    }
}

fn press(engine: &mut CoreEngine, id: &str) -> Verdict {
    let Ok(Answered::Node(Some(node))) = engine.sync(Question::Find { test_id: id.into() }) else {
        panic!("missing {id}");
    };
    assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
    let verdict = engine.run();
    settle(engine);
    verdict
}

fn canonical(engine: &CoreEngine) -> Vec<u8> {
    engine.canonical(Default::default()).bytes
}

#[test]
fn a_refused_send_leaves_no_row_behind() {
    let mut engine = boot();
    // The first row holds the declaration, so the second needs a row of its own.
    assert_eq!(press(&mut engine, "first-one"), Verdict::Accepted);
    let before = canonical(&engine);
    assert_ne!(press(&mut engine, "refused-two"), Verdict::Accepted);
    assert!(canonical(&engine) == before);
    assert_eq!(press(&mut engine, "first-two"), Verdict::Accepted);
    assert_eq!(engine.take_work().len(), 2);
}

#[test]
fn detached_writes_of_two_declarations_are_different_states() {
    let detached = |id| {
        let mut engine = boot();
        for id in ["first-one", "second-one", id, "toggle", "toggle"] {
            assert_eq!(press(&mut engine, id), Verdict::Accepted);
        }
        canonical(&engine)
    };
    assert!(detached("first-two") != detached("second-two"));
}
