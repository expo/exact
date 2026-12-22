//! A box placed at its owner's edge by the local inset alternates between
//! zero and the full band whenever that band is nonzero (LLP 1123 D6, D9).
use super::{
    literal,
    width::{last, rows},
};
use crate::{tags, LowerError};
use contract_syntax::{Expr, Node, StyleDecl};
use exact_kernel_style::{
    style::{
        calc::{EnvTerm, Node as Term},
        env::LOCAL_PREFIX,
        Dimension, Edge, RowValue,
    },
    StyleProps, StyleValue,
};

pub(super) fn check(view: &[Node], styles: &[StyleDecl], out: &mut Vec<LowerError>) {
    // Establish the containing block from the document itself. A nested
    // content owner can receive a different allocation from the host.
    let [Node::Element {
        tag,
        attrs,
        children,
        ..
    }] = view
    else {
        return;
    };
    if tag != "main"
        || literal(attrs, "position") != Some("relative")
        || literal(attrs, "viewport-fit") != Some("cover")
        || literal(attrs, "width") != Some("100%")
        || literal(attrs, "height") != Some("100%")
        || !attrs.iter().all(|a| {
            matches!(
                a.name.as_str(),
                "position" | "viewport-fit" | "width" | "height" | "testId" | "background-color"
            )
        })
    {
        return;
    }
    for child in children {
        if let Node::When {
            cond: Expr::Ident(name, _),
            then,
            otherwise,
            ..
        } = child
        {
            for (arm, active) in [(then, true), (otherwise, false)] {
                out.extend(
                    arm.iter()
                        .filter_map(|node| placement(node, styles, Some((name, active)))),
                );
            }
        } else {
            out.extend(placement(child, styles, None));
        }
    }
}

fn placement(node: &Node, styles: &[StyleDecl], guard: Option<(&str, bool)>) -> Option<LowerError> {
    let Node::Element {
        tag,
        attrs,
        children,
        ..
    } = node
    else {
        return None;
    };
    if tag != "view" || !children.is_empty() {
        return None;
    }
    let rows = rows(attrs, styles)?;
    let fixed =
        |name| matches!(last(&rows, name).map(|a| &a.value), Some(Expr::Number(n, _)) if *n > 0.);
    if !matches!(&last(&rows, "position")?.value, Expr::Str(s, _) if s == "absolute")
        || !fixed("width")
        || !fixed("height")
    {
        return None;
    }
    // One longhand is the sole placement constraint. Leave all other
    // layout, including shorthand and competing edges, to the solver.
    let mut placement = None;
    for row in rows {
        match row.name.as_str() {
            "position" | "width" | "height" | "testId" | "background-color" => {}
            name if placement.is_none() => placement = Some((Edge::from_name(name)?, &row.value)),
            _ => return None,
        }
    }
    let (edge, value) = placement?;
    let value = match value {
        Expr::Ternary(cond, yes, no, _) => match cond.as_ref() {
            Expr::Ident(name, _) if guard == Some((name, true)) => yes,
            Expr::Ident(name, _) if guard == Some((name, false)) => no,
            _ => return None,
        },
        other => other,
    };
    let Expr::Str(text, span) = value else {
        return None;
    };
    if !text.contains(LOCAL_PREFIX) {
        return None;
    }
    let tags::AttrTarget::Styles(&[id]) = tags::attr(edge.name())? else {
        return None;
    };
    let mut props = StyleProps::default();
    props
        .set_dynamic(id, &StyleValue::Text(text.as_str().into()))
        .ok()?;
    let RowValue::Dimension(Dimension::Compare(calc)) = props.get(id) else {
        return None;
    };
    let owner = calc.owner_expression();
    if !matches!(calc.node().or(owner.as_ref()), Some(Term::Env(EnvTerm::Local(e))) if *e == edge) {
        return None;
    }
    let edge = edge.name();
    Some(LowerError {
        id: "lower-value-moves-reader",
        message: format!("Setting `{edge}` from `{LOCAL_PREFIX}{edge}` moves this box back and forth when the inset is nonzero. Layout refuses the whole turn. Use `padding-{edge}` on a stationary parent for local clearance or `env(safe-area-inset-{edge})` for the window."),
        span: *span,
    })
}
