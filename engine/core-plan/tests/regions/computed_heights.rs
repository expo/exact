//! A row or a box in it can take its height from a number that the app computes.
use super::*;

const GRID: &str = r#"type Photo = { id: string, height: number, share: string }
component App:
  state photos: Photo[] = [Photo(id="a", height=20, share="50%"), Photo(id="b", height=20, share="50%")]
  state width = 90
  state wide = false
  state share = "50%"
  derive cell = floor(width / 3)
  action resize:
    width = width + 31
  action rename(to: string):
    share = to
  view:
    list LIST:
      for photo in photos key=photo.id:
        row ROW:
          view width=cell BOX
"#;
const LISTS: [(&str, &str); 2] = [
    (
        "virtualized=true height=200",
        "list.window-flex-percentage-height",
    ),
    ("height=200 width=300", "list.row-percentage-height"),
];

fn grid(list: &str, row: &str, inner: &str) -> Plan {
    let source = GRID
        .replace("LIST", list)
        .replace("ROW", row)
        .replace("BOX", inner);
    contract::compile(&source).unwrap()
}

#[test]
fn a_height_that_can_only_be_a_number_is_no_percentage() {
    for (list, key) in LISTS {
        for value in [
            "cell",
            "(cell + 4)",
            "floor(width / 3)",
            "max(20, width / 3)",
            "(wide ? cell : width)",
            "(photo.height + 0)",
        ] {
            for style in ["height", "min-height", "max-height"] {
                let plan = grid(list, "gap=0", &format!("{style}={value}"));
                let gaps = admit(&plan).unwrap().missing;
                assert!(gaps.is_empty(), "{list} {style}={value}: {gaps:?}");
            }
        }
        for value in [
            r#""50%""#,
            "share",
            "photo.share",
            "photo.height",
            r#"(wide ? cell : "50%")"#,
            "`${cell}%`",
        ] {
            let plan = grid(list, "gap=0", &format!("height={value}"));
            let gaps = admit(&plan).unwrap().missing;
            assert_eq!(gaps.get(key), Some(&1), "{list} {value}: {gaps:?}");
        }
    }
    // A computed height of the row is what a percentage inside refers to.
    let plan = grid(LISTS[0].0, "height=(cell + 4)", r#"height="50%""#);
    assert!(admit(&plan).unwrap().missing.is_empty());
}

#[test]
fn computed_rows_follow_their_number() {
    for (list, _) in LISTS {
        let plan = grid(list, "height=(cell + 4)", "height=cell");
        let bounds = exact_core::layout_seam::Constraints::new(320 * 64, 640 * 64);
        let mut session = boot(&plan, 1, bounds, Column::Web).unwrap();
        for cell in [30, 40] {
            let scene = session.reader();
            let heights = |want: i32| {
                let boxes = (0..scene.len()).filter_map(|i| scene.node_at(i)?.layout);
                boxes.filter(|l| l.rect.height == want * 64).count()
            };
            assert_eq!(heights(cell), 2, "{list} {cell}");
            assert!(heights(cell + 4) >= 2, "{list} {cell}");
            session.action(ActionsId(0), &[]).unwrap();
        }
    }
}
