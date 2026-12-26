//! `style-undrawn` (LLP 1159.000 D4): for each target the app ships, each
//! style row the app sets that the target's host does not draw there, from
//! the schema's `hosts` column (`vocab::style_hosts`). A lint: the app runs
//! and the node draws as if the row were unset. A `best-effort` entry says
//! nothing here; `contract vocab` prints it.

use crate::control_roles::Rows;
use crate::{vocab, LowerError};
use contract_syntax::{Attr, Expr, Node, Span, StyleDecl};
use exact_kernel_style::StyleId;
use std::collections::BTreeSet;

/// One row a declaration sets where a host does not draw it.
struct Found<'t> {
    /// The row and the scope its entry has, with why: one line each.
    row: StyleId,
    on: Option<&'static str>,
    why: &'static str,
    /// The attribute as first written, its span and line, and how many set it.
    name: String,
    span: Span,
    line: u32,
    count: usize,
    targets: Vec<&'t crate::icons::Target>,
}

/// The host whose column judges a target: tvOS runs iOS's presenter. A
/// target with no column (the web, which is the oracle; the terminal, which
/// has its own; watchOS, whose presenter the column was not read for) is
/// not judged.
fn column(target: &str) -> Option<&'static str> {
    Some(match target {
        "ios" | "tvos" => "ios",
        "macos" => "macos",
        "linux" => "linux",
        "windows" => "windows",
        "android" => "android",
        _ => return None,
    })
}

/// Whether a value may set the row: anything but a literal `none`, `normal`
/// or the row's default.
fn sets(row: StyleId, value: &Expr) -> bool {
    match value {
        Expr::None(_) => false,
        Expr::Str(v, _) => {
            let v = v.trim();
            !(v.eq_ignore_ascii_case("none")
                || v.eq_ignore_ascii_case("normal")
                || vocab::default(row).is_some_and(|d| d.eq_ignore_ascii_case(v)))
        }
        _ => true,
    }
}

/// The rows an attribute writes, a state part's (`:hover filter`) being the
/// row it names.
fn rows(a: &Attr) -> Vec<StyleId> {
    match contract_syntax::state::state_of(&a.name) {
        Some((_, row)) => match crate::tags::attr(row) {
            Some(crate::tags::AttrTarget::Styles(ids)) => ids.to_vec(),
            _ => Vec::new(),
        },
        None => crate::tags::rows(a),
    }
}

/// Every undrawn row, once a row, scope and reason, naming each target.
pub(crate) fn undrawn(
    cx: &crate::cx::LowerCx,
    view: &[Node],
    styles: &[StyleDecl],
    out: &mut Vec<LowerError>,
) {
    let targets = crate::icons::shipped(cx);
    if !targets.iter().any(|t| column(&t.name).is_some()) {
        return;
    }
    let mut found: Vec<Found> = Vec::new();
    let mut stack: Vec<(&Node, bool)> = view.iter().rev().map(|n| (n, false)).collect();
    while let Some((node, in_svg)) = stack.pop() {
        let children: Vec<&Node> = match node {
            Node::Element {
                tag,
                attrs,
                children,
                ..
            } => {
                // The `svg` element is its content's root: a row on it is its
                // content's, not a box's.
                let here = in_svg || tag == "svg";
                let scope = if here { "svg" } else { "box" };
                for a in Rows::of(attrs, styles).all().filter(|a| a.written) {
                    for row in rows(a).into_iter().filter(|row| sets(*row, &a.value)) {
                        for entry in vocab::style_hosts(row) {
                            if !entry.none || entry.on.is_some_and(|on| on != scope) {
                                continue;
                            }
                            let Some(target) =
                                targets.iter().find(|t| column(&t.name) == Some(entry.host))
                            else {
                                continue;
                            };
                            match found
                                .iter_mut()
                                .find(|f| f.row == row && f.on == entry.on && f.why == entry.why)
                            {
                                Some(f) => {
                                    if !f.targets.iter().any(|t| t.name == target.name) {
                                        f.targets.push(target);
                                    }
                                    if f.span != a.span {
                                        f.count += 1;
                                    }
                                }
                                None => found.push(Found {
                                    row,
                                    on: entry.on,
                                    why: entry.why,
                                    name: a.name.clone(),
                                    span: a.span,
                                    line: a.span.line,
                                    count: 1,
                                    targets: vec![target],
                                }),
                            }
                        }
                    }
                }
                stack.extend(children.iter().rev().map(|c| (c, here)));
                continue;
            }
            other => other.child_lists().flatten().collect(),
        };
        stack.extend(children.into_iter().rev().map(|c| (c, in_svg)));
    }
    for f in found {
        let ships: Vec<String> = f.targets.iter().map(|t| t.described()).collect();
        let set = match f.count {
            1 => format!("set at line {}", f.line),
            n => format!("set {n} times, the first at line {}", f.line),
        };
        out.push(LowerError {
            id: "style-undrawn",
            message: format!(
                "`{}` is not drawn on {}: {}. The node draws there as if it were unset ({set}). `contract vocab {}` says what each host does",
                f.name,
                ships.join(" and "),
                f.why,
                f.name
            ),
            span: f.span,
        });
    }
}

/// The value of the last row with this name, if the compiler can read it.
fn word<'a>(rows: &[&'a Attr], name: &str) -> Option<Option<&'a Expr>> {
    let last = rows.iter().rev().find(|a| a.name == name)?;
    let literal = matches!(last.value, Expr::Str(..) | Expr::Number(..));
    Some(literal.then_some(&last.value))
}

/// The first text that wraps in a bounded box and has a `text-fit` that shrinks. Browsers shrink
/// only a line that does not wrap (CSS Text 5 §8.2), so the web cuts such a text off.
pub(crate) fn wrapped_text_fit(
    cx: &crate::cx::LowerCx,
    view: &[Node],
    styles: &[StyleDecl],
    out: &mut Vec<LowerError>,
) {
    let web = match cx.named_host {
        Some(host) => host == "web",
        None => cx.targets.iter().any(|t| t.name == "web"),
    };
    if !web {
        return;
    }
    let mut found: Option<(Span, BTreeSet<(u32, u32, u32)>)> = None;
    let mut stack: Vec<(&Node, bool)> = view.iter().rev().map(|n| (n, true)).collect();
    while let Some((node, mut wraps)) = stack.pop() {
        if let Node::Element { tag, attrs, .. } = node {
            // A `class` that is a choice stays unknown.
            let Some(rows) = crate::warnings::rows(attrs, styles) else {
                continue;
            };
            if let Some(value) = word(&rows, "white-space") {
                wraps =
                    matches!(value, Some(Expr::Str(v, _)) if !matches!(v.trim(), "nowrap" | "pre"));
            }
            let lines =
                matches!(word(&rows, "line-clamp"), Some(Some(Expr::Number(n, _))) if *n > 1.);
            let sized = |name| match word(&rows, name) {
                Some(Some(Expr::Str(v, _))) => !matches!(v.trim(), "auto" | "none"),
                height => height.is_some(),
            };
            let fit = rows.iter().rev().find(|a| a.name == "text-fit");
            if let Some(fit) =
                fit.filter(|a| tag == "text" && wraps && sets(StyleId::Fit, &a.value))
            {
                if lines || sized("height") || sized("max-height") {
                    let at = (fit.span.source_id, fit.span.line, fit.span.col);
                    let all = &mut found.get_or_insert((fit.span, BTreeSet::new())).1;
                    all.insert(at);
                }
            }
        }
        for list in node.child_lists().rev() {
            stack.extend(list.iter().rev().map(|n| (n, wraps)));
        }
    }
    let Some((span, all)) = found else {
        return;
    };
    let set = match all.len() {
        1 => format!("set at line {}", span.line),
        n => format!("set {n} times, the first at line {}", span.line),
    };
    out.push(LowerError {
        id: "style-undrawn",
        message: format!(
            "`text-fit` is not drawn on web for a text that wraps: browsers shrink only a line \
             that does not wrap, so they cut this text off at its own font size ({set}). iOS and \
             macOS shrink it. For the web, choose a `font-size` that fits, or write \
             `white-space=\"nowrap\"` for one line"
        ),
        span,
    });
}
