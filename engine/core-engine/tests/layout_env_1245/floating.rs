use super::*;

#[test]
fn an_absolute_box_clears_the_bars_from_its_containing_block() {
    let plan = compile(
        r#"component App
  view
    main width="100%" height="100%" viewport-fit="cover" position="relative"
      column testId="plain"
        view testId="bottom" position="absolute" right=12 bottom="calc(12px + var(--exact-safe-area-inset-bottom, 0px))" width=56 height=56 padding-bottom="var(--exact-safe-area-inset-bottom, 0px)"
          view testId="inside" height="100%"
        view testId="top" position="absolute" top="var(--exact-safe-area-inset-top)" left=0 width=80 height=40
        view testId="margin" position="absolute" bottom=0 left=0 margin-bottom="var(--exact-safe-area-inset-bottom)" width=80 height=40
      view position="absolute" top=200 left=0 width=300 height=300
        view testId="clear" position="absolute" bottom="calc(12px + var(--exact-safe-area-inset-bottom, 0px))" width=56 height=56
"#,
    );
    let mut sample = sample_at(402., 874.);
    sample.safe_area.top = 62.;
    sample.safe_area.bottom = 34.;
    let mut engine = CoreEngine::new(&plan, 1, host(sample.viewport())).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    assert_eq!(engine.resize_with_sample(sample), Verdict::Accepted);
    sync_snapshot(&mut engine, &mut scene);
    let mut top = |name: &str| node_frame(&mut engine, &scene, name).1;
    assert_eq!(top("bottom"), 874. - 34. - 12. - 56.);
    assert_eq!(top("top"), 62.);
    assert_eq!(top("margin"), 874. - 34. - 40.);
    assert_eq!(
        top("clear"),
        300. - 12. - 56.,
        "this block ends above the bar"
    );
    // The box itself is clear of the bar, so its padding is zero.
    assert_eq!(node_frame(&mut engine, &scene, "inside").3, 56.);

    sample.safe_area.bottom = 0.;
    assert_eq!(engine.resize_with_sample(sample), Verdict::Accepted);
    sync_snapshot(&mut engine, &mut scene);
    assert_eq!(
        node_frame(&mut engine, &scene, "bottom").1,
        874. - 12. - 56.
    );
}
