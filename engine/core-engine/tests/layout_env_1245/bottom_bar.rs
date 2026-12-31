use super::*;
use exact_scene::ScrollPolicy;

#[test]
fn bottom_bar_insets_its_own_list_in_the_same_revision() {
    let source = r##"
component App:
  state step = 0
  action next:
    step = (step + 1) % 5
  view:
    main height="100%" interactive-widget="resizes-content":
      button "Change" testId="next" press=next
      row height=330:
        scroll id="rail" testId="rail" width="28%":
          text "Shelf" height=500
        column position="relative" flex=1 min-width=0:
          list id="books" testId="books" listStyle="inset-grouped" flex=1 min-height=0:
            section:
              for n in range(20) key=n:
                row:
                  text `Book ${n}`
          if step != 4:
            column testId="review" position="absolute" left=0 right=0 bottom=0 padding=12 display=(step == 3 ? "none" : "flex"):
              -exact-scroll-content-inset="bottom #books 8px"
              text "Review your selection" font-size=(step == 2 ? 32 : 16)
              if step == 0:
                text "Continue"
"##;
    let plan = compile(source);
    let mut engine = CoreEngine::new(&plan, 1, host(sample_at(402., 874.).viewport())).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    let books = node_id(&mut engine, "books");
    let rail = node_id(&mut engine, "rail");
    let node = node_id(&mut engine, "next");
    let sidebar = node_frame(&mut engine, &scene, "rail");
    for step in 0..=5 {
        if step > 0 {
            engine.post(exact_engine_api::Event::Press { node });
            assert_eq!(engine.run(), Verdict::Accepted);
            sync_snapshot(&mut engine, &mut scene);
        }
        assert_eq!(sidebar, node_frame(&mut engine, &scene, "rail"));
        assert!(scene.row::<ScrollPolicy>(rail).is_none());
        let policy = scene.row::<ScrollPolicy>(books);
        if matches!(step, 3 | 4) {
            assert!(policy.is_none());
        } else {
            let (_, y, _, height) = node_frame(&mut engine, &scene, "review");
            assert_eq!(height, [56., 40., 88., 0., 0., 56.][step]);
            assert_eq!(y + height, 330.);
            let (row, _) = policy.unwrap();
            assert_eq!(
                (row.content_bottom, row.vertical_bottom),
                (height + 8., height)
            );
        }
    }
}

#[test]
fn withdrawing_a_bar_restores_the_ports_own_margins() {
    let plan = compile(
        r##"
component App:
  state shown = true
  action toggle:
    shown = !shown
  view:
    column position="relative" height=200:
      button "Toggle" press=toggle testId="toggle"
      scroll id="page" testId="page" flex=1 -exact-scroll-content-inset="3px" -exact-scroll-vertical-indicator-insets="5px":
        text "Content" height=600
      if shown:
        row position="absolute" bottom=0 height=40 -exact-scroll-content-inset="bottom #page"
        row position="absolute" bottom=0 height=32 -exact-scroll-content-inset="bottom #page 12px"
"##,
    );
    let mut engine = CoreEngine::new(&plan, 1, host(sample_at(402., 874.).viewport())).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    let port = node_id(&mut engine, "page");
    let node = node_id(&mut engine, "toggle");
    let margins = |scene: &Snapshot| {
        let (p, _) = scene.row::<ScrollPolicy>(port).unwrap();
        (
            p.content_top,
            p.content_bottom,
            p.vertical_top,
            p.vertical_bottom,
        )
    };
    assert_eq!(margins(&scene), (3., 47., 5., 45.));
    engine.post(exact_engine_api::Event::Press { node });
    assert_eq!(engine.run(), Verdict::Accepted);
    sync_snapshot(&mut engine, &mut scene);
    assert_eq!(margins(&scene), (3., 3., 5., 5.));
}
