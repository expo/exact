//! `select multiple`: its attributes, and what each option says.

use crate::{err, LowerError};
use contract_syntax::{select_multiple, Attr, Expr, Node, Span};
use std::collections::HashSet;

pub(super) const MULTIPLE_OWNER: &str =
    "`multiple` belongs to `select`, `input type=\"file\"` or `input type=\"email\"`";

/// A `select multiple` has no one value: each option says whether it is chosen, and `change`
/// reports them all.
pub(super) fn check_multiple(attrs: &[Attr]) -> Result<(), LowerError> {
    let find = |name| attrs.iter().find(|a| a.name == name);
    let word = find("multiple").expect("a multiple select");
    if !matches!(word.value, Expr::Bool(true, _)) {
        return err(
            "lower-attr-value",
            "`multiple` on a `select` is the bare word: it decides what `change` carries when the view compiles. Leave it out for a select of one value",
            word.span,
        );
    }
    if let Some(a) = find("value") {
        return err(
            "lower-attr-tag",
            "`select multiple` takes no `value`. Write `selected=` on each `option`",
            a.span,
        );
    }
    if let Some(a) = find("input") {
        return err(
            "lower-attr-tag",
            "`select multiple` takes no `input`. Write `change=`, which hands its action the chosen values as a `string[]`",
            a.span,
        );
    }
    if find("change").is_none() {
        return err(
            "lower-attr-tag",
            "`select multiple` needs `change=` with an action that takes the chosen values, a `string[]`",
            word.span,
        );
    }
    Ok(())
}

/// The options of a `select`, written out or inside `optgroup`, `for`, `if` and `match`. Each
/// option of a `select multiple` says whether it is chosen, and two in one list never share a
/// literal value, which `change` could not tell apart. An option of any other `select` has no
/// `selected`.
pub(crate) fn check_options(
    tag: &str,
    attrs: &[Attr],
    children: &[Node],
) -> Result<(), LowerError> {
    if tag != "select" {
        return Ok(());
    }
    check_list(select_multiple(tag, attrs), children, &mut HashSet::new())
}

fn check_list<'a>(
    multiple: bool,
    siblings: &'a [Node],
    values: &mut HashSet<&'a str>,
) -> Result<(), LowerError> {
    for node in siblings {
        match node {
            Node::Element { tag, children, .. } if tag == "optgroup" => {
                check_list(multiple, children, values)?;
            }
            Node::Element {
                tag,
                positional,
                attrs,
                span,
                ..
            } if tag == "option" => check_option(multiple, positional, attrs, *span, values)?,
            // Two arms of a condition never show together.
            _ => {
                for list in node.child_lists() {
                    check_list(multiple, list, &mut HashSet::new())?;
                }
            }
        }
    }
    Ok(())
}

fn check_option<'a>(
    multiple: bool,
    positional: &'a [Expr],
    attrs: &'a [Attr],
    span: Span,
    values: &mut HashSet<&'a str>,
) -> Result<(), LowerError> {
    let find = |name| attrs.iter().find(|a| a.name == name);
    match (multiple, find("selected")) {
        (false, None) => return Ok(()),
        (false, Some(a)) => {
            return err(
                "lower-attr-tag",
                "`selected` belongs to an `option` of `select multiple`. This `select` names its chosen option in `value=`",
                a.span,
            )
        }
        (true, None) => {
            return err(
                "lower-attr-tag",
                "an `option` of `select multiple` needs `selected=`, a bool that says whether it is chosen",
                span,
            )
        }
        (true, Some(_)) => {}
    }
    // Without a `value`, an option's value is its text.
    match find("value").map(|a| &a.value).or(positional.first()) {
        Some(Expr::Str(value, at)) if !values.insert(value) => err(
            "lower-attr-value",
            format!("two options of this `select multiple` have the value \"{value}\". Give each its own `value`; their labels can be the same"),
            *at,
        ),
        _ => Ok(()),
    }
}
