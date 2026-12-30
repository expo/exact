use super::*;

fn offset(scene: &Snapshot, node: u32) -> [f32; 2] {
    let (row, _) = scene.row::<exact_scene::Transform>(node).unwrap();
    [row.tx, row.ty]
}

#[test]
fn a_calculated_translate_reads_the_viewport_and_the_box() {
    const LINKS: Links = include!(concat!(env!("OUT_DIR"), "/translate-math.links.rs"));
    let plan = Plan::decode(include_bytes!(concat!(
        env!("OUT_DIR"),
        "/translate-math.plan"
    )))
    .unwrap();
    let mut engine = CoreEngine::<
        { LINKS.data.is_some() },
        { edits(&LINKS) },
        { routes(&LINKS) },
        { LINKS.selection() },
    >::product(&plan, 7, measured(), LINKS)
    .unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    drain_scene(&mut engine, &mut scene);
    let [toggle, sheet, half] = ["toggle", "sheet", "half"].map(|id| find(&mut engine, id));
    // Chromium places these boxes at the same offsets.
    for (height, y, vmin) in [(500., 250., 20.), (900., 320., 20.), (300., 150., 15.)] {
        let viewport = Viewport {
            width: 400.,
            height,
            ..VIEWPORT
        };
        assert_eq!(engine.resize(viewport), Verdict::Accepted);
        drain_scene(&mut engine, &mut scene);
        assert_eq!(
            [sheet, half].map(|id| offset(&scene, id)),
            [[0., y], [10., vmin]]
        );
    }
    assert_eq!(engine.post(Event::Press { node: toggle }), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);
    drain_scene(&mut engine, &mut scene);
    assert_eq!(offset(&scene, sheet), [0., 10.]);
}
