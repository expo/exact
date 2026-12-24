use super::*;
use exact_engine_api::{Event, ScrollMotion};

const DIARY: &str = include_str!("diary.contract");

fn open(source: &str) -> (CoreEngine, Snapshot) {
    let mut engine = uikit(&compile(source), host(sample_at(390., 800.).viewport()));
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    (engine, scene)
}

fn send(engine: &mut CoreEngine, scene: &mut Snapshot, event: Event) {
    assert_eq!(engine.post(event), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);
    sync_snapshot(engine, scene);
}

fn extent(engine: &mut CoreEngine, scene: &Snapshot) -> f32 {
    let list = node_id(engine, "days");
    scene
        .row::<exact_scene::ScrollExtent>(list)
        .unwrap()
        .0
        .height
}

fn frame(engine: &mut CoreEngine, scene: &Snapshot, name: &str) -> (f32, f32, f32, f32) {
    let list = node_id(engine, "days");
    let mut id = node_id(engine, name);
    let node = scene.item(id).unwrap().node;
    let (mut x, mut y) = (0., 0.);
    // A window slot can introduce another parent between the section and list.
    while id != list {
        let part = scene.item(id).unwrap().node;
        x += part.x;
        y += part.y;
        id = scene.parent(id).unwrap();
    }
    (x, y, node.width, node.height)
}

#[test]
fn grouped_window_keeps_the_same_card_edges_and_row_positions_as_the_full_list() {
    for style in ["inset-grouped", "grouped", "plain"] {
        let source = DIARY.replace("inset-grouped", style);
        let (mut whole, all) = open(&source.replace(" virtualized=true", ""));
        let (mut engine, mut scene) = open(&source);
        let end = extent(&mut whole, &all) - 600.;
        let mut offset = 0.;
        loop {
            let mut count = 0;
            for s in 0..8 {
                let section = format!("section-{s}");
                let expected = frame(&mut whole, &all, &section);
                let test_id = section.clone();
                if let Answered::Node(None) = engine.sync(Question::Find { test_id }).unwrap() {
                    let (_, y, _, height) = expected;
                    assert!(
                        y >= offset + 600. || y + height <= offset,
                        "missing {style} {section} at {offset}"
                    );
                    continue;
                }
                count += 1;
                let actual = frame(&mut engine, &scene, &section);
                assert_eq!(actual, expected, "{style} {offset} {section}");
                for r in [0, 11] {
                    let row = format!("row-{s}-{r}");
                    assert_eq!(
                        frame(&mut engine, &scene, &row),
                        frame(&mut whole, &all, &row)
                    );
                    assert_eq!(
                        node_text(&mut engine, &scene, &format!("title-{s}-{r}")),
                        format!("Day 0 item {s}.{r}")
                    );
                }
            }
            assert!((1..8).contains(&count), "{style} {offset} {count}");
            if offset == end {
                break;
            }
            offset = (offset + 400.).min(end);
            let node = node_id(&mut engine, "days");
            send(
                &mut engine,
                &mut scene,
                Event::Scroll {
                    node,
                    motion: ScrollMotion::Offset(offset.into()),
                    position: None,
                },
            );
        }
        assert_eq!(extent(&mut engine, &scene), end + 600., "{style}");
        let node = node_id(&mut engine, "next");
        send(&mut engine, &mut scene, Event::Press { node });
        assert_eq!(
            node_text(&mut engine, &scene, "title-0-0"),
            "Day 1 item 0.0"
        );
        assert!(matches!(
            engine.sync(Question::Find {
                test_id: "title-7-11".into()
            }),
            Ok(Answered::Node(None))
        ));
    }
}

#[test]
fn a_row_key_belongs_to_its_section_when_items_move() {
    let (mut engine, mut scene) = open(
        r#"
component App:
  state items = ["a", "b"]
  action swap:
    items = ["b", "a"]
  view:
    column:
      button "Swap" testId="swap" press=swap
      list listStyle="grouped" virtualized=true estimated-item-height=180 height=500:
        for s in range(40) key=s:
          section:
            header:
              text `Group ${s}`
            for item in items key=item:
              row testId=`${s}-${item}`:
                text item
            footer:
              text "Two items"
"#,
    );
    let ids = |engine: &mut CoreEngine| ["0-a", "1-a"].map(|id| node_id(engine, id));
    let before = ids(&mut engine);
    assert_ne!(before[0], before[1]);
    let node = node_id(&mut engine, "swap");
    send(&mut engine, &mut scene, Event::Press { node });
    assert_eq!(ids(&mut engine), before);
    for s in 0..2 {
        let y =
            |engine: &mut CoreEngine, item| node_frame(engine, &scene, &format!("{s}-{item}")).1;
        assert!(y(&mut engine, "b") < y(&mut engine, "a"));
    }
}
