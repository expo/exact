use super::*;

#[test]
fn slotted_nodes_keep_their_mounts_and_measure_at_the_offered_width() {
    use exact_engine_api::{ContentOwnerId, OwnerSample};
    let plan = module_plan_with_view(
        r#"use meter-view from "local/meter"
component App:
  state more = false
  action toggle:
    more = !more
  view:
    column:
      meter-view status="ready" width=(more ? 180 : 220) testId="card":
        column testId="first":
          column padding-bottom="var(--exact-keyboard-inset-bottom, 0px)":
            button "Toggle" testId="toggle" press=toggle width="100%" aspect-ratio=2.5
        for n in [1, 2] key=n:
          box testId=`row-${n}` height=25
        if more:
          box testId="last" height=15
"#,
        "    slot\n",
    );
    let (mut engine, mut scene) = boot_plan(&plan);
    let [card, first, one, two] =
        ["card", "first", "row-1", "row-2"].map(|id| find(&mut engine, id));
    let frame = |s: &Snapshot, id| {
        let n = s.item(id).unwrap().node;
        (n.x, n.y, n.width, n.height)
    };
    assert_eq!(scene.item(card).unwrap().children, [first, one, two]);
    assert_eq!(frame(&scene, card).3, 138.);
    assert_eq!(frame(&scene, first), (0., 0., 220., 88.));
    assert_eq!(frame(&scene, two), (0., 113., 220., 25.));
    press(&mut engine, "toggle");
    present(&mut engine, &mut scene);
    let last = find(&mut engine, "last");
    assert_eq!(scene.item(card).unwrap().children, [first, one, two, last]);
    assert_eq!(frame(&scene, last), (0., 122., 180., 15.));
    assert_eq!(frame(&scene, card).3, 137.);
    let owner = ContentOwnerId {
        node: first,
        generation: scene.item(first).unwrap().node.generation,
    };
    // The keyboard is below this card. A width offer must not move the
    // bottom edge used to compute the inset to the reported height of 1.
    let mut viewport = engine.viewport_sample();
    viewport.keyboard_height = 100.;
    assert!(matches!(
        engine.resize_with_sample(viewport),
        Verdict::Accepted | Verdict::Idle
    ));
    for width in [140., 100.] {
        let offer = OwnerSample {
            width,
            height: 1.,
            cover: 1,
            safe_area: Default::default(),
        };
        assert_eq!(engine.update_owner(owner, Some(offer)), Verdict::Accepted);
        present(&mut engine, &mut scene);
        assert_eq!(frame(&scene, first), (0., 0., width, width / 2.5));
        assert_eq!(frame(&scene, one), (0., 0., 180., 25.));
        assert_eq!(frame(&scene, two), (0., 25., 180., 25.));
        assert_eq!(engine.update_owner(owner, Some(offer)), Verdict::Idle);
    }
    press(&mut engine, "toggle");
    present(&mut engine, &mut scene);
    assert!(scene.item(last).is_none());
    assert_eq!(frame(&scene, card).3, 90.);
    assert_eq!(engine.update_owner(owner, None), Verdict::Accepted);
    present(&mut engine, &mut scene);
    assert_eq!(frame(&scene, first), (0., 0., 220., 88.));
}

#[test]
fn slotted_roots_follow_the_display_of_the_card_and_its_ancestors() {
    let plan = module_plan_with_view(
        r#"use meter-view from "local/meter"
component App:
  state shown = false
  action toggle:
    shown = !shown
  view:
    column:
      meter-view status="ready" width=120 display=(shown ? "flex" : "none"):
        column testId="direct":
          box testId="inner" height=30 width=120
      column display=(shown ? "flex" : "none"):
        meter-view status="ready" width=120:
          box testId="nested" height=30 width=120
      button "Toggle" testId="toggle" press=toggle
"#,
        "    slot\n",
    );
    let (mut engine, mut scene) = boot_plan(&plan);
    let ids = ["direct", "inner", "nested"].map(|id| find(&mut engine, id));
    for step in 0..4 {
        if step > 0 {
            press(&mut engine, "toggle");
            present(&mut engine, &mut scene);
        }
        let size = if step % 2 == 0 { (0., 0.) } else { (120., 30.) };
        assert_eq!(
            ids.map(|id| {
                let n = scene.item(id).unwrap().node;
                (n.width, n.height)
            }),
            [size; 3],
            "step {step}"
        );
    }
}
