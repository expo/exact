//! What of its shapes a plan binds to state, for the hosts that link their readers separately.
use super::*;

/// Whether a drawing binds an outline, which its host reads from the scene.
pub fn binds_outlines(plan: &Plan) -> bool {
    (0..plan.nodes.len() as u32).any(|site| has_bound_path(plan, site))
}

/// Whether a drawing binds anything of a shape besides its paint.
pub fn binds_shapes(plan: &Plan) -> bool {
    use StyleId::{StrokeOpacity, StrokeWidth, R};
    let scalar = |b: &exact_plan::BindingsRow| {
        b.kind == BindingKind::Style
            && matches!(StyleId::from_bit(b.id.into()), Some(R | StrokeWidth | StrokeOpacity))
            && matches!(value(plan, b.expr), Value::Bound)
    };
    plan.bindings.iter().any(|b| scalar(&b)) || binds_outlines(plan)
}
