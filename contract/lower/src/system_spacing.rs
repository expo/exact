//! `-exact-system`, the distances of SwiftUI's own stacks and padding
//! (`exact_schema::spacing`): where an author can write it, and its padding as the number.
use super::{err, Attr, Expr, LowerError, Span};
use contract_syntax::TemplatePart;
use exact_kernel_style::spacing::{NAME, PADDING};

fn is_gap(name: &str) -> bool {
    matches!(name, "gap" | "row-gap" | "column-gap")
}

/// Every literal that `value` can be is one of `words`.
fn only(value: &Expr, words: &[&str]) -> bool {
    super::shorthands::literals(value)
        .is_some_and(|all| all.iter().all(|(text, _)| words.contains(&text.trim())))
}

/// The system's padding is the same on every Apple host and at every text size, so the plan
/// holds the number. Its gap depends on the boxes, so layout reads the word.
pub(crate) fn lower(
    tag: &str,
    attrs: &[Attr],
    site: Option<&mut Option<Span>>,
) -> Result<Option<Vec<Attr>>, LowerError> {
    let mut settled = None;
    let (mut first, mut gap) = (None, None);
    for (at, attr) in attrs.iter().enumerate() {
        let padding = attr.name.starts_with("padding");
        if !(padding || is_gap(&attr.name)) {
            continue;
        }
        let mut value = attr.value.clone();
        if settle(&mut value, padding)? {
            settled.get_or_insert_with(|| attrs.to_vec())[at].value = value;
            first.get_or_insert(attr.span);
            gap = gap.or(Some(attr).filter(|_| !padding));
        }
    }
    if let (Some(site), Some(first)) = (site, first) {
        site.get_or_insert(first);
    }
    if let Some(gap) = gap {
        let last = |name: &str| attrs.iter().rfind(|a| a.name == name).map(|a| &a.value);
        let flex = last("display").map_or(matches!(tag, "column" | "row"), |value| {
            only(value, &["flex", "inline-flex", "none"])
        });
        // A row uses the box gap on both axes. A column needs the edges of
        // adjacent children, which are only known here for a single line.
        let row = last("flex-direction")
            .map_or(tag == "row", |value| only(value, &["row", "row-reverse"]));
        let one_line = last("flex-wrap").is_none_or(|value| only(value, &["nowrap"]));
        if !flex || last("flex-flow").is_some() || !(row || one_line) {
            return err(
                "lower-attr-value",
                format!("Use `{}=\"{NAME}\"` on a row or a single-line column. Set `flex-direction` and `flex-wrap` separately, or write a numeric gap.", gap.name),
                gap.span,
            );
        }
    }
    Ok(settled)
}

/// Write each result that `value` can have as the plan holds it: a padding as the number, and a
/// gap as the bare word. The answer is whether one of them asks for the system's distance.
fn settle(value: &mut Expr, padding: bool) -> Result<bool, LowerError> {
    let asks = |text: &str| text.split_ascii_whitespace().any(|word| word == NAME);
    Ok(match value {
        Expr::Str(text, span) if padding && text.trim() == NAME => {
            *value = Expr::Number(PADDING, *span);
            true
        }
        Expr::Str(text, _) if asks(text) => {
            let sides = text.split_ascii_whitespace().map(|word| match word {
                NAME if padding => format!("{PADDING}px"),
                word => word.into(),
            });
            *text = sides.collect::<Vec<_>>().join(" ");
            true
        }
        Expr::Template(parts, span) => {
            let holds = |part: &TemplatePart| matches!(part, TemplatePart::Text(t) if asks(t));
            if parts.iter().any(holds) {
                let side = if padding { "padding-block" } else { "row-gap" };
                return err(
                    "lower-attr-value",
                    format!("`{NAME}` cannot stand in a template. Give it an attribute of its own: `{side}=\"{NAME}\"`"),
                    *span,
                );
            }
            false
        }
        Expr::Ternary(_, yes, no, _)
        | Expr::Match {
            some: yes,
            none: no,
            ..
        } => settle(yes, padding)? | settle(no, padding)?,
        Expr::EnumMatch { arms, .. } => {
            let mut any = false;
            for arm in arms {
                any |= settle(&mut arm.body, padding)?;
            }
            any
        }
        Expr::Let { body, .. } | Expr::Typed(body, _, _) => settle(body, padding)?,
        _ => false,
    })
}
