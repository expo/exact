//! A declaration that reads a colour some mode or dial changes, as each mode has it.
use super::{set, theme_batch, Roles};
use crate::{Declaration, StyleValue};
use exact_core_plan::{modes, BindingKey};
use exact_kernel_style::{style::theme, StyleId};
use exact_plan::{BindingsRow, Plan, Value};

/// Whether a box keeps the token of this colour and resolves it in its mode. A text inherits its
/// colour as a token, so that each box below reads its own mode's, and a line has the colour of the
/// box that draws it.
fn names_token(binding: &BindingsRow) -> bool {
    binding.is_style(StyleId::TextColor) || binding.is_style(StyleId::TextDecorationColor)
}

/// `declared` is the default mode's answer, and `read` the tokens it came from. `None` where
/// the engine cannot carry a value for each mode.
pub(super) fn vary(
    plan: &Plan,
    binding: &BindingsRow,
    value: &Value,
    allow_roles: Roles,
    declared: Declaration,
    read: &[Box<str>],
) -> Option<Declaration> {
    if !read.iter().any(|name| modes::token(plan, name).is_some()) {
        return Some(declared);
    }
    let mut values = vec![declared];
    #[cfg(exact_dials)]
    let mut dials = Vec::new();
    #[cfg(exact_dials)]
    let follows = !names_token(binding) && super::dials::any(plan, read);
    #[cfg(exact_dials)]
    if follows {
        values.clear();
    }
    let mut tuples = Vec::new();
    let mut by = Vec::new();
    for tuple in modes::tuples(plan) {
        if tuples.len() <= tuple {
            tuples.resize(tuple + 1, None);
        }
        let at = match tuples[tuple] {
            Some(at) => at,
            None => {
                let parse = || set(plan, binding, value, allow_roles);
                #[cfg(exact_dials)]
                if follows {
                    let (declaration, dial) =
                        super::dials::vary(plan, binding, value, tuple, parse)?;
                    let known = (values.iter().zip(&dials))
                        .position(|known| known == (&declaration, &dial));
                    let at = known.unwrap_or(values.len());
                    if known.is_none() {
                        values.push(declaration);
                        dials.push(dial);
                    }
                    by.push(*tuples[tuple].insert(at as u8));
                    continue;
                }
                let declaration = theme_batch::at(plan, tuple, Default::default(), parse)?;
                let known = values.iter().position(|v| *v == declaration);
                let at = known.unwrap_or(values.len());
                if known.is_none() {
                    values.push(declaration);
                }
                *tuples[tuple].insert(at as u8)
            }
        };
        by.push(at);
    }
    if names_token(binding) {
        let row = modes::token(plan, value.as_str()?.trim())?;
        // The scene has no place for the role of a line's colour.
        let role_free = |text| {
            let ink = super::parse_with_roles(plan, &modes::INK, &Value::str(text), Roles::Scene);
            ink.is_some_and(|ink| {
                let role = |d: &_| matches!(d, Declaration::Set(StyleValue::ColorRole(_)));
                !ink.in_modes().iter().any(role)
            })
        };
        let token = &plan.theme[usize::from(row) - 1];
        if !binding.is_style(StyleId::TextColor) && !modes::slices(plan, token).all(role_free) {
            return None;
        }
        let mut role = false;
        for value in &values {
            match value {
                Declaration::Set(StyleValue::ColorRole(_)) => role = true,
                #[cfg(any(not(exact_core_product), exact_platform_paint))]
                Declaration::Set(StyleValue::PlatformColor(..)) => {}
                Declaration::Set(StyleValue::Color(_) | StyleValue::ColorPair(_)) => {}
                _ => return None,
            }
        }
        return Some(Declaration::Set(StyleValue::ModeColor(row, role)));
    }
    if values.iter().any(|value| {
        matches!(
            value,
            Declaration::Set(_) | Declaration::Invalid(_) | Declaration::MalformedHeight
        )
    }) {
        return None;
    }
    #[cfg(exact_dials)]
    if follows {
        let dials = dials.into_iter().enumerate().filter_map(|(at, dial)| {
            let value = at as u8;
            dial.map(|dial| exact_core_plan::dials::Dialed { value, ..dial })
        });
        return Some(modes::Moded::dialed(&by, values, dials.collect()));
    }
    Some(match values.len() {
        1 => values.remove(0),
        _ => modes::Moded::declare(&by, values),
    })
}

/// What a generated arm checks before it answers with colours that modes or a dial change.
pub(crate) fn guard(plan: &Plan, binding: &BindingsRow, value: &Value) -> String {
    // A scene that carries pairs reads the accent where another keeps the role.
    let (_, read) = theme::recorded(|| {
        [Roles::Scene, Roles::pairs(false)].map(|roles| set(plan, binding, value, roles))
    });
    let mut guard = String::new();
    for name in read {
        let Some(row) = modes::token(plan, &name) else {
            continue;
        };
        let row = &plan.theme[usize::from(row) - 1];
        let values: Vec<_> = modes::slices(plan, row).collect();
        guard.push_str(&format!(
            " && exact_core_plan::modes::has_values(p, {name:?}, &{values:?})"
        ));
    }
    guard
}
