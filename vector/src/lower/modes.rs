//! Colour tokens that a mode changes. The engine publishes such a colour, as it does one bound to state.

use super::*;

/// What each mode gives the colour token `name`, if a mode changes it.
fn values<'a>(plan: &'a Plan, name: &str) -> Option<impl Iterator<Item = &'a str>> {
    let token = plan.theme.iter().find(|t| t.kind == 0 && t.slices.len != 0 && plan.str(t.name) == name)?;
    let slices = token.slices.start as usize..(token.slices.start + token.slices.len) as usize;
    Some(slices.map(|at| plan.str(plan.theme_slices[at].value)))
}

fn plain(value: &str) -> bool {
    matches!(parse_color_value(value), Some(ParsedColor::Fixed(_) | ParsedColor::LightDark(..)))
}

/// Whether a mode changes `name`, and a drawing can take each of its colours.
pub(super) fn published(plan: &Plan, name: &str) -> bool {
    values(plan, name).is_some_and(|mut values| values.all(plain))
}

/// The first colour a mode gives `name` that a drawing cannot take.
pub(super) fn refused<'a>(plan: &'a Plan, name: &str) -> Option<&'a str> {
    values(plan, name)?.find(|value| !plain(value))
}
