//! The options of a `select`: where they stand, their headings, and the two lines one can have.
use crate::{err, LowerError};
use contract_syntax::{Attr, Expr, Node, Span, TemplatePart};

/// HTML's content model for a menu, which every host reads: a `select` holds `option`s and
/// `optgroup`s, and an `optgroup` holds `option`s. Each holds them directly, or through `for`,
/// `if` and `match`, which are not elements.
pub(crate) fn check_nesting(tag: &str, parent: Option<&str>, span: Span) -> Result<(), LowerError> {
    let message = match (tag, parent) {
        ("option", Some("select" | "optgroup")) | ("optgroup", Some("select")) => return Ok(()),
        ("optgroup", Some("optgroup")) => {
            "an `optgroup` holds no other `optgroup`: put both directly in the `select`".into()
        }
        ("option" | "optgroup", _) => format!("`{tag}` belongs in a `select`"),
        (_, Some("select")) => format!("a `select` holds `option`s and `optgroup`s, not `{tag}`"),
        (_, Some("optgroup")) => format!("an `optgroup` holds `option`s, not `{tag}`"),
        _ => return Ok(()),
    };
    err("lower-option-parent", message, span)
}

/// An `optgroup` has a `label` and no look of its own: the platform draws the heading.
pub(crate) fn check_optgroup(
    tag: &str,
    attrs: &[contract_syntax::Attr],
    span: Span,
) -> Result<(), LowerError> {
    if tag != "optgroup" {
        return Ok(());
    }
    if let Some(a) = attrs.iter().find(|a| {
        !matches!(a.name.as_str(), "label" | "disabled" | "id" | "testId")
            && !a.name.starts_with("data-")
    }) {
        return err(
            "lower-attr-tag",
            format!(
                "`optgroup` takes no `{}`: the platform draws its heading. It takes `label`, `disabled`, `id`, `testId` and `data-*`",
                a.name
            ),
            a.span,
        );
    }
    if !attrs.iter().any(|a| a.name == "label") {
        return err(
            "lower-attr-value",
            "`optgroup` needs a `label`, the heading over its options: `optgroup label=\"Installed\":`",
            span,
        );
    }
    Ok(())
}

/// The text of an `option` that holds one `text` or two, and whether it has two. A line break
/// between them, which HTML shows as a space, tells a native menu where the second line begins.
pub(crate) fn held_text(
    tag: &str,
    positional: &[Expr],
    attrs: &[Attr],
    children: &[Node],
    span: Span,
) -> Result<Option<(Expr, bool)>, LowerError> {
    if tag != "option" {
        return Ok(None);
    }
    let plain = |n: &Node| match n {
        Node::Element {
            tag,
            positional,
            attrs,
            children,
            ..
        } if tag == "text" && positional.len() == 1 && attrs.is_empty() && children.is_empty() => {
            Some(positional[0].clone())
        }
        _ => None,
    };
    let texts = children
        .iter()
        .filter(|n| matches!(n, Node::Element { tag, .. } if tag == "text"))
        .count();
    let lines: Option<Vec<_>> = children.iter().map(plain).collect();
    if texts == 0 || texts == 1 && positional.is_empty() {
        let text = lines.and_then(|mut lines| lines.pop());
        return Ok(text.map(|text| (text, false)));
    }
    let lines = lines.filter(|_| positional.is_empty());
    let Some(Ok([title, line])) = lines.map(<[Expr; 2]>::try_from) else {
        return err(
            "lower-option-text",
            "an `option` holds a string, one `text`, or two: its title and the line under it. The menu draws both, so they take no attributes",
            span,
        );
    };
    if !attrs.iter().any(|a| a.name == "value") {
        return err(
            "lower-option-value",
            "an `option` with two `text`s needs a `value`: without one HTML takes both texts as its value",
            span,
        );
    }
    if let (Expr::Str(title, _), Expr::Str(line, _)) = (&title, &line) {
        return Ok(Some((Expr::Str(format!("{title}\n{line}"), span), true)));
    }
    let parts = vec![
        TemplatePart::Expr(title),
        TemplatePart::Text("\n".into()),
        TemplatePart::Expr(line),
    ];
    Ok(Some((Expr::Template(parts, span), true)))
}
