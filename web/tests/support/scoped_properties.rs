#[path = "core_engine.rs"]
mod core_engine;
use super::*;
use core_engine::{TestEvent, TestRunner};

const TREE: &str = r##"component App
  state active = true
  action toggle
    active = !active
  view
    column --size="14px" --ink="#446688"
      column --size=(active ? some("22px") : none)
        Frame()
          box width="var(--size)" height=4 background-color="var(--ink)" testId="slot"
        box width="var(--size)" height=4 background-color="var(--ink)" testId="one"
        box width="var(--size)" height=4 background-color="var(--ink)" testId="two"
      for x in [16,24] key=x.toString()
        column --local=x
          for x in [80] key=x.toString()
            box width="calc(var(--local) * 1px + 2px)" height=4 background-color="var(--ink)" testId="row"
      box width="var(--local, 10px)" height=4 background-color="var(--ink)" testId="end"
      box --size=(active ? "20px" : "") width="var(--size)" height=4 background-color="var(--ink)" testId="empty"
      box --size=(active ? some("") : none) width="var(--size)" height=4 background-color="var(--ink)" testId="optional"
      button "Toggle" press=toggle testId="toggle"
component Frame
  slot
  view
    column --ink="#ff8800"
      children
"##;

fn frames(source: &str) -> Vec<Vec<serde_json::Value>> {
    let plan = contract::compile(source).unwrap();
    let mut runner = TestRunner::boot(plan, (), Default::default(), "/").unwrap();
    let mut frames = vec![];
    for _ in 0..2 {
        let tree = runner.kernel();
        let layout = runner.layout_frames(tree.roots()[0], 390., 844.).unwrap();
        let mut rows = vec![];
        for id in ["slot", "one", "two", "row", "end", "empty", "optional"] {
            for key in tree.find_by_test_id(id) {
                let b = layout[&key];
                let fill = tree
                    .node_by_key(key)
                    .unwrap()
                    .style
                    .background_color
                    .unwrap()
                    .resolve(false);
                rows.push(serde_json::json!([
                    b.x,
                    b.y,
                    b.width,
                    b.height,
                    fill.r(),
                    fill.g(),
                    fill.b()
                ]));
            }
        }
        frames.push(rows);
        let button = tree
            .node_by_key(tree.find_by_test_id("toggle")[0])
            .unwrap()
            .id;
        runner.dispatch(button, TestEvent::Press).unwrap();
    }
    frames
}

#[test]
fn scoped_reads_distinguish_outermost_and_rebound_names() {
    let actual = frames(TREE);
    assert_eq!(actual[0][7][2], 14.0);
    assert_eq!(actual[1][6][2], 14.0);
    assert_ne!(actual, frames(&TREE.replace("var(--size)", "14px")));
    assert_ne!(
        actual,
        frames(&TREE.replace(
            "\"calc(var(--local) * 1px + 2px)\"",
            "`calc(${x} * 1px + 2px)`"
        ))
    );
}

pub(super) fn publish(root: &Path) {
    index(&prepare(
        &root.join("scoped"),
        &data_manifest(&[], false),
        TREE,
        true,
    ));
    std::fs::write(
        root.join("engine.json"),
        serde_json::to_vec(&frames(TREE)).unwrap(),
    )
    .unwrap();
}
