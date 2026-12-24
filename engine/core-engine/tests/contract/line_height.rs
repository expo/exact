//! `lh` is the used line height of the element that a length is written on.
use super::super::{find, host, present, Engine, Event, Snapshot, Verdict, VIEWPORT};

const DEFINITIONS: &str = r#"component App
  state size = SIZE
  state leading = "normal"
  state nothing = ""
  action grow
    size = 30
  action space
    leading = "40px"
  view
    column width=220 font-size=size line-height=leading testId="list"
      text nothing min-height="2lh" line-clamp=2 testId="empty"
      text "Short" min-height="2lh" line-clamp=2 testId="short"
      text "A definition that wraps onto a second line" min-height="2lh" line-clamp=2 testId="wrapped"
      text "A definition that is not clamped takes the lines that it needs, here more than two" min-height="2lh" testId="taller"
      text "Short" min-height="calc(2lh + 4px)" testId="sum"
      view padding-top="1lh" font-size=10 line-height="normal" testId="own"
      button "Grow" testId="grow" press=grow
      button "Space" testId="space" press=space
"#;

fn heights(engine: &mut exact_core_engine::CoreEngine, scene: &Snapshot) -> Vec<f32> {
    ["empty", "short", "wrapped", "taller", "sum", "own"]
        .map(|id| {
            let node = find(engine, id).unwrap_or_else(|| panic!("{id}"));
            scene.item(node).unwrap().node.height
        })
        .to_vec()
}

fn opened(size: u32) -> (exact_core_engine::CoreEngine, Snapshot) {
    let source = DEFINITIONS.replace("SIZE", &size.to_string());
    let plan = contract::compile(&source).unwrap_or_else(|e| panic!("{e}"));
    let mut engine = exact_core_engine::CoreEngine::new(&plan, 1, host(VIEWPORT)).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    present(&mut engine, &mut scene);
    (engine, scene)
}

/// The measurer answers one font size for a line, and 11 points for a character of 22.
#[test]
fn a_label_reserves_lines_of_its_own_font() {
    let (mut engine, mut scene) = opened(22);
    assert_eq!(
        heights(&mut engine, &scene),
        [44., 44., 44., 110., 48., 10.]
    );
    // The text stays, and a larger font reserves larger lines.
    let mut press = |engine: &mut exact_core_engine::CoreEngine, id| {
        let node = find(engine, id).unwrap();
        assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(engine.run(), Verdict::Accepted);
        present(engine, &mut scene);
        heights(engine, &scene)
    };
    let grown = press(&mut engine, "grow");
    assert_eq!(grown[..3], [60.; 3]);
    assert_eq!(grown[4..], [64., 10.]);
    let (mut fresh, scene_of_fresh) = opened(30);
    assert_eq!(grown, heights(&mut fresh, &scene_of_fresh));
    // A declared line height is the element's `lh`.
    let spaced = press(&mut engine, "space");
    assert_eq!([spaced[0], spaced[1], spaced[4]], [80., 80., 84.]);
}
