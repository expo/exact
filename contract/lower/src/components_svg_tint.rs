//! Direct string tints on static SVG components (LLP 1243.002 D4).
//! Expanded style checks validate each color. Admission also needs a finite
//! set of strings so web factories can format every alternative at build time.

use contract_syntax::{Attr, Component, Expr, File, Node};
use contract_types::Ty;
use exact_kernel_style::StyleId;
use std::collections::{BTreeMap, BTreeSet};

/// The SVG viewport may resize, but the vector compiler bakes the shapes
/// and inherited paint metrics before it has access to caller arguments.
pub(crate) fn is_self_contained_svg_component(c: &Component) -> bool {
    let [Node::Element {
        tag,
        attrs,
        children,
        ..
    }] = c.view.as_slice()
    else {
        return false;
    };
    c.states.is_empty() && c.actions.is_empty() && tag == "svg" && is_fixed_drawing(attrs, children)
}

/// Whether an `<svg>` reads names only for its size and its colors.
pub(crate) fn is_fixed_drawing(attrs: &[Attr], children: &[Node]) -> bool {
    let fixed = |a: &Attr| {
        a.name == "color" || matches!(a.value, Expr::Str(..) | Expr::Number(..) | Expr::Bool(..))
    };
    attrs
        .iter()
        .all(|a| matches!(a.name.as_str(), "width" | "height") || fixed(a))
        && Node::walk(children).all(|node| match node {
            Node::Element { tag, attrs, .. } => {
                crate::components_frames::SVG_INNER_TAGS.contains(&tag.as_str())
                    && attrs.iter().all(fixed)
            }
            _ => false,
        })
}

/// Only a direct read preserves the caller's validated string unchanged.
pub(crate) fn direct_svg_tint_prop<'a>(
    node_tag: &str,
    a: &'a Attr,
    rows: &[StyleId],
    props: &BTreeMap<&str, &Ty>,
    derives: &BTreeMap<&str, &Expr>,
) -> Option<&'a str> {
    if a.name != "color" || rows != [StyleId::TextColor] {
        return None;
    }
    if !matches!(node_tag, "svg" | "path") {
        return None;
    }
    let Expr::Ident(prop_name, _) = strip_typed(&a.value) else {
        return None;
    };
    if derives.contains_key(prop_name.as_str()) {
        return None;
    }
    props
        .get(prop_name.as_str())
        .is_some_and(|ty| matches!(**ty, Ty::String))
        .then_some(prop_name.as_str())
}

/// Strip transparent `Expr::Typed` wrappers inserted by `ascribe_use_args`.
fn strip_typed(mut e: &Expr) -> &Expr {
    while let Expr::Typed(inner, ..) = e {
        e = inner;
    }
    e
}

/// Whether a caller's tint argument expression is proved to evaluate exclusively to static
/// color string leaves (literal hex, design token, `light-dark(...)`, `currentColor`, role,
/// or conditional branches over them) with no unrewritten composite `var(...)` call.
fn proved_tint_expr(expr: &Expr) -> bool {
    let mut pending = vec![expr];
    while let Some(cur) = pending.pop() {
        match strip_typed(cur) {
            Expr::Ternary(_, yes, no, _)
            | Expr::Match {
                some: yes,
                none: no,
                ..
            } => {
                pending.push(no);
                pending.push(yes);
            }
            Expr::Let { body, .. } => pending.push(body),
            Expr::Str(text, _) => {
                // Unrewritten composite `var(--...)` (e.g. `light-dark(var(--brand), #fff)`)
                // relies on `var_tokens::carry` over expanded element attributes; keep that
                // call site inline so token rewriting and fallback warnings stay identical.
                if text
                    .as_bytes()
                    .windows(4)
                    .any(|w| w.eq_ignore_ascii_case(b"var("))
                {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

/// Resolve `prop` on a `Node::Use` to its explicit argument expression, or to the
/// component's declared default (`file.prop_default(name, prop)`) when omitted.
/// Returns `(expr, is_explicit)` so callers never treat an omitted default as a
/// caller-scope prop forward.
pub(crate) fn resolved_use_arg<'a>(
    file: &'a File,
    name: &str,
    args: &'a [Attr],
    prop: &str,
) -> Option<(&'a Expr, bool)> {
    if let Some(arg) = args.iter().find(|a| a.name == prop) {
        return Some((&arg.value, true));
    }
    file.prop_default(name, prop).map(|d| (d, false))
}

/// Whether all admitted SVG tint props of `name` have proved caller argument expressions in `args`.
pub(crate) fn use_tint_proved(
    name: &str,
    args: &[Attr],
    svg_tint_props: &BTreeMap<String, BTreeSet<String>>,
) -> bool {
    let Some(required) = svg_tint_props.get(name) else {
        return true;
    };
    required.iter().all(|prop| {
        args.iter()
            .find(|a| a.name == *prop)
            .is_some_and(|a| proved_tint_expr(&a.value))
    })
}

/// Whether inlining a non-compiled self-contained `<svg>` child into a compiled parent body
/// would introduce a non-proved `color=<prop>` binding inside that parent. `args` are as
/// authored, so an omitted prop takes its declared default.
pub(crate) fn has_inline_unproved_svg_tint(file: &File, target: &Component, args: &[Attr]) -> bool {
    if !is_self_contained_svg_component(target) {
        return false;
    }
    let prop_names: BTreeSet<&str> = target.props.iter().map(|p| p.name.as_str()).collect();
    let proved = |prop: &str| {
        let supplied = args.iter().find(|a| a.name == prop).map(|a| &a.value);
        supplied
            .or_else(|| file.prop_default(&target.name, prop))
            .is_some_and(proved_tint_expr)
    };
    Node::walk(&target.view).any(|node| {
        let Node::Element { tag, attrs, .. } = node else {
            return false;
        };
        if !matches!(tag.as_str(), "svg" | "path") {
            return false;
        }
        attrs.iter().any(|a| {
            a.name == "color"
                && matches!(strip_typed(&a.value), Expr::Ident(p, _) if prop_names.contains(p.as_str())
                    && !proved(p))
        })
    })
}
