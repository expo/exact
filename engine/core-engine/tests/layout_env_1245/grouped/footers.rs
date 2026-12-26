//! A section's footer that a condition shows: its space, and the field beside it.
use super::*;

/// Two sections with that footer, the second the list's last.
fn source(list: &str, section: &str, footer: &str) -> String {
    let footer: String = footer.lines().map(|l| format!("          {l}\n")).collect();
    format!(
        r#"
component App:
  state name = ""
  state problem: option<string> = none
  action edit(v: string):
    name = v
    problem = v == "taken" ? some("That name is taken") : none
  view:
    list {list} testId="list":
      for s in range(2) key=s:
        section testId=`section-${{s}}` {section}:
          row:
            input value=name input=edit aria-label="Deck name" testId=`field-${{s}}`
{footer}"#
    )
}

/// Where the sections stand, and how far the list scrolls.
fn places(engine: &mut CoreEngine, scene: &Snapshot) -> ([[f32; 2]; 2], Option<f32>) {
    let list = node_id(engine, "list");
    let sections = ["section-0", "section-1"].map(|name| {
        let id = node_id(engine, name);
        let frame = scene.window_frame(id).unwrap();
        [frame.1, frame.3]
    });
    let extent = scene.row::<exact_scene::ScrollExtent>(list);
    (sections, extent.map(|(row, _)| row.height))
}

fn open(source: &str, column: Column) -> (CoreEngine, Snapshot) {
    let mut inputs = host(sample_at(390., 800.).viewport());
    inputs.column = column;
    let links = exact_core_link::DYNAMIC.in_column(column);
    let mut engine = CoreEngine::selected(&compile(source), 1, inputs, links).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    (engine, scene)
}

fn enter(engine: &mut CoreEngine, scene: &mut Snapshot, node: u32, text: &str) {
    let text = text.into();
    let edit = exact_engine_api::Event::Text { node, text };
    assert_eq!(engine.post(edit), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted);
    sync_snapshot(engine, scene);
}

/// After each edit the sections stand where a section with that footer, or with none, puts
/// them, and the field is the node it was.
#[test]
fn a_conditional_footer_takes_its_space_along_and_leaves_the_field() {
    let hint = "Enter a deck name";
    let long = "Use a shorter name";
    let taken = "That name is taken";
    // Each footer, and what it says while the name is each of the four edits.
    let edits = ["あ", "", "taken", "a longer deck name"];
    let footers = [
        (
            "footer:\n  if name == \"\":\n    text \"Enter a deck name\" testId=`hint-${s}`",
            [None, Some(hint), None, None],
        ),
        (
            "footer:\n  if name == \"\":\n    text \"Enter a deck name\" testId=`hint-${s}`\n  elif name.length > 9 && name.trim() != \"\":\n    text \"Use a shorter name\" testId=`hint-${s}`",
            [None, Some(hint), None, Some(long)],
        ),
        (
            "footer:\n  match problem:\n    case some(p):\n      text p testId=`hint-${s}`\n    case none:\n      if name == \"\":\n        text \"Enter a deck name\" testId=`hint-${s}`",
            [None, Some(hint), Some(taken), None],
        ),
        (
            "footer:\n  match problem:\n    case some(p):\n      text p testId=`hint-${s}` opacity=(p == \"\" ? 0 : 1)\n    case none:",
            [None, None, Some(taken), None],
        ),
    ];
    let lists = [
        ("listStyle=\"inset-grouped\" height=240", ""),
        ("listStyle=\"grouped\" height=240", ""),
        ("listStyle=\"plain\" height=240", ""),
        ("listStyle=\"inset-grouped\" height=240", "margin-bottom=4"),
        (
            "listStyle=\"plain\" virtualized=true estimated-item-height=160 height=600",
            "",
        ),
    ];
    for column in [Column::Ios, Column::Mac, Column::Web] {
        for (list, section) in lists {
            let still = |footer: &str| {
                let (mut engine, scene) = open(&source(list, section, footer), column);
                places(&mut engine, &scene)
            };
            let bare = still("");
            for (footer, said) in &footers {
                let (mut engine, mut scene) = open(&source(list, section, footer), column);
                let field = node_id(&mut engine, "field-0");
                for (text, words) in edits.iter().zip(said) {
                    enter(&mut engine, &mut scene, field, text);
                    let at = format!("{column:?} {list} {section} {text:?}\n{footer}");
                    let expected =
                        words.map_or(bare, |words| still(&format!("footer:\n  text \"{words}\"")));
                    let placed = places(&mut engine, &scene);
                    assert_eq!(placed, expected, "{at}");
                    assert_eq!(node_id(&mut engine, "field-0"), field, "{at}");
                    let test_id = "hint-0".into();
                    let shown = engine.sync(Question::Find { test_id }).unwrap();
                    assert_eq!(shown != Answered::Node(None), words.is_some(), "{at}");
                    if let Some(words) = words {
                        assert_eq!(node_text(&mut engine, &scene, "hint-0"), *words, "{at}");
                        assert_ne!(placed, bare, "{at}");
                    }
                }
            }
        }
    }
}
