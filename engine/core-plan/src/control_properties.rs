//! The properties of form controls, sliders and pickers that a host links separately.
use super::*;

/// Whether a select presents its options on an inline wheel.
pub fn select_wheel(plan: &Plan) -> bool {
    binds_property(plan, crate::vocab::PropId::SelectWheel)
}

/// Whether a range can show its track without a thumb.
pub fn slider_thumbless(plan: &Plan) -> bool {
    binds_property(plan, crate::vocab::PropId::SliderThumbless)
}

/// Whether an element limits the text size of what it holds.
pub fn text_size_limit(plan: &Plan) -> bool {
    plan.bindings
        .iter()
        .any(|b| b.is_style(vocab::StyleId::MaxTextSize))
}

/// Whether a text draws its lines in a colour of their own or its underline at a distance.
pub fn decoration_ink(plan: &Plan) -> bool {
    use vocab::StyleId::{TextDecorationColor, TextUnderlineOffset};
    (plan.bindings.iter())
        .any(|b| b.is_style(TextDecorationColor) || b.is_style(TextUnderlineOffset))
}

/// Whether a slider limits selection independently of its track.
pub fn slider_limits(plan: &Plan) -> bool {
    binds_property(plan, crate::vocab::PropId::EnabledMin)
        || binds_property(plan, crate::vocab::PropId::EnabledMax)
}

/// Whether a slider's fill starts at a neutral value.
pub fn slider_neutral(plan: &Plan) -> bool {
    binds_property(plan, crate::vocab::PropId::NeutralValue)
}

/// Whether the app presents several days in an inline calendar.
pub fn multiple_dates(plan: &Plan) -> bool {
    multiple_control(plan, exact_core::layout_seam::LayoutKind::Date)
}

/// Whether a search field has removable options.
pub fn search_tokens(plan: &Plan) -> bool {
    multiple_control(plan, exact_core::layout_seam::LayoutKind::Select)
}

fn multiple_control(plan: &Plan, kind: exact_core::layout_seam::LayoutKind) -> bool {
    plan.nodes.iter().any(|n| {
        n.bindings
            .iter()
            .any(|id| plan.binding(id).is_prop(crate::vocab::PropId::Multiple))
            && sites::form_control(plan, &n) == Some(kind)
    })
}

/// Whether a file input can take a whole folder.
pub fn folder_input(plan: &Plan) -> bool {
    plan.nodes.iter().any(|node| takes_folder(plan, &node))
}

/// Whether `node` is a file input that can take a whole folder.
pub fn takes_folder(plan: &Plan, node: &exact_plan::NodesRow) -> bool {
    file_input(plan, node)
        && node_bindings(plan, node).any(|b| {
            b.is_prop(crate::vocab::PropId::Webkitdirectory)
                && exact_plan::bytecode::can_be_true(&plan.code_at(b.expr))
        })
}

/// Whether a file input has an `accept` that the app computes.
pub fn computed_accept(plan: &Plan) -> bool {
    plan.bindings.iter().any(|b| {
        b.is_prop(crate::vocab::PropId::Accept)
            && exact_plan::bytecode::computes_string(&plan.code_at(b.expr))
    })
}

/// Only a wildcard returned by a computed list selects the optional system photo picker.
/// A string used to test a condition says nothing about the files offered.
pub fn photo_input(plan: &Plan, node: &exact_plan::NodesRow) -> bool {
    use crate::vocab::PropId;
    use exact_plan::{bytecode, Opcode, StrId};
    let mut photo = false;
    for binding in node_bindings(plan, node) {
        if binding.is_prop(PropId::Webkitdirectory)
            && plan.code_at(binding.expr) == [Opcode::Bool as u8, 1, Opcode::Return as u8]
        {
            return false;
        }
        if binding.is_prop(PropId::Accept) && binding.direct_text(plan).is_none() {
            let code = plan.code_at(binding.expr);
            let mut ops = bytecode::instructions(&code).flatten().peekable();
            while let Some(op) = ops.next() {
                if op.op == Opcode::Str {
                    let token = plan.str(StrId(op.args[0] as u32)).trim();
                    photo |= (token.eq_ignore_ascii_case("image/*")
                        || token.eq_ignore_ascii_case("video/*"))
                        && ops.peek().is_some_and(|next| {
                            bytecode::returns_value(&code, next.pc) == Some(true)
                        });
                }
            }
        }
    }
    photo
}

pub fn photo_inputs(plan: &Plan) -> bool {
    file_inputs(plan).any(|id| photo_input(plan, &plan.node(id)))
}

/// Whether a date picker limits selection to the listed days.
pub fn list_only(plan: &Plan) -> bool {
    binds_property(plan, crate::vocab::PropId::ListOnly)
}

/// The control that presents a datalist.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SuggestionKind {
    Range,
    Text,
    Date,
    Picker,
}

pub fn suggests(plan: &Plan, kind: SuggestionKind) -> bool {
    use crate::vocab::PropId;
    use exact_core::layout_seam::LayoutKind;
    plan.nodes.iter().any(|n| {
        if !n
            .bindings
            .iter()
            .any(|id| plan.binding(id).is_prop(PropId::List))
        {
            return false;
        }
        let presenter = match sites::form_control(plan, &n) {
            Some(LayoutKind::Range) => SuggestionKind::Range,
            Some(LayoutKind::Date) => SuggestionKind::Date,
            _ if n.node_type == exact_schema::NodeType::Control as u8
                || literal_text(plan, &n, PropId::Type)
                    .is_some_and(|v| v.eq_ignore_ascii_case("color")) =>
            {
                SuggestionKind::Picker
            }
            _ => SuggestionKind::Text,
        };
        presenter == kind
    })
}
