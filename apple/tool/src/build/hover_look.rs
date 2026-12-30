//! Optional tables have different numbers in different products.
use super::SwiftFiles;
use exact_plan::{EventKind::Hover, Plan};
use std::path::PathBuf;

pub(super) fn pointer(plan: &Plan) -> bool {
    plan.handlers.iter().any(|h| plan.hover_pointer(h))
}

/// Link the recognizer and report whether it needs an engine receiver.
pub(super) fn link_input(plan: &Plan, reloadable: bool, sources: &mut Vec<PathBuf>) -> bool {
    sources.swift(true, "hover/Hover");
    link_records(plan, reloadable, sources);
    reloadable || crate::selection::listens(plan, Hover)
}

/// An embedded host supplies the recognizer itself.
pub(super) fn link_records(plan: &Plan, reloadable: bool, sources: &mut Vec<PathBuf>) {
    let over = plan.handlers.iter().filter(|h| h.event == Hover);
    let takes_box =
        plan.takes_record(over, 1, |id| {
            plan.action(id).params.iter().last().is_some_and(|param| {
                plan.str(plan.type_(plan.param(param).ty).name) == "HoverEvent"
            })
        });
    sources.swift(reloadable || takes_box, "hover/HoverBox");
    sources.swift(reloadable || pointer(plan), "hover/HoverPointer");
}

pub(super) const ROW: &str = r#"
typedef struct {
    uint32_t node, flags, up, ink_up;
    float opacity, scale_x, scale_y;
    uint32_t bg_light, bg_dark, top_light, top_dark, right_light, right_dark;
    uint32_t bottom_light, bottom_dark, left_light, left_dark, ink_light, ink_dark;
    uint32_t roles, border_roles;
} ExactSceneHoverFeedback;
"#;

pub fn emit(companion: bool, header: &mut String, swift: &mut String) {
    let prefix = if companion { "exact_images" } else { "exact" };
    emit_paint(header, swift);
    *header += &format!(
        "const ExactSceneHoverFeedback *{prefix}_snapshot_hover_look(const void *, uint32_t);\n"
    );
    *swift += &format!(
        r#"
func hoverLook(_ scene: Snapshot, _ id: UInt32) -> ExactSceneHoverFeedback? {{
  {prefix}_snapshot_hover_look(scene.raw, id)?.pointee
}}
"#
    );
}

pub fn emit_paint(header: &mut String, swift: &mut String) {
    *header += ROW;
    *swift +=
        include_str!("../../../hover/HoverPaint.swift").trim_start_matches("import QuartzCore\n");
}
