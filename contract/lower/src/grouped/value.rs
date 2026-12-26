//! A grouped row's title and value stand side by side, and the value moves
//! below the title when the two do not fit, as in UIKit's value cell. They
//! are labels in an Exact row. UIKit does not mount a cell of its own.
//! A box around the pair wraps. The title grows from its words' width. The
//! iOS accessibility gap forces the break. The Mac never breaks.
//! The title's sizing and margins move to the box so a leading symbol and
//! trailing accessory stay centred. A trailing labelled button reserves
//! space for the title before wrapping. A symbol button stays an accessory.

use super::cell::text_lines;
use super::{attr, m, n, s, ClassRows, Count};
use contract_syntax::{Attr, Expr, Node, Span};

/// The width a text keeps beside its row's trailing button: about ten
/// words' letters at the default size, beside a button's label on a phone
/// through the largest standard size, and past the row's width at the
/// accessibility sizes, which put the button under the text.
const BUTTON_TITLE_BASIS: &str = "9rem";

/// A `button` that holds a `text`: a labelled action, not a symbol alone.
fn worded_button(node: &Node) -> bool {
    matches!(node, Node::Element { tag, children, .. } if tag == "button"
        && children.iter().any(|c| matches!(c, Node::Element { tag, .. } if tag == "text")))
}

/// `parts` with the title and the value after it boxed, where `counts`
/// (each part's texts before and after it) say the title is a `column` or a
/// text, and the value the text straight after it. An `if` can choose either
/// text. `align` is the `align-items` that the author gave the row. Two texts
/// with a width of their own are the author's columns.
#[allow(clippy::too_many_arguments)]
pub(super) fn boxed(
    children: &[Node],
    mut parts: Vec<Node>,
    counts: &[(Count, Count)],
    class: ClassRows<'_>,
    align: Option<Attr>,
    lines: bool,
    grow: Expr,
    span: Span,
) -> Vec<Node> {
    let counted = |k: usize, before: usize| matches!(&counts[k], (Count::Known(b), Count::Known(a)) if *b == before && *a == before + 1);
    let tag = |k: usize| match &children[k] {
        Node::Element { tag, .. } => Some(tag.as_str()),
        _ => None,
    };
    let Some(title) = (0..children.len()).find(|&k| counted(k, 0)) else {
        return parts;
    };
    let value = title + 1;
    let button = value + 1 == children.len() && worded_button(&children[value]);
    // The shown texts straight after the value: a lap's time and its total.
    let mut end = value;
    while end + 1 < children.len()
        && tag(end + 1) == Some("text")
        && counted(end + 1, end + 1 - title)
    {
        end += 1;
    }
    let texts = |k: usize| text_lines(std::slice::from_ref(&children[k]));
    let written = |k: usize| match &children[k] {
        Node::Element { attrs, .. } => class.written(attrs),
        _ => Vec::new(),
    };
    let columns = || [title, value].iter().all(|k| written(*k).iter().any(width));
    // The value can be there only sometimes, as a progress bar's "Goal met" is.
    let second =
        |k: usize| matches!(texts(k), Some((_, 1))) && matches!(&counts[k].0, Count::Known(1));
    if value >= children.len()
        || !(button || second(value))
        || !(tag(title) == Some("column")
            || texts(title) == Some((1, 1)) && (button || end > value || !columns()))
    {
        return parts;
    }
    let cut = written(title).iter().any(cut);
    let mut held: Vec<Node> = parts.drain(title..=end).collect();
    let sizing = |a: &Attr| {
        matches!(
            a.name.as_str(),
            "flex"
                | "flex-grow"
                | "flex-shrink"
                | "flex-basis"
                | "min-width"
                | "margin-top"
                | "margin-bottom"
        )
    };
    let mut moved = Vec::new();
    let mut instance = 0;
    if let Node::Element {
        attrs,
        instance: at,
        ..
    } = &mut held[0]
    {
        instance = *at;
        moved = attrs.iter().filter(|a| sizing(a)).cloned().collect();
        attrs.retain(|a| !sizing(a));
        attrs.splice(
            0..0,
            [
                attr("flex-grow", Expr::Number(1.0, span), span),
                n("flex-shrink", 1.0, span),
                n("min-width", 0.0, span),
            ],
        );
        if button {
            attrs.insert(0, s("flex-basis", BUTTON_TITLE_BASIS, span));
        } else if cut {
            // It gives way to the value, except at the accessibility sizes.
            attrs.insert(0, n("flex-basis", 0.0, span));
        }
    }
    let mut attrs = vec![
        s("display", "flex", span),
        s("flex-direction", "row", span),
        m("flex-wrap", "value-wrap", span),
        s("align-items", "center", span),
        m("column-gap", "value-gap", span),
        m("row-gap", "stack-gap", span),
        attr("flex-grow", grow, span),
        n("flex-shrink", 1.0, span),
        n("min-width", 0.0, span),
    ];
    if lines && !moved.iter().any(|a| a.name.starts_with("margin")) {
        attrs.extend([
            m("margin-top", "lines-padding-block", span),
            m("margin-bottom", "lines-padding-block", span),
        ]);
    }
    attrs.extend(align);
    attrs.extend(moved);
    parts.insert(
        title,
        Node::Element {
            tag: "row".into(),
            positional: Vec::new(),
            attrs,
            children: held,
            span,
            instance,
        },
    );
    parts
}

/// Whether an attribute says how wide its element is in its row.
fn width(a: &Attr) -> bool {
    matches!(
        a.name.as_str(),
        "flex" | "flex-grow" | "flex-basis" | "width" | "min-width"
    )
}

/// Whether an attribute cuts a text that is longer than its line or lines.
fn cut(a: &Attr) -> bool {
    match (a.name.as_str(), &a.value) {
        ("line-clamp" | "numberOfLines", _) => true,
        ("white-space", Expr::Str(v, _)) => v == "nowrap" || v == "pre",
        _ => false,
    }
}

/// Whether the author wrote how wide `node` is in its row.
pub(super) fn sized(node: &Node) -> bool {
    matches!(node, Node::Element { attrs, .. } if attrs.iter().any(width))
}

/// Whether the author wrote that `node` grows in its row: a `flex` or
/// `flex-grow` other than none or zero, or one computed.
pub(super) fn grows(node: &Node) -> bool {
    matches!(node, Node::Element { attrs, .. } if attrs.iter().any(|a| match (a.name.as_str(), &a.value) {
        ("flex" | "flex-grow", Expr::Number(v, _)) => *v > 0.0,
        ("flex" | "flex-grow", Expr::Str(v, _)) => !(v.trim() == "none" || v.trim_start().starts_with('0')),
        ("flex" | "flex-grow", _) => true,
        _ => false,
    }))
}
