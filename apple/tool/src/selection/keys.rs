use super::{fields, listens, literal_string, names_role};
use exact_core_plan::{handles, native_tables::listeners, node_bindings, BindingKey};
use exact_plan::{EventKind, Plan};
use exact_schema::PropId;

/// An ordinary separator uses the accessibility presenter. Its adjustment
/// needs the key route too when the handler can stop propagation.
pub(crate) fn window_keys(plan: &Plan) -> bool {
    listeners(plan, EventKind::Keycapture).next().is_some()
        || listeners(plan, EventKind::Key).any(|(_, node)| {
            !node_bindings(plan, &node).any(|b| {
                b.is_prop(PropId::AccessibilityRole)
                    && literal_string(plan, b.expr) == Some("separator")
            })
        })
        || (listens(plan, EventKind::Key)
            && exact_core_plan::any_command(plan, |name, _| name == "stopPropagation"))
}

// Keyboard-backed separators have no text editor. Select a key receiver without
// bringing in the editing window or field handlers for a standalone divider.
pub(crate) fn separator_keys(plan: &Plan) -> bool {
    listeners(plan, EventKind::Key).any(|(_, node)| {
        node_bindings(plan, &node).any(|b| {
            b.is_prop(PropId::AccessibilityRole) && names_role(plan, b.expr, &["separator"])
        })
    })
}

pub(crate) fn next_on_pad(plan: &Plan) -> bool {
    use exact_apple_stamp::popovers::{all_closed_words, last_prop};

    let may_be = |binding: Option<exact_plan::BindingsRow>, values: &[&str]| {
        let Some(b) = binding else { return false };
        let excluded = |s: &str| !values.iter().any(|v| v.eq_ignore_ascii_case(s));
        !all_closed_words(plan, &b, excluded)
    };
    fields::inputs(plan).any(|node| {
        let prop = |id| last_prop(plan, &node, id);
        let mode = || prop(PropId::InputMode).or_else(|| prop(PropId::Type));
        let otp = |token: &str| token.eq_ignore_ascii_case("one-time-code");
        handles(plan, &node, EventKind::Submit)
            && may_be(prop(PropId::EnterKeyHint), &["next"])
            && may_be(mode(), &["numeric", "number", "decimal"])
            && !prop(PropId::Autocomplete)
                .and_then(|b| literal_string(plan, b.expr))
                .is_some_and(|s| s.split_ascii_whitespace().any(otp))
    })
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
