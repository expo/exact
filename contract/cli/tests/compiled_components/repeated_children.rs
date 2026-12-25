//! Pages whose component draws its `children` twice.

use super::{boot, snap_tree};

/// `Frame` draws its fill twice, and `Save` needs a copy of its action for each place. The
/// fill beside it keeps the style, the bounds and the label of each place, as it does
/// inline, and a page the expansion refuses is refused.
#[test]
fn a_fill_drawn_twice_keeps_what_each_place_gives_it() {
    let twice = "children\n      children";
    let styled = "with style(color=\"#112233\"):\n        children\n      children";
    let merged = "row a11y-merge=true:\n        children\n      children";
    for (places, fill, refusal) in [
        (styled, "Tag(name=\"x\")", None),
        (styled, "text \"x\"", None),
        (merged, "Save(done=add)", None),
        (twice, "Box():\n          Scrolls(done=add)", None),
        (
            twice,
            "scroll:\n          text \"long\"",
            Some("lower-scroll-unbounded"),
        ),
    ] {
        let src = format!(
            r#"component App:
  state count = 0
  action add:
    count = count + 1
  view:
    row height=90:
      Frame():
        Save(done=add)
      Frame():
        {fill}
      Frame():
        text "plain"

component Frame:
  slot
  state taps = 0
  action tap:
    taps = taps + 1
  view:
    column:
      button `${{taps}}` press=tap
      {places}

component Save(done: action):
  action send:
    done()
  view:
    row role="group" aria-label="save":
      button "Save" press=send

component Tag(name: string):
  view:
    row:
      text name

component Box:
  slot
  view:
    column height=90:
      children

component Scrolls(done: action):
  action send:
    done()
  view:
    scroll role="group" aria-label="s":
      button "Save" press=send
"#
        );
        let [shared, inline] =
            [contract::compile(&src), contract::compile_inline(&src)].map(|plan| {
                plan.map(|plan| snap_tree(&boot(plan.redecode().unwrap()).unwrap()))
                    .map_err(|e| e.id)
            });
        assert_eq!(shared, inline, "{fill} in {places}");
        assert_eq!(shared.err().as_deref(), refusal, "{fill} in {places}");
    }
}

/// A merged label includes the text of `children`, which only the caller has.
pub const MERGED: &str = r#"component App:
  state n = 0
  action go:
    n = n + 1
  view:
    column:
      Merged(go=go, id="a"):
        text "A"
      Merged(go=go, id="b"):
        text `${n}`
component Merged(go: action, id: string):
  slot
  view:
    button appearance="none" a11y-merge=true press=go testId=id:
      text "Item"
      children
test "names":
  expect name "a" == "Item, A"
  expect name "b" == "Item, 0"
  tap "a"
  expect name "b" == "Item, 1"
"#;

/// A shared component bounds a `scroll` among its `children` as the same boxes do in place.
#[test]
fn a_scroll_among_children_is_bounded_by_the_boxes_of_the_component() {
    let unbounded = Some("lower-scroll-unbounded");
    let inner = "\ncomponent Inner:\n  slot\n  view:\n    column min-height=0:\n      children\n";
    for (panel, refusal) in [
        ("column height=300:\n      children", None),
        ("column class=Tall:\n      children", None),
        ("column height=300:\n      Inner():\n        children", None),
        // A row bounds one place, and a column with a height the other.
        (
            "column height=300:\n      row:\n        children\n      children",
            None,
        ),
        ("column:\n      children", unbounded),
        ("column:\n      Inner():\n        children", unbounded),
        (
            "column height=300:\n      column flex-shrink=0:\n        children\n      children",
            unbounded,
        ),
        // The caller bounds a column that can shrink.
        ("column min-height=0:\n      children", None),
    ] {
        let calls = "        Panel():\n          scroll:\n            text \"long\"\n".repeat(2);
        let src = format!(
            "style Tall:\n  height=300\ncomponent App:\n  view:\n    column:\n      column height=600:\n{calls}component Panel:\n  slot\n  view:\n    {panel}\n{inner}"
        );
        let shared = contract::compile(&src);
        let inline = contract::compile_inline(&src).map_err(|e| e.id);
        assert_eq!(inline.err().as_deref(), refusal, "{panel}");
        match shared {
            Ok(plan) => assert_eq!((refusal, plan.component_uses.is_empty()), (None, false)),
            Err(e) => assert_eq!(Some(e.id.as_ref()), refusal, "{panel}"),
        }
    }
}

/// Eight uses let the checker keep a component shared. A component that draws no `children`
/// drops them there too.
#[test]
fn children_that_a_component_drops_compile_at_any_number_of_uses() {
    for uses in [3, 8, 20] {
        let calls = "      Fold():\n        Discard():\n          Ask()\n".repeat(uses);
        let src = format!(
            "component App:
  view:
    column:
{calls}component Fold:
  slot
  view:
    column:
      children
component Discard:
  slot
  view:
    text \"kept\"
component Ask:
  view:
    text \"dropped\"
"
        );
        let [shared, inline] =
            [contract::compile(&src), contract::compile_inline(&src)].map(|plan| {
                let plan = plan.unwrap_or_else(|e| panic!("{uses} uses: {e}"));
                snap_tree(&boot(plan.redecode().unwrap()).unwrap())
            });
        assert_eq!(shared, inline, "{uses} uses");
    }
}
