use super::{host, received, Engine, Event, Snapshot, Text, Verdict, VIEWPORT};

#[test]
fn display_slot_toggle_reflows_the_sibling_on_each_press() {
    let plan = contract::compile(include_str!(
        "../../../core-plan/tests/fixtures/display-toggle.contract"
    ))
    .unwrap();
    let mut engine = exact_core_engine::CoreEngine::new(&plan, 1, host(VIEWPORT)).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    let mut check = |engine: &mut exact_core_engine::CoreEngine, y, label: &str| {
        let ack = received(engine, &mut scene);
        assert_eq!(engine.acknowledge(ack), Verdict::Accepted);
        let root = scene.item(scene.tables().roots[0]).unwrap();
        let button = root.children[1];
        assert_eq!(scene.item(button).unwrap().node.y, y);
        assert_eq!(scene.row::<Text>(root.children[2]).unwrap().1, label);
        button
    };
    let node = check(&mut engine, 24., "flex");
    for (y, label) in [(0., "none"), (24., "flex")] {
        assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(engine.run(), Verdict::Accepted);
        assert_eq!(check(&mut engine, y, label), node);
    }
}

#[test]
fn bound_block_display_restores_stacked_children_and_reflows_the_next_box() {
    let plan = contract::compile(
        r#"component App:
  state removed = false
  action toggle:
    removed = !removed
  view:
    view:
      view position="static" display=(removed ? "none" : "block") gap=19:
        view position="static" width=64 height=8 margin-bottom=4
        text "Panel" position="static" width=64 height=16 margin-top=2
      button "Toggle" press=toggle
"#,
    )
    .unwrap();
    let mut engine = exact_core_engine::CoreEngine::new(&plan, 1, host(VIEWPORT)).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    let mut check = |engine: &mut exact_core_engine::CoreEngine, height| {
        let ack = received(engine, &mut scene);
        assert_eq!(engine.acknowledge(ack), Verdict::Accepted);
        let root = scene.item(scene.tables().roots[0]).unwrap();
        let panel = scene.item(root.children[0]).unwrap();
        let button = root.children[1];
        assert_eq!(panel.node.height, height);
        assert_eq!(scene.item(button).unwrap().node.y, height);
        let child = |i: usize| {
            let node = &scene.item(panel.children[i]).unwrap().node;
            (node.x, node.y, node.width, node.height)
        };
        if height == 0. {
            assert_eq!(child(0), (0., 0., 0., 0.));
            assert_eq!(child(1), (0., 0., 0., 0.));
        } else {
            // The margins collapse to four points. Block flow ignores the gap.
            assert_eq!(child(0), (0., 0., 64., 8.));
            assert_eq!(child(1), (0., 12., 64., 16.));
        }
        button
    };
    let node = check(&mut engine, 28.);
    for height in [0., 28.] {
        assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(engine.run(), Verdict::Accepted);
        assert_eq!(check(&mut engine, height), node);
    }
}

#[test]
fn bound_block_display_rechecks_carried_terminal_state() {
    use exact_core_engine::CoreEngine;

    let source = include_str!("../../../core-plan/tests/fixtures/display-toggle.contract")
        .replace("flex", "block");
    let previous = source
        .replace("display=shown", r#"display="block""#)
        .replace(r#""none""#, r#""grid""#);
    let mut engine: CoreEngine = CoreEngine::open_terminal(
        contract::compile(&previous).unwrap(),
        1,
        host(VIEWPORT).platform,
        VIEWPORT,
        exact_core_link::terminal(),
    )
    .unwrap();
    let initial = engine
        .open_terminal_with_surface("/", Default::default())
        .unwrap();
    let mut scene = Snapshot::default();
    let ack = received(&mut engine, &mut scene);
    assert_eq!(engine.acknowledge(ack), Verdict::Accepted);
    let node = scene.item(scene.tables().roots[0]).unwrap().children[1];
    assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);

    let reload = |source: &str| {
        engine.reload_terminal_plan(
            contract::compile(source).unwrap(),
            2,
            &initial,
            Default::default(),
        )
    };
    let Err(reason) = reload(&source) else {
        panic!("the direct binding admitted a carried grid keyword");
    };
    assert!(reason.contains("style-binding.computed"), "{reason}");

    let guarded = source.replace(
        "display=shown",
        r#"display=(shown == "block" ? "block" : "none")"#,
    );
    let (mut next, _, report) = reload(&guarded).unwrap();
    assert_eq!(report.carried_slots.len(), 1);
    let mut scene = Snapshot::default();
    let ack = received(&mut next, &mut scene);
    assert_eq!(next.acknowledge(ack), Verdict::Accepted);
    let root = scene.item(scene.tables().roots[0]).unwrap();
    assert_eq!(scene.row::<Text>(root.children[2]).unwrap().1, "grid");
    assert_eq!(scene.item(root.children[1]).unwrap().node.y, 0.);
}

#[test]
fn apple_visibility_follows_the_nearest_declaration_between_revisions() {
    use exact_scene::flag::{FOCUSABLE, PRESSABLE};
    let plan = contract::compile(
        r##"component App:
  state open = true
  action toggle:
    open = !open
  view:
    column:
      column role="group" aria-label="Panel" visibility=(open ? "visible" : "hidden") height=120 background-color="#ff0000":
        button "Hide" testId="hide" press=toggle
        column role="button" press=toggle testId="action":
          text "Action"
        column:
          button "Stay" visibility="visible" testId="stay" press=toggle
      text "x" testId="badge" visibility=(open ? "hidden" : "visible")
      text "After"
"##,
    )
    .unwrap();
    for mac in [true, false] {
        let links = exact_core_link::apple_window(mac, false);
        let mut engine =
            exact_core_engine::CoreEngine::selected(&plan, 1, host(VIEWPORT), links).unwrap();
        engine.open("/").unwrap();
        let mut scene = Snapshot::default();
        let frames = [0, 1, 2].map(|step| {
            let shown = step != 1;
            super::present(&mut engine, &mut scene);
            let root = &scene.item(scene.roots()[0]).unwrap().children;
            let panel = root[0];
            let hide = super::find(&mut engine, "hide").unwrap();
            let action = super::find(&mut engine, "action").unwrap();
            let stay = super::find(&mut engine, "stay").unwrap();
            let badge = super::find(&mut engine, "badge").unwrap();
            let frame = |id| scene.item(id).unwrap().node;
            let order = scene.reading_order();
            // The unnamed box stays in the walk so Stay remains reachable.
            assert!(order.contains(&panel));
            assert_eq!(scene.row::<exact_scene::Authored>(panel).is_some(), shown);
            assert_eq!(scene.row::<exact_scene::Label>(panel).is_some(), shown);
            assert_eq!(scene.row::<exact_scene::Authored>(action).is_some(), shown);
            assert_eq!(order.contains(&hide), shown);
            assert!(order.contains(&stay));
            assert_eq!(scene.row::<Text>(badge).is_none(), shown);
            assert_eq!(frame(hide).flags & (FOCUSABLE | PRESSABLE) != 0, shown);
            assert_eq!(scene.row::<exact_scene::Paint>(panel).is_some(), shown);
            if !shown {
                assert_eq!(frame(action).flags, 0);
                for node in [action, hide] {
                    assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
                    assert_eq!(engine.run(), Verdict::Dropped);
                }
            }
            if step < 2 {
                let node = if shown { hide } else { stay };
                assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
                assert_eq!(engine.run(), Verdict::Accepted);
                if shown {
                    // A second press can arrive before the host receives the hidden frame.
                    assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
                    assert_eq!(engine.run(), Verdict::Dropped);
                }
            }
            [panel, hide, stay, badge, root[2]].map(|id| {
                let n = frame(id);
                [n.x, n.y, n.width, n.height]
            })
        });
        assert_eq!(frames[0], frames[1]);
        assert_eq!(frames[1], frames[2]);
    }
}
