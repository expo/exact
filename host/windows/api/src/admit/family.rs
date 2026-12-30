//! Which font families the Windows painter draws.
use exact_kernel_style::{style::theme::typeface, StyleValue};
use exact_plan::{FamiliesId, Plan, StackMemberKind, Value};
use exact_schema::StyleId;

/// Whether a `font-family` value is drawn in the font it asks for. A literal is a stack of the
/// plan (LLP 1019 D1). One read through a derive is still the text that was written.
pub(super) fn draws_family(plan: &Plan, value: &Value) -> bool {
    use StackMemberKind::{SansSerif, SystemUi, UiRounded, UiSansSerif};
    // The plan starts with one stack for each generic family. The painter draws a longer list
    // in the system font, unless the app packs a font.
    let system = |kind| matches!(kind, SystemUi | UiSansSerif | SansSerif | UiRounded);
    let packed = |id: FamiliesId| plan.familie(id).faces.len != 0;
    let drawn = |id: usize| {
        let stack = plan.stacks.get(id);
        let first = stack.and_then(|stack| stack.members.iter().next());
        let first = first.map(|id| plan.stack_member(id));
        id < 8 || first.is_some_and(|m| system(m.kind) || m.family.is_some_and(packed))
    };
    if let Value::Number(n) = value {
        return drawn(*n as usize);
    }
    // No value and a CSS-wide word both leave the default font.
    let Some(text) = value.as_str().map(str::trim) else {
        return true;
    };
    // A design's token of kind 6 is a family. One of kind 5 is a `font` that can name one.
    let mut theme = plan.theme.iter();
    let token = theme.find(|row| matches!(row.kind, 5 | 6) && plan.str(row.name) == text);
    let family = match token {
        Some(row) if row.kind == 5 => typeface::parts(plan.str(row.value)).and_then(|p| p.family),
        Some(row) => Some(plan.str(row.value)),
        None => Some(text),
    };
    let word = |word: &&str| text.eq_ignore_ascii_case(word);
    StyleValue::text_unsets(text, StyleId::FontFamily)
        || ["initial", "revert", "revert-layer"].iter().any(word)
        || family
            .and_then(|family| exact_core_link::font_stack(plan, family.trim()))
            .is_some_and(|id| drawn(id.into()))
}
