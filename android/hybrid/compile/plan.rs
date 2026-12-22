//! Read the compiled plan and select the Android child-list format.
use exact_core_plan::{
    binding_closed_values, closed_string_words, node_bindings,
    paint::PaintValue,
    vocab::{button_policy, material, outside_paint_order, NodeType, PropId, StyleId},
    BindingKey, Declaration, Mounts, StyleValue,
};
use exact_plan::{BindingsRow, NodesRow, Plan, Value};
use std::path::Path;

pub fn read_plan(path: &Path) -> crate::Result<Plan> {
    let bytes = std::fs::read(path).map_err(|e| format!("read plan {}: {e}", path.display()))?;
    Plan::decode(&bytes).map_err(|e| format!("decode plan {}: {e}", path.display()))
}

/// The root never receives a rank. Follow component calls and slot fills to
/// find the sites that can be children, including compiler-positioned lists.
pub fn needs_child_order(plan: &Plan) -> bool {
    let mut selected = false;
    Mounts::new(plan, &mut Default::default()).visit_child_sites(|child, parent, _| {
        if !selected {
            selected = can_rank(plan, &plan.node(child), &plan.node(parent));
        }
    });
    selected
}

/// The compiled halves of a host pack can come from separate builds.
pub(crate) fn check_child_order(
    dex: &std::collections::HashSet<String>,
    exports: &str,
) -> crate::Result<()> {
    let encoder = crate::verify::export_names(exports).any(|s| s == "EXACT_CHILD_ORDER");
    if encoder != dex.contains("exact.android.ChildOrder") {
        return Err(
            "Android library and DEX disagree on child order. Rebuild both together.".into(),
        );
    }
    Ok(())
}

// An open binding can produce a ranking value on a later turn.
fn possible(plan: &Plan, binding: &BindingsRow, active: impl Fn(&Value) -> bool) -> bool {
    binding_closed_values(plan, binding, |v| (!active(&v)).then_some(())).is_none()
}

fn can_rank(plan: &Plan, node: &NodesRow, parent: &NodesRow) -> bool {
    let Some(kind) = NodeType::from_wire(node.node_type) else {
        return false;
    };
    let bindings = || node_bindings(plan, node);
    // An optional popover can rejoin its siblings when its binding becomes none.
    if outside_paint_order!(
        Some(kind),
        bindings()
            .find(|b| b.is_prop(PropId::SemanticTag))
            .and_then(|b| b.direct_text(plan)),
        bindings().any(|b| b.is_prop(PropId::Popover) && closed_string_words(plan, &b, |_| {})),
    ) {
        return false;
    }
    if kind == NodeType::Canvas {
        return true;
    }
    bindings().any(|b| {
        if b.is_prop(PropId::ImageSource) {
            return possible(plan, &b, |v| {
                v.as_str().is_some_and(|s| s.starts_with("symbol:"))
            });
        }
        if b.is_prop(PropId::BackgroundMaterial) {
            return possible(plan, &b, |v| v.as_str().and_then(material).is_some());
        }
        if kind == NodeType::Control && b.is_prop(PropId::ButtonStyle) {
            let disabled = bindings().any(|d| {
                d.is_prop(PropId::Disabled)
                    && possible(plan, &d, |v| matches!(v, Value::Bool(true)))
            });
            return possible(plan, &b, |v| {
                v.as_str().is_some_and(|s| button_policy(s, disabled))
            });
        }
        use StyleId::*;
        match b.style_id() {
            Some(TintColor) if kind == NodeType::Image => {}
            Some(ZIndex) => {
                // A positioned child already qualifies through PositionType.
                if !node_bindings(plan, parent).any(|d| {
                    d.is_style(Display)
                        && possible(plan, &d, |v| matches!(v.as_str(), Some("flex" | "grid")))
                }) {
                    return false;
                }
            }
            Some(PositionType | Opacity | Translate | Scale | Rotate) => {}
            _ => return false,
        }
        possible(plan, &b, |v| {
            match exact_core_link::parse_style(plan, &b, v) {
                Some(Declaration::Clear | Declaration::Set(StyleValue::Keyword(0))) => false,
                Some(Declaration::Paint(op)) => match op.value {
                    PaintValue::Opacity(bits) => f32::from_bits(bits) < 1.,
                    PaintValue::None | PaintValue::Index(None) => false,
                    _ => true,
                },
                _ => true,
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ranks_on_mounted_children_select_two_orders() {
        let cases = [
            ("column opacity=0.9", "button \"Count\"", false),
            ("column", "view position=\"static\" opacity=1", false),
            ("column", "view position=\"absolute\"", true),
            ("column", "view position=\"relative\"", true),
            ("view display=\"block\"", "view z-index=2", false),
            ("column", "view z-index=2", true),
            ("column", "view z-index=\"auto\"", false),
            ("column", "view opacity=0.9", true),
            ("column", r#"view popover="auto" opacity=0.9"#, false),
            ("column", r#"view popover="auto" z-index=3"#, false),
            (
                "column",
                r#"view popover=(raised ? some("auto") : none) z-index=3"#,
                true,
            ),
            ("column", "view opacity=(raised ? 1 : 0.9)", true),
            ("column", "button \"OK\" buttonStyle=\"filled\"", false),
            (
                "column",
                "button \"OK\" buttonStyle=\"filled\" disabled=true",
                true,
            ),
            ("column", "view scale=1", true),
            ("column", "view rotate=\"0deg\"", true),
            ("column", "image \"symbol:star\"", true),
            ("column", "image \"assets/photo.png\"", false),
        ];
        for (root, child, selected) in cases {
            let src = format!(
                "component App:\n  state raised = true\n  view:\n    {root}:\n      {child}\n      text \"Next\"\n"
            );
            let plan = contract::compile(&src).unwrap();
            assert_eq!(needs_child_order(&plan), selected, "{root} / {child}");
        }
    }

    #[test]
    fn a_mounted_component_can_supply_a_positioned_child() {
        let plan = contract::compile(
            r#"component App:
  view:
    column:
      Badge()
      text "Next"

component Badge:
  view:
    view position="absolute"
"#,
        )
        .unwrap();
        assert!(needs_child_order(&plan));
    }
}
