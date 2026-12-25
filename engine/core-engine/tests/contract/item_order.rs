use super::*;

/// The named boxes under `parent` in reading order, each with its place on the page.
fn places(scene: &Snapshot, parent: u32) -> Vec<(String, f32, f32)> {
    let children = &scene.item(parent).unwrap().children;
    let named = |&id: &u32| {
        let node = &scene.item(id).unwrap().node;
        (scene.name(id).unwrap().to_string(), node.x, node.y)
    };
    children.iter().map(named).collect()
}

fn named(rows: &[(&str, f32, f32)]) -> Vec<(String, f32, f32)> {
    rows.iter().map(|&(s, x, y)| (s.into(), x, y)).collect()
}

#[test]
fn order_moves_flex_and_grid_items_and_keeps_their_reading_order() {
    let source = r#"component App:
  state above = true
  state rank = 3
  action flip:
    above = !above
    rank = -2
  view:
    column width=300:
      column:
        text "Title" height=20
        text "Source" height=10 order=(above ? -1 : 0)
        text "Date" height=10
      view display="grid" grid-template-columns="100px 100px 100px":
        text "One" height=20 order=rank
        text "Two" height=20
        text "Three" height=20 order=1
      box:
        text "Block" height=20
        text "Later" height=20 order=-1
      button "Flip" press=flip
"#;
    let plan = contract::compile(source).unwrap();
    let mut engine = exact_core_engine::CoreEngine::new(&plan, 1, host(VIEWPORT)).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    for flipped in [false, true] {
        present(&mut engine, &mut scene);
        let boxes = &scene.item(scene.tables().roots[0]).unwrap().children;
        let (stack, grid) = if flipped {
            ([0., 20., 30.], [0., 100., 200.])
        } else {
            ([10., 0., 30.], [200., 0., 100.])
        };
        assert_eq!(
            places(&scene, boxes[0]),
            named(&[
                ("Title", 0., stack[0]),
                ("Source", 0., stack[1]),
                ("Date", 0., stack[2])
            ])
        );
        assert_eq!(
            places(&scene, boxes[1]),
            named(&[
                ("One", grid[0], 0.),
                ("Two", grid[1], 0.),
                ("Three", grid[2], 0.)
            ])
        );
        // Block layout has no `order` (CSS Display 3).
        assert_eq!(
            places(&scene, boxes[2]),
            named(&[("Block", 0., 0.), ("Later", 0., 20.)])
        );
        let node = boxes[3];
        assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(engine.run(), Verdict::Accepted);
    }
}
