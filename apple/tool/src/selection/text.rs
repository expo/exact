//! What a plan's texts need beyond a plain label.

use super::{grouped_labels, literal_string, node_styles, selects_style};
use exact_apple_stamp::classify::has_heading;
use exact_core_plan::BindingKey;
use exact_plan::Plan;
use exact_schema::{NodeType, PropId, StyleId};

/// The worker does not use the label's hyphenation or trim its line boxes.
pub fn requires_label_breaks(plan: &Plan) -> bool {
    plan.bindings
        .iter()
        .any(|b| matches!(b.style_id(), Some(StyleId::Hyphens | StyleId::TextBoxTrim)))
}

/// A field's atoms come in the same scene row as a Markdown label's runs.
pub fn markdown_labels(plan: &Plan) -> bool {
    exact_core_plan::field_atoms(plan)
        || plan.nodes.iter().any(|n| {
            n.node_type == NodeType::Text as u8
                && crate::admit::last_prop(plan, &n, PropId::Markup).is_some_and(|b| {
                    literal_string(plan, b.expr).is_none_or(|s| s.eq_ignore_ascii_case("markdown"))
                })
        })
}

pub fn text_decorations(plan: &Plan) -> bool {
    exact_core_plan::native_tables::node_has(plan, NodeType::Text, PropId::Decorations)
}

pub fn numerals(plan: &Plan) -> bool {
    selects_style(plan, |style| style == StyleId::ContentTransition)
}

pub(crate) fn vertical_text(plan: &Plan) -> bool {
    selects_style(plan, |style| style == StyleId::WritingMode)
}

/// Optional typography fields select a separate catalogue; unused styles change no core records.
pub fn typography(plan: &Plan) -> bool {
    // `-exact-system` counts on the line height that a text style gives a label.
    // Each paragraph passes its language with the attributes of its text.
    if markdown_labels(plan)
        || text_decorations(plan)
        || grouped_labels(plan)
        || exact_core_plan::needs_system_spacing(plan)
        || exact_core_plan::text_language(plan)
    {
        return true;
    }
    plan.nodes.iter().any(|n| {
        node_styles(plan, &n).any(|b| {
            exact_scene::uikit_style(b.id.into()).is_some_and(|r| {
                !(r.2 && !b.written && has_heading(plan, &n))
                    && exact_scene::TYPOGRAPHY_STYLES.contains(&r.0)
            })
        })
    })
}

/// Whether a text sets its capitals or how its line is cut.
pub fn face_options(plan: &Plan) -> bool {
    plan.bindings
        .iter()
        .any(|b| b.is_style(StyleId::FontVariantCaps) || b.is_style(StyleId::AllowsTightening))
}
