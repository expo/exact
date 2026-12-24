//! Literal role results checked against the schema (LLP 1166.002 D3).
use crate::{err, spelling, LowerError};
use contract_syntax::{Expr, Span};
use exact_kernel_style::ARIA_ROLES;

/// Visit the literal results of a role or ID reference, skipping unknown values.
pub(crate) fn literals<'a, E>(
    value: &'a Expr,
    visit: &mut impl FnMut(&'a str, Span) -> Result<(), E>,
) -> Result<(), E> {
    match value {
        Expr::Ternary(_, yes, no, _)
        | Expr::Match {
            some: yes,
            none: no,
            ..
        } => {
            literals(yes, visit)?;
            literals(no, visit)
        }
        Expr::Let { body, .. } => literals(body, visit),
        Expr::Str(text, span) => visit(text, *span),
        _ => Ok(()),
    }
}

pub(crate) fn check(value: &Expr) -> Result<(), LowerError> {
    literals(value, &mut |text, span| {
        let known = |word: &str| {
            ARIA_ROLES
                .iter()
                .any(|role| role.eq_ignore_ascii_case(word))
        };
        // An empty role is no role, as in HTML: one arm of a computed role.
        if text.trim().is_empty() || text.split_ascii_whitespace().any(known) {
            return Ok(());
        }
        const ABSTRACT: &[&str] = &[
            "command",
            "composite",
            "input",
            "landmark",
            "range",
            "roletype",
            "section",
            "sectionhead",
            "select",
            "structure",
            "widget",
            "window",
        ];
        if let Some(role) = text
            .split_ascii_whitespace()
            .find(|word| ABSTRACT.iter().any(|role| role.eq_ignore_ascii_case(word)))
        {
            return err("lower-unknown-role", format!("`role=\"{text}\"`: `{role}` is an abstract role; ARIA forbids authors to write an abstract role"), span);
        }
        let lower = text.to_ascii_lowercase();
        let hint = spelling::similar_in(lower.split_ascii_whitespace(), |word| {
            ARIA_ROLES.contains(&word)
        })
        .map(|role| format!("; did you mean `{role}`?"))
        .unwrap_or_default();
        err(
            "lower-unknown-role",
            format!("`role=\"{text}\"` has no concrete ARIA role{hint}"),
            span,
        )
    })
}
