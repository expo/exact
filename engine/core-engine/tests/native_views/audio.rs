use super::*;

#[test]
fn a_player_reports_to_the_handler_of_the_source_that_it_loaded() {
    use exact_engine_api::{ShownInput, ShownInputs};

    let plan = compile_app(
        r#"{"name":"Player","app":{"id":"org.example.player","name":"Player"}}"#,
        r#"component App:
  state log = ""
  state chapter = "one.mp3"
  state busy = false
  action ran:
    log = `${log} play`
  action halted:
    log = `${log} pause`
  action finished:
    log = `${log} ended`
  action failed(message: string):
    log = `${log} ${message}`
  action next:
    chapter = "two.mp3"
  action cover:
    busy = true
  view:
    column:
      column inert=busy:
        audio chapter testId="player" play=ran pause=halted ended=finished error=failed
      video "clip.mp4" testId="clip"
      button "Next" press=next testId="next"
      button "Cover" press=cover testId="cover"
      text log testId="log"
"#,
    )
    .unwrap();
    let host = HostInputs {
        viewport: Viewport {
            width: 390.0,
            height: 844.0,
            font: 16.0,
        },
        platform: Box::new(FixedMeasure),
        column: StyleColumn::Ios,
    };
    let mut engine = CoreEngine::new(plan, 1, host).unwrap();
    let mut snapshot = Snapshot::default();
    engine.open("/").unwrap();
    apply_next(&mut engine, &mut snapshot);
    let find = |engine: &mut CoreEngine, id: &str| match engine
        .sync(Question::Find { test_id: id.into() })
    {
        Ok(Answered::Node(Some(node))) => node,
        other => panic!("missing {id}: {other:?}"),
    };
    let [player, clip, next, cover, log] =
        ["player", "clip", "next", "cover", "log"].map(|id| find(&mut engine, id));
    let report = |engine: &mut CoreEngine, snapshot: &Snapshot, node, kind, source: &str| {
        let generation = snapshot.item(node).unwrap().node.generation;
        let target = Target::new(snapshot.header.revision, node, generation);
        let posted = engine.post_shown(
            engine.shown_identity(),
            target.revision,
            target.generation,
            ShownInput::from(Event::Native {
                target,
                kind,
                request: 0,
                value: source.into(),
            }),
        );
        assert_eq!(posted, Verdict::Queued);
    };
    let text = |snapshot: &Snapshot| snapshot.row::<exact_scene::Text>(log).unwrap().1.to_owned();

    use NativeEvent::{Ended, MediaError, Pause, Play};
    for kind in [Play, Pause, Ended, MediaError] {
        report(&mut engine, &snapshot, player, kind, "one.mp3");
        assert_eq!(engine.run(), Verdict::Accepted);
        report(&mut engine, &snapshot, clip, kind, "clip.mp4");
        assert_eq!(engine.run(), Verdict::Dropped);
    }
    apply_next(&mut engine, &mut snapshot);
    assert_eq!(text(&snapshot), " play pause ended error");

    // The press is ahead of the report in the queue.
    assert_eq!(engine.post(Event::Press { node: next }), Verdict::Queued);
    report(&mut engine, &snapshot, player, Pause, "one.mp3");
    assert_eq!(engine.run(), Verdict::Accepted);
    assert_eq!(engine.run(), Verdict::Dropped);
    apply_next(&mut engine, &mut snapshot);
    assert_eq!(text(&snapshot), " play pause ended error");

    assert_eq!(engine.post(Event::Press { node: cover }), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);
    apply_next(&mut engine, &mut snapshot);
    assert!(snapshot.inert(player));
    report(&mut engine, &snapshot, player, Pause, "two.mp3");
    assert_eq!(engine.run(), Verdict::Accepted);
    apply_next(&mut engine, &mut snapshot);
    assert_eq!(text(&snapshot), " play pause ended error pause");
}
