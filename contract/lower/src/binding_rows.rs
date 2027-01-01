//! The rows that bind a style or a prop of a node to its value.

use exact_kernel_style::StyleId;
use exact_plan::{BindingKind, BindingsRow, Code};

/// A row the compiler implies, which no author wrote (LLP 1115.000 D2): a
/// tag's fixed row, a heading's style, a sheet's row, one derived from
/// another. Whether a row is written is said where it is emitted, never
/// worked out afterwards: an attribute's row takes [`Attr::written`].
pub(crate) const IMPLIED: bool = false;

/// A style row, `written` when its author wrote it on this node.
pub(crate) fn style_row(id: StyleId, expr: Code, written: bool) -> BindingsRow {
    let (kind, id) = (BindingKind::Style, id as u16);
    BindingsRow {
        kind,
        id,
        expr,
        written,
    }
}

/// A prop row, `written` as a style row is.
pub(crate) fn prop_row(id: exact_kernel_style::PropId, expr: Code, written: bool) -> BindingsRow {
    let (kind, id) = (BindingKind::Prop, id as u16);
    BindingsRow {
        kind,
        id,
        expr,
        written,
    }
}
