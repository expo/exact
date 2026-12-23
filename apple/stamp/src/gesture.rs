use crate::classify::uses_any_prop;
use exact_core_plan::presentation;
pub use exact_core_plan::presentation::has_gesture;
use exact_plan::{EventKind, Plan};
use exact_schema::PropId::{HeightDragFor, ReorderFor, ReorderGroup, TransformDragFor};

pub fn needs_reorder(plan: &Plan) -> bool {
    plan.handlers
        .iter()
        .any(|h| h.event == EventKind::Reorderdrop)
        || uses_any_prop(plan, &[ReorderFor, ReorderGroup])
}

/// A named drag handle needs the bridge even when it has no gesture program of its own.
pub fn needs_gesture_bridge(plan: &Plan) -> bool {
    plan.nodes
        .iter()
        .any(|node| presentation::may_have_gesture(plan, &node))
        || needs_reorder(plan)
        || uses_any_prop(plan, &[TransformDragFor, HeightDragFor])
}
