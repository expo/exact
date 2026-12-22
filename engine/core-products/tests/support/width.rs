use super::*;

#[test]
fn list_length_selects_a_calculated_width_on_mount_and_update() {
    const WITH: Links = include!(concat!(env!("OUT_DIR"), "/card-width.with.rs"));
    const WITHOUT: Links = include!(concat!(env!("OUT_DIR"), "/card-width.without.rs"));
    let plan = Plan::decode(include_bytes!(concat!(env!("OUT_DIR"), "/card-width.plan"))).unwrap();

    fn check(mut engine: impl Engine) {
        engine.open("/").unwrap();
        let mut scene = Snapshot::default();
        drain_scene(&mut engine, &mut scene);
        let cards = find(&mut engine, "cards");
        assert!(scene.item(cards).unwrap().children.is_empty());
        for (action, count, width) in [("show", 2, 294.), ("shrink", 1, 342.)] {
            let node = find(&mut engine, action);
            assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
            assert_eq!(engine.run(), Verdict::Accepted, "{action}");
            drain_scene(&mut engine, &mut scene);
            let rows = &scene.item(cards).unwrap().children;
            assert_eq!(rows.len(), count);
            for &row in rows {
                assert_eq!(scene.item(row).unwrap().node.width, width);
            }
        }
    }

    check(CoreEngine::new(&plan, 7, measured()).unwrap());
    check(
        CoreEngine::<
            { WITH.data.is_some() },
            { edits(&WITH) },
            { routes(&WITH) },
            { WITH.selection() },
        >::product(&plan, 7, measured(), WITH)
        .unwrap(),
    );
    assert_eq!(WITH.selection() ^ WITHOUT.selection(), GUARD_CALLS);
}

#[test]
fn list_guards_select_border_widths_on_mount_and_update() {
    const LINKS: Links = include!(concat!(env!("OUT_DIR"), "/list-borders.links.rs"));
    let plan = Plan::decode(include_bytes!(concat!(
        env!("OUT_DIR"),
        "/list-borders.plan"
    )))
    .unwrap();
    let mut engine = CoreEngine::<
        { LINKS.data.is_some() },
        { edits(&LINKS) },
        { routes(&LINKS) },
        { LINKS.selection() },
    >::product(plan, 7, measured(), LINKS)
    .unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    for (action, a, b, nested, vertical) in [
        (None, 2., 1., 1., 3.),
        (Some("both"), 2., 2., 4., 3.),
        (Some("clear"), 1., 1., 0., 0.),
    ] {
        if let Some(id) = action {
            let node = find(&mut engine, id);
            assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
            assert_eq!(engine.run(), Verdict::Accepted);
        }
        drain_scene(&mut engine, &mut scene);
        for (id, widths) in [
            ("A", [a; 4]),
            ("B", [b; 4]),
            ("length", [b; 4]),
            ("default", [a; 4]),
            ("default-length", [a; 4]),
            ("sides-includes", [vertical, 0., vertical, 0.]),
            ("sides", [vertical, 0., vertical, 0.]),
            ("nested", [nested; 4]),
        ] {
            let node = find(&mut engine, id);
            let paint = scene.row::<exact_scene::Paint>(node).map(|row| row.0);
            let actual = paint.map_or([0.; 4], |p| [p.top, p.right, p.bottom, p.left]);
            assert_eq!(actual, widths, "{action:?} {id}");
            if matches!(id, "A" | "B" | "length") {
                let p = paint.unwrap();
                let ink = if widths[0] == 2. {
                    0xd81b60ff
                } else {
                    0x90a4aeff
                };
                assert_eq!(
                    [p.top_light, p.right_light, p.bottom_light, p.left_light],
                    [ink; 4],
                    "{action:?} {id}"
                );
            }
        }
    }
}
