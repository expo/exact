//! Optional tables have different numbers in different products.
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
    *header += ROW;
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
    *swift += include_str!("../../../hover/HoverPaint.swift");
}
