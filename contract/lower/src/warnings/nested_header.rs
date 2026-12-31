//! `lower-header-nested`: a route's `header` one or more boxes down from it, the first
//! child of a box that is the route's first child, as a screen component's root `column`
//! holds it when the route column that uses the component is in the root file. iOS makes
//! the bar only of the route's own first child (`exact_kernel_style::bars::header_shape`), so
//! this header is drawn in the page as written. A header that draws itself
//! (`appearance="none"`) is not warned, here or as the route's first child (`no_bar`).

use super::header_bar::{NOT_THE_BAR, OR_NO_BAR};
use super::{computed, literal};
use crate::LowerError;
use contract_syntax::Node;

/// The boxes a route's first child may be on the way down to its header:
/// plain layout boxes. A `section` is left out (a grouped list's section
/// opens with its own `header`), and so is a scroller, a list and anything
/// else that gives its first child a meaning of its own.
pub(super) const WRAPPERS: &[&str] = &["view", "box", "column", "row", "main", "article"];

/// The `header` at the end of a route's chain of first children, past at least one box. `outer`
/// is the tag of the box that is the route's first child, and empty at the route itself.
/// Each branch of an `if` or a `match` on the way can hold the first child, and so can what
/// follows it, because a branch can be empty. A `for`, a use or a slot is given the benefit.
pub(super) fn nested_header(children: &[Node], outer: &str, out: &mut Vec<LowerError>) {
    for node in super::after_metadata(children) {
        let Node::Element {
            tag,
            attrs,
            children,
            ..
        } = node
        else {
            if !matches!(
                node,
                Node::When { .. } | Node::Match { .. } | Node::MatchArms { .. }
            ) {
                return;
            }
            node.child_lists()
                .for_each(|branch| nested_header(branch, outer, out));
            continue;
        };
        if hidden(attrs) {
            return;
        }
        if tag == "header" && !outer.is_empty() && !no_bar(attrs) {
            out.push(LowerError {
                id: "lower-header-nested",
                message: format!("this `header` is not its route's first child (it is inside the `{outer}` that is), so on iOS it is not the navigation bar: {NOT_THE_BAR} Make it the route's first child: move the route's `navigationKey`, with its `navigationPresentation`, `navigationScroll` and the rest, onto the box that holds the header (a screen component's root), or move the header up{OR_NO_BAR} (`contract vocab navigation-stack`)"),
                span: node.span(),
            });
        } else if WRAPPERS.contains(&tag.as_str()) {
            let outer = if outer.is_empty() { tag } else { outer };
            nested_header(children, outer, out);
        }
        return;
    }
}

fn hidden(attrs: &[contract_syntax::Attr]) -> bool {
    literal(attrs, "display") == Some("none") || computed(attrs, "display")
}

/// A header hidden, or drawing itself (`appearance="none"`, LLP 1075.003
/// §9.10, as a site's does; a computed one has the benefit): iOS makes no bar
/// of it, not even a pushed route's system Back alone, so it hides nothing.
pub(super) fn no_bar(attrs: &[contract_syntax::Attr]) -> bool {
    hidden(attrs) || literal(attrs, "appearance") == Some("none") || computed(attrs, "appearance")
}
