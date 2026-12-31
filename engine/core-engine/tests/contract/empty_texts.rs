use super::{find, host, present, Engine, Event, Snapshot, Verdict, VIEWPORT};

/// The top and the height of the page's boxes, those of the empty text and what follows it among
/// them, on a new page and after the text had a word for a while.
fn boxes(page: &str) -> Vec<[f32; 2]> {
    let source = |word: &str| {
        format!(
            r#"component App:
  state word = "{word}"
  action fill:
    word = "word"
  action clear:
    word = ""
  view:
    view width=200:
      view:
{page}
      view height=10
      button "Fill" press=fill testId="fill" height=20
      button "Clear" press=clear testId="clear" height=20
"#
        )
    };
    let shown = |word: &str, presses: &[&str]| {
        let plan = contract::compile(&source(word)).unwrap();
        let mut engine = exact_core_engine::CoreEngine::new(&plan, 1, host(VIEWPORT)).unwrap();
        engine.open("/").unwrap();
        let mut scene = Snapshot::default();
        present(&mut engine, &mut scene);
        for id in presses {
            let node = find(&mut engine, id).unwrap();
            assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
            assert_eq!(engine.run(), Verdict::Accepted);
            present(&mut engine, &mut scene);
        }
        let root = scene.item(scene.tables().roots[0]).unwrap();
        let mut rows = vec![];
        for &at in &root.children[..2] {
            let item = scene.item(at).unwrap();
            rows.push([item.node.y, item.node.height]);
            let mut inside = item.children.to_vec();
            while !inside.is_empty() {
                let child = scene.item(inside.remove(0)).unwrap();
                rows.push([child.node.y, child.node.height]);
                inside.splice(0..0, child.children.iter().copied());
            }
        }
        rows
    };
    let new = shown("", &[]);
    assert_eq!(shown("", &["fill", "clear"]), new, "{page}");
    assert_eq!(shown("word", &["clear"]), new, "{page}");
    assert_eq!(shown("", &["fill"]), shown("word", &[]), "{page}");
    new
}

/// A text without words has no line, so margins collapse through it (CSS 2.2 §8.3.1). Chromium and
/// Firefox give these boxes: the block, those in it, and the one after it.
#[test]
fn margins_collapse_through_an_empty_text() {
    let a = "        text \"a\" height=20 margin-bottom=6\n";
    let b = "        text \"b\" height=20 margin-top=10\n";
    let pad = "        view height=8\n";
    let empty = |style: &str| format!("        text word {style}\n");
    assert_eq!(
        boxes(&[a, &empty("")].concat()),
        [[0., 20.], [0., 20.], [26., 0.], [26., 10.]]
    );
    assert_eq!(
        boxes(&[a, &empty(""), b].concat()),
        [[0., 50.], [0., 20.], [26., 0.], [30., 20.], [50., 10.]]
    );
    assert_eq!(
        boxes(&[a, &empty("margin-top=3 margin-bottom=12"), b].concat()),
        [[0., 52.], [0., 20.], [26., 0.], [32., 20.], [52., 10.]]
    );
    assert_eq!(
        boxes(&[pad, &empty("margin-top=7 margin-bottom=7")].concat()),
        [[0., 8.], [0., 8.], [15., 0.], [15., 10.]]
    );
    // One with an edge or a height of its own keeps the margins around it apart.
    assert_eq!(
        boxes(&[a, &empty("padding=1"), b].concat()),
        [[0., 58.], [0., 20.], [26., 2.], [38., 20.], [58., 10.]]
    );
    assert_eq!(
        boxes(&[a, &empty("min-height=5"), b].concat()),
        [[0., 61.], [0., 20.], [26., 5.], [41., 20.], [61., 10.]]
    );
    // Two runs without words are no line either. Each has a row of its own, without a size.
    let runs = "        text:\n          text word\n          text word\n";
    assert_eq!(
        boxes(&[a, runs, b].concat()),
        [
            [0., 50.],
            [0., 20.],
            [26., 0.],
            [0., 0.],
            [0., 0.],
            [30., 20.],
            [50., 10.]
        ]
    );
}

/// An item without a baseline has one at its bottom edge (CSS Box Alignment 3 §9.1).
#[test]
fn an_empty_text_stands_with_its_bottom_edge_on_a_baseline() {
    let row = "        view display=\"flex\" align-items=\"baseline\":
          view width=20 height=10
          text word padding-top=5\n";
    assert_eq!(
        boxes(row),
        [[0., 10.], [0., 10.], [0., 10.], [5., 5.], [10., 10.]]
    );
}
