use super::{host, Engine, Event, Verdict, VIEWPORT};
use exact_core_engine::{CoreDrawing, CoreEngine, TerminalCompanion};
use exact_engine_api::{CanvasPublication, DrawList, DrawSession, Draws, Reply};

fn take(engine: &mut CoreDrawing, display: &mut TerminalCompanion) -> CanvasPublication {
    let frame = engine
        .take_canvas_with_display(display)
        .unwrap()
        .expect("canvas revision");
    assert_eq!(display.revision, frame.scene.header.revision);
    frame
}

#[test]
fn seeded_canvas_display_tracks_the_published_revision() {
    let plan = contract::compile(
        r#"component App:
  state target = "before"
  action rename:
    target = "after"
  view:
    canvas surface=chart(1) width=120 height=80:
      button "Find" id=target testId="find" press=rename
"#,
    )
    .unwrap();
    let core = CoreEngine::new(plan, 1, host(VIEWPORT)).unwrap();
    let mut engine = CoreDrawing::new(core, DrawSession::new(1).advance(), &["chart"], 1.).unwrap();
    let mut display = TerminalCompanion::default();
    engine.open("/").unwrap();
    let initial = take(&mut engine, &mut display);
    let (&node, _) = display
        .nodes
        .iter()
        .find(|(_, m)| m.id.as_deref() == Some("before"))
        .unwrap();
    assert_eq!(
        engine.acknowledge_canvas(&initial.acknowledgement),
        Verdict::Accepted
    );
    let draw = engine.take_draws().unwrap().pop().unwrap();
    let reply = Reply::Drawn(Ok(DrawList {
        lists: vec![],
        wants_frame: false,
    }));
    assert_eq!(engine.deliver(&draw.capability, reply), Verdict::Accepted);
    let painted = take(&mut engine, &mut display);
    assert!(engine.drawing_only());
    assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);
    assert!(engine
        .take_canvas_with_display(&mut display)
        .unwrap()
        .is_none());
    assert_eq!(display.nodes[&node].id.as_deref(), Some("before"));
    assert_eq!(
        engine.acknowledge_canvas(&painted.acknowledgement),
        Verdict::Accepted
    );
    let renamed = take(&mut engine, &mut display);
    assert_eq!(display.nodes[&node].id.as_deref(), Some("after"));
    assert_eq!(
        engine.refuse_canvas(&renamed.acknowledgement),
        Verdict::Accepted
    );
    display = TerminalCompanion::default();
    let retry = take(&mut engine, &mut display);
    assert_eq!(retry.scene.header.whole, 1);
    assert_eq!(display.nodes[&node].id.as_deref(), Some("after"));
}
