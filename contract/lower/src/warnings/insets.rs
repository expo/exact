//! A placement can alternate between two readings of its own safe-area inset
//! (LLP 1123 D9). Follow only boxes whose containing block reaches the edge.
use super::width::{last, rows};
use crate::{cx::LowerCx, shorthands::style_values, LowerError};
use contract_syntax::{Attr, Expr, Node, StyleDecl};
use exact_kernel_style::{
    style::{
        calc::{EnvTerm, Node as Term, Unit},
        env::LOCAL_PREFIX,
        Dimension, Edge, RowValue,
    },
    StyleId, StyleProps, StyleValue,
};

pub(super) fn check(cx: &LowerCx, view: &[Node], styles: &[StyleDecl], out: &mut Vec<LowerError>) {
    let mut stack = vec![(view, true, true, None)];
    while let Some((nodes, root, mut first, guard)) = stack.pop() {
        for node in nodes {
            match node {
                Node::When {
                    cond,
                    then,
                    otherwise,
                    ..
                } => {
                    for (branch, active) in [(then, true), (otherwise, false)] {
                        let guard = match cond {
                            Expr::Bool(value, _) if *value != active => continue,
                            Expr::Ident(name, _) => Some((name.as_str(), active)),
                            _ => guard,
                        };
                        stack.push((branch, root, first, guard));
                    }
                }
                Node::Each { body, .. } => stack.push((body, root, false, None)),
                Node::Element {
                    tag,
                    attrs,
                    children,
                    ..
                } => {
                    let Some(rows) = rows(attrs, styles) else {
                        first = false;
                        continue;
                    };
                    let word = |name: &str| match &last(&rows, name)?.value {
                        Expr::Str(s, _) => Some(s.trim()),
                        _ => None,
                    };
                    let absolute = word("position") == Some("absolute");
                    let relative = word("position") == Some("relative");
                    let at_start = first;
                    first &= absolute;
                    if !(absolute || relative)
                        || rows.iter().any(|a| {
                            a.name.starts_with("margin")
                                || a.name.starts_with("inset-")
                                || matches!(
                                    a.name.as_str(),
                                    "display" | "direction" | "writing-mode"
                                )
                                || contract_syntax::state::state_of(&a.name).is_some()
                        })
                    {
                        continue;
                    }
                    if !root && (absolute || at_start) {
                        placement(cx, &rows, absolute, guard, out);
                    }
                    let fills = if root {
                        at_start
                            && relative
                            && word("viewport-fit") == Some("cover")
                            && word("width") == Some("100%")
                            && word("height") == Some("100%")
                            && !rows
                                .iter()
                                .any(|a| a.name == "inset" || Edge::from_name(&a.name).is_some())
                    } else {
                        absolute
                            && matches!(
                                last(&rows, "inset").map(|a| &a.value),
                                Some(Expr::Number(0., _))
                            )
                            && rows.iter().all(|a| {
                                !matches!(a.name.as_str(), "width" | "height")
                                    && Edge::from_name(&a.name).is_none()
                            })
                    };
                    if fills
                        && !children.is_empty()
                        && tag != "scroll"
                        && !rows.iter().any(|a| {
                            a.name.starts_with("border")
                                || a.name.starts_with("overflow")
                                || a.name.starts_with("min-")
                                || a.name.starts_with("max-")
                                || matches!(
                                    a.name.as_str(),
                                    "aspect-ratio" | "inline-size" | "block-size"
                                )
                        })
                    {
                        let start = rows.iter().all(|a| {
                            !a.name.starts_with("padding")
                                && !matches!(
                                    a.name.as_str(),
                                    "justify-content" | "align-items" | "flex-direction"
                                )
                        });
                        stack.push((children, false, start, guard));
                    }
                    continue;
                }
                _ => {}
            }
            first = false;
        }
    }
}

fn placement(
    cx: &LowerCx,
    rows: &[&Attr],
    absolute: bool,
    guard: Option<(&str, bool)>,
    out: &mut Vec<LowerError>,
) {
    let mut edges = [None, None, None, None];
    for attr in rows {
        if attr.name != "inset" && Edge::from_name(&attr.name).is_none() {
            continue;
        }
        let Ok(values) = style_values(&attr.name, &attr.value) else {
            return;
        };
        for (id, value) in values {
            if let Some(edge) = Edge::from_name(id.name()) {
                edges[edge as usize] = Some((id, value));
            }
        }
    }
    for edge in Edge::ALL {
        // A specified start can override the opposite edge. In normal flow
        // only the first box's top is known to meet the containing block.
        if !absolute && edge != Edge::Top
            || edge == Edge::Bottom && edges[Edge::Top as usize].is_some()
            || edge == Edge::Right && edges[Edge::Left as usize].is_some()
        {
            continue;
        }
        let Some((id, value)) = &edges[edge as usize] else {
            continue;
        };
        let value = match value {
            Expr::Ternary(cond, yes, no, _) => match cond.as_ref() {
                Expr::Ident(name, _) if guard == Some((name, true)) => yes,
                Expr::Ident(name, _) if guard == Some((name, false)) => no,
                _ => continue,
            },
            other => other,
        };
        let Expr::Str(text, span) = value else {
            continue;
        };
        if text.contains(LOCAL_PREFIX) && cycles(cx, *id, edge, text) {
            let edge = edge.name();
            out.push(LowerError {
                id: "lower-value-moves-reader",
                message: format!("Setting `{edge}` from `{LOCAL_PREFIX}{edge}` can move this box back and forth as its inset changes. If layout keeps changing, the whole turn is refused. Use `padding-{edge}` on a stationary parent for local clearance or `env(safe-area-inset-{edge})` for the window."),
                span: *span,
            });
        }
    }
}

fn cycles(cx: &LowerCx, id: StyleId, edge: Edge, text: &str) -> bool {
    let folded = exact_kernel_style::style::theme::math_with(text, |name| {
        let (_, values) = crate::theme::measure_values(cx, name)?;
        (values.len() == 1).then(|| values[0].clone())
    });
    let mut props = StyleProps::default();
    let text = folded.as_deref().unwrap_or(text);
    if props
        .set_dynamic(id, &StyleValue::Text(text.into()))
        .is_err()
    {
        return false;
    }
    let RowValue::Dimension(Dimension::Compare(calc)) = props.get(id) else {
        return false;
    };
    let owner = calc.owner_expression();
    let Some(term) = calc.node().or(owner.as_ref()) else {
        return false;
    };
    // For a band B and initial gap G, adding the overlap moves the
    // box to B and back when G < B. A floor alternates between G and
    // B - G when 2G < B. Require a cycle even for a 20px band.
    const BAND: f64 = 20.;
    match term {
        Term::Env(EnvTerm::Local(e)) => *e == edge,
        Term::Sum(parts) | Term::Max(parts) => match parts.as_slice() {
            [Term::Env(EnvTerm::Local(e)), Term::Value(gap, Unit::Px)]
            | [Term::Value(gap, Unit::Px), Term::Env(EnvTerm::Local(e))] => {
                let limit = if matches!(term, Term::Max(_)) {
                    BAND / 2.
                } else {
                    BAND
                };
                *e == edge && (0.0..limit).contains(&gap.round())
            }
            _ => false,
        },
        _ => false,
    }
}
