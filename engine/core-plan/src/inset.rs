//! Rectangular clips on UIKit controls share the Contract shape grammar.
use crate::sites::{node_bindings, BindingKey};
use exact_plan::{NodesRow, Plan};
use exact_schema::StyleId;

#[allow(dead_code)]
#[path = "../../../kernel/style/src/shape.rs"]
mod shape;
use shape::{BasicShape, ShapeLength, ShapeOutside};

fn edges(css: &str) -> Option<[ShapeLength; 4]> {
    if !css.trim_start().get(..6)?.eq_ignore_ascii_case("inset(") {
        return None;
    }
    match *ShapeOutside::parse(css)?.shape() {
        BasicShape::Inset {
            edges,
            radius: ShapeLength::Px(0.0) | ShapeLength::Percent(0.0),
        } => Some(edges),
        _ => None,
    }
}

pub(crate) fn supported(css: &str) -> bool {
    css.trim().eq_ignore_ascii_case("none") || edges(css).is_some()
}

/// Top, right, bottom and left, with one bit per percentage.
pub fn clip(plan: &Plan, node: &NodesRow) -> Option<([f32; 4], u32)> {
    let binding = node_bindings(plan, node)
        .filter(|b| b.is_style(StyleId::ClipPath))
        .last()?;
    let edges = edges(binding.direct_text(plan)?)?;
    let mut percent = 0;
    let values = core::array::from_fn(|i| match edges[i] {
        ShapeLength::Px(value) => value,
        ShapeLength::Percent(value) => {
            percent |= 1 << i;
            value
        }
    });
    Some((values, percent))
}

/// Select the admission row even when every clip is explicitly cleared.
pub fn inset_clip(plan: &Plan) -> bool {
    plan.nodes.iter().any(|node| {
        !crate::sites::svg_part(&node)
            && node_bindings(plan, &node).any(|b| b.is_style(StyleId::ClipPath))
    })
}
