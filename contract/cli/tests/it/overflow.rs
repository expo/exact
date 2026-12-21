//! Layout boxes keep their authored layout when the host takes over scrolling.
use exact_kernel_style::NodeType;
use exact_plan::NodesId;

#[test]
fn layout_boxes_scroll_on_the_axes_requested_by_the_winning_rows() {
    use exact_scene::{flag, Kind, ScrollExtent};
    let plan = contract::compile(
        r#"style Pane:
  overflow="hidden scroll"

component App:
  view:
    column width=120:
      column testId="vertical" height=40 overflow-y="auto":
        view height=40 flex-shrink=0
        view height=40 flex-shrink=0
      row testId="horizontal" height=40 overflow-x="auto":
        view width=120 height=40 flex-shrink=0
        view width=120 height=40 flex-shrink=0
      view testId="class" class=Pane height=40:
        view height=80
      box testId="override" class=Pane height=40 overflow-y="hidden":
        view height=80
      column testId="clip" height=40 overflow-x="hidden":
        view height=80 flex-shrink=0
      Panel(policy="auto")

component Panel(policy: enum<"auto", "hidden">):
  view:
    box testId="argument" height=40 overflow=policy:
      view height=80
"#,
    )
    .unwrap();
    let (snapshot, scene) = crate::exact_runner::first_scene(plan, 320., 480.);
    // Zero leaves a fitting axis to the host. A hidden axis is capped at the port.
    for (name, size) in [
        ("vertical", (0., 80.)),
        ("horizontal", (240., 0.)),
        ("class", (120., 80.)),
        ("argument", (0., 80.)),
    ] {
        let id = snapshot.find_by_test_id(name).unwrap();
        let node = scene.item(id).unwrap().node;
        assert_eq!(node.kind, Kind::Scroll as u32, "{name}");
        assert_ne!(node.flags & flag::SCROLLS, 0, "{name}");
        assert_eq!((node.width, node.height), (120., 40.), "{name}");
        let extent = scene.row::<ScrollExtent>(id).unwrap().0;
        assert_eq!((extent.width, extent.height), size, "{name}");
    }
    for name in ["override", "clip"] {
        let id = snapshot.find_by_test_id(name).unwrap();
        assert_eq!(
            scene.item(id).unwrap().node.kind,
            Kind::Box as u32,
            "{name}"
        );
        assert!(scene.row::<ScrollExtent>(id).is_none(), "{name}");
    }
}

fn assert_root_view(body: &str) {
    let plan = contract::compile(&format!("component App:\n  view:\n    {body}\n")).unwrap();
    let root = plan.node(NodesId(0));
    assert_eq!(root.node_type, NodeType::View as u8, "{body}");
}

#[test]
fn reversed_overflow_keeps_the_box_layout() {
    for (tag, axis) in [("row", "x"), ("column", "y")] {
        assert_root_view(&format!(
            r#"{tag} overflow-{axis}="auto" flex-direction="{tag}-reverse""#
        ));
    }
}

#[test]
fn overflow_keeps_the_view_that_paints_a_gradient() {
    assert_root_view(
        r#"column overflow-y="auto" background-image="linear-gradient(#ff0000, #0000ff)""#,
    );
}

#[test]
fn overflow_keeps_the_root_view_that_owns_the_window_title() {
    assert_root_view("column overflow-y=\"auto\":\n      head title=\"Scrolling\"");
}

#[test]
fn a_panel_with_computed_display_and_its_flow_child_remain_views() {
    let plan = contract::compile(
        r#"component App:
  state on = true
  view:
    view display=(on ? "block" : "none") overflow="auto":
      view overflow="auto"
"#,
    )
    .unwrap();
    for id in [0, 1] {
        assert_eq!(
            plan.node(NodesId(id)).node_type,
            NodeType::View as u8,
            "{id}"
        );
    }
}

#[test]
fn overflow_keeps_view_only_paint_and_selection() {
    for attr in [
        r#"outline="none""#,
        r#"outline-style="none""#,
        r#"user-select="none""#,
        r#"user-select="text""#,
        r#"rotate="45deg""#,
        r#"-exact-layout-transition="300ms ease""#,
    ] {
        assert_root_view(&format!(r#"view overflow="auto" {attr}"#));
    }
}

#[test]
fn a_glass_group_accepts_a_non_scrolling_overflow_argument() {
    let plan = contract::compile(
        r#"component App:
  view:
    Panel(policy="hidden")

component Panel(policy: enum<"visible", "hidden">):
  view:
    column glassGroup=8 overflow-x=policy
"#,
    )
    .unwrap();
    assert_eq!(plan.node(NodesId(0)).node_type, NodeType::View as u8);
}
