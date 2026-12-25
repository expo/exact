//! `symbol:` literals an image reads through data (a record's field, a list, a `fn`, a
//! component's argument). The image's source is computed, so [`super::check`] and
//! [`super::roles`] cannot read it. Every host resolves an alias there as a literal source
//! does, so the plan keeps the text as written.

use super::{aliases, constant, unknown, Seen};
use crate::cx::LowerCx;
use crate::theme::scan::stmts;
use crate::LowerError;
use contract_syntax::{BinOp, Component, Expr, File, Node, Span};

/// The warnings of a literal source, and `lower-symbol-unknown`, for each complete `symbol:`
/// literal in the components the app uses and in its `fn`s.
pub(crate) fn in_data(
    cx: &LowerCx,
    file: &File,
    platform: &mut Vec<LowerError>,
    seen: &mut Seen,
    out: &mut Vec<LowerError>,
) {
    let mut lint = |text: String, span: Span| {
        let Some(name) = text.strip_prefix("symbol:") else {
            return;
        };
        if seen.contains(&(span, text.clone())) {
            return;
        }
        if complete(name) && (cx.icons_read || !name.starts_with("icon.")) {
            if let Some(advice) = unknown(cx, name) {
                out.push(LowerError {
                    id: "lower-symbol-unknown",
                    message: format!(
                        "symbol `{name}` is not a role, so an image that takes it is blank; {advice}"
                    ),
                    span,
                });
            }
        }
        out.extend(aliases(cx, &Expr::Str(text, span), platform, seen));
    };
    let mut visit = |e: &Expr| literals(e, &mut lint);
    file.fns.iter().for_each(|f| visit(&f.body));
    let reached = crate::lint::reached(file);
    for (component, _) in file
        .components
        .iter()
        .zip(reached)
        .filter(|(_, used)| *used)
    {
        exprs(component, &mut visit);
    }
}

/// The expressions of `component` whose values can reach an image.
fn exprs(component: &Component, visit: &mut dyn FnMut(&Expr)) {
    for b in component
        .states
        .iter()
        .chain(&component.derives)
        .chain(component.provider_bindings())
    {
        visit(&b.expr);
    }
    for r in &component.resources {
        r.args.iter().for_each(&mut *visit);
        if let Some(p) = &r.placeholder {
            p.args.iter().for_each(&mut *visit);
        }
    }
    for a in &component.actions {
        stmts(&a.body, &mut |e| visit(e));
    }
    for node in Node::walk(&component.view) {
        match node {
            // Words an element shows, such as `text "symbol:mic"`, name no symbol.
            Node::Element {
                tag,
                positional,
                attrs,
                ..
            } => {
                positional
                    .iter()
                    .filter(|e| tag == "image" || !matches!(e, Expr::Str(..) | Expr::Template(..)))
                    .chain(attrs.iter().map(|a| &a.value))
                    .for_each(&mut *visit);
            }
            _ => node.exprs().for_each(&mut *visit),
        }
    }
}

/// Every string of literal text in `e`, except one that is compared with or joined to other
/// text, which may not be a source.
fn literals(e: &Expr, visit: &mut impl FnMut(String, Span)) {
    match e {
        Expr::Str(s, span) => return visit(s.clone(), *span),
        Expr::Template(parts, span) => {
            if let Some(text) = constant(parts) {
                return visit(text, *span);
            }
        }
        _ => {}
    }
    let part = match e {
        Expr::Template(..) | Expr::Binary(BinOp::Add | BinOp::Eq | BinOp::Ne, ..) => true,
        Expr::Call(name, ..) => matches!(
            name.as_str(),
            "includes" | "indexOf" | "startsWith" | "endsWith" | "split" | "replaceAll" | "concat"
        ),
        _ => false,
    };
    for operand in e.operands() {
        if !(part && matches!(operand, Expr::Str(..) | Expr::Template(..))) {
            literals(operand, visit);
        }
    }
}

/// Whether `name` reads as a whole name. Text such as `heart-` is the start of one that an
/// expression completes.
fn complete(name: &str) -> bool {
    name.ends_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}
