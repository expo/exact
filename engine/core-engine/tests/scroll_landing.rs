use super::*;

#[test]
fn an_absolute_scroll_keeps_the_clip_when_new_rows_are_shorter() {
    let source = VIRTUAL_LIST.replace("height=40\n", "height=(i == 73 ? 20 : 40)\n");
    let (mut engine, node) = boot(&source);
    scroll_and_take(&mut engine, node, ScrollMotion::Offset(2990.));
    let window = engine.probe_window_position(node).unwrap();
    assert_eq!((window.offset, window.maximum), (2980., 2980.));
}

/// A desktop host reports the reader's own scrolling. Rows above that turn out taller than their
/// estimate leave the row under the reader where it is.
#[test]
fn a_reported_scroll_keeps_the_row_under_the_reader() {
    let source = VIRTUAL_LIST
        .replace("row width=", "row testId=`item-${i}` width=")
        .replace("height=40\n", "height=(i == 38 ? 70 : 40)\n");
    for (reported, moved) in [(true, 30.), (false, 0.)] {
        let (mut engine, node) = boot(&source);
        let position = ScrollPosition {
            offset: 1610.,
            maximum: 3000.,
        };
        engine.post(Event::Scroll {
            node,
            motion: ScrollMotion::Offset(position.offset),
            position: reported.then_some(position),
        });
        assert_eq!(engine.run(), Verdict::Accepted);
        let window = engine.probe_window_position(node).unwrap();
        assert_eq!(window.offset, 1610. + moved, "reported: {reported}");
    }
}

// The unmeasured prefix can move the apparent end. Check the row
// against the viewport, where that prefix cancels out.
#[test]
fn absolute_jump_and_reverse_moves() {
    for (short, tall) in [(73, 78), (67, 78), (40, 78), (69, 70), (60, 63)] {
        let height = format!("(i == {short} ? 20 : i == {tall} ? 60 : 40)");
        let src = VIRTUAL_LIST
            .replace("row width=", "row testId=`item-${i}` width=")
            .replace("height=40\n", &format!("height={height}\n"));
        let (mut engine, list, initial) = boot_revision(&src);
        let mut snapshot = exact_scene::Snapshot::default();
        snapshot.apply(&initial).unwrap();
        let mut heights = [40.; 80];
        heights[short] = 20.;
        heights[tall] = 60.;
        let mut prefix = [0.; 81];
        for (i, height) in heights.into_iter().enumerate() {
            prefix[i + 1] = prefix[i] + height;
        }
        let end = prefix[80] - 200.;
        for (motion, want) in [
            (ScrollMotion::Offset(4000.), end),
            (ScrollMotion::By(-115.), end - 115.),
            (ScrollMotion::By(-115.), end - 230.),
        ] {
            let row = prefix.partition_point(|&x| x <= want) - 1;
            if let Some(rev) = scroll_and_take(&mut engine, list.node, motion) {
                snapshot.apply(&rev).unwrap();
            }
            let pos = engine.probe_window_position(list.node).unwrap();
            let Ok(Answered::Node(Some(id))) = engine.sync(Question::Find {
                test_id: format!("item-{row}"),
            }) else {
                panic!("missing {row}")
            };
            let actual = f64::from(
                snapshot.window_frame(id).unwrap().1 - snapshot.window_frame(list.node).unwrap().1,
            ) - pos.offset;
            assert_eq!(
                actual,
                prefix[row] - want,
                "rows {short} and {tall}, offset {want}, expected row {row}"
            );
        }
    }
}
