//! The ways into the lowering: one value, every refusal of a value, or its finite leaves.
use super::*;

/// Code `code` as a script expression, or the statements of an action.
pub(crate) fn expr(plan: &Plan, code: Code) -> Checked<String> {
    lower(plan, code, &Scope::default())
}

/// Code `code` as script inside `scope`.
pub(crate) fn lower(plan: &Plan, code: Code, scope: &Scope) -> Checked<String> {
    lower_checked(plan, code, scope, None, &mut false, None).map(|v| v.js)
}

/// Whether a condition in the numeric style `code` can select anything but a number.
pub(crate) fn has_text_arm(
    plan: &Plan,
    code: Code,
    scope: &Scope,
    style: exact_kernel_style::StyleId,
) -> Checked<bool> {
    fn text(value: &Entry) -> bool {
        if let Some((_, yes, no)) = value.choice.as_deref() {
            return text(yes) || text(no);
        }
        match &value.value {
            Some(Value::Number(_)) => false,
            // Bare numeric text takes the property's unit, as a number does.
            Some(known) => known.as_str().is_none_or(|text| {
                let mut input = cssparser::ParserInput::new(text);
                let mut parser = cssparser::Parser::new(&mut input);
                parser.expect_number().is_err() || !parser.is_exhausted()
            }),
            None => value.style_type == Some(StyleType::Text),
        }
    }

    let mut scope = scope.clone().probe();
    // The lowering records the type of each arm only for a numeric style.
    scope.numeric_style = Some(style);
    // The printed value selects its own helpers.
    let helpers = plan.facts.expr_helpers.get();
    let value = lower_checked(plan, code, &scope, None, &mut false, None)?;
    plan.facts.expr_helpers.set(helpers);
    Ok(value.choice.is_some() && text(&value))
}

/// Continue past refused values while retaining the compiled result shape.
#[derive(Debug)]
pub(crate) struct CollectedError {
    pub message: String,
    pub command_pc: Option<usize>,
}

pub(crate) fn collect(plan: &Plan, code: Code, scope: &Scope) -> (String, Vec<String>) {
    let (value, errors) = collect_with_sites(plan, code, scope);
    (
        value,
        errors.into_iter().map(|error| error.message).collect(),
    )
}

pub(crate) fn collect_with_sites(
    plan: &Plan,
    code: Code,
    scope: &Scope,
) -> (String, Vec<CollectedError>) {
    let mut errors = vec![];
    let value = match lower_checked(plan, code, scope, Some(&mut errors), &mut false, None) {
        Ok(value) => value.js,
        Err(why) => {
            errors.push(CollectedError {
                message: why,
                command_pc: None,
            });
            "undefined".into()
        }
    };
    (value, errors)
}

/// Map only the result's finite leaves, leaving its conditions in their original scopes.
/// The flag records whether lowering emitted a potentially throwing helper.
pub(crate) fn finite(
    plan: &Plan,
    code: Code,
    scope: &Scope,
    map: &mut impl FnMut(&Value) -> Checked<String>,
) -> Checked<(String, bool)> {
    finite_eval::finite_lower(plan, code, scope, map)
}
