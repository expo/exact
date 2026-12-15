use exact_core_plan::presentation;
pub use exact_core_plan::presentation::has_gesture;
use exact_plan::{BindingKind, EventKind, Plan};

/// A named drag handle needs the bridge even when it has no gesture program of its own.
pub fn needs_gesture_bridge(plan: &Plan) -> bool {
    use exact_schema::PropId::{self, HeightDragFor, ReorderFor, ReorderGroup, TransformDragFor};
    plan.nodes
        .iter()
        .any(|node| presentation::may_have_gesture(plan, &node))
        || plan
            .handlers
            .iter()
            .any(|h| h.event == EventKind::Reorderdrop)
        || plan.bindings.iter().any(|b| {
            b.kind == BindingKind::Prop
                && matches!(
                    PropId::from_wire(b.id),
                    Some(ReorderFor | ReorderGroup | TransformDragFor | HeightDragFor)
                )
        })
}
