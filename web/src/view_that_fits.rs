//! `-exact-view-that-fits` shows the first child of a box that fits its width (LLP 1186.009).

use crate::{mode, plan::Plan, scroll_start::BoxScript};
use exact_kernel_style::{NodeType, StyleId};
use exact_plan::NodesRow;

pub(crate) const ATTRIBUTE: &str = "data-exact-view-that-fits";

pub(crate) const SCRIPT: BoxScript = BoxScript {
    attribute: ATTRIBUTE,
    source: include_str!("view-that-fits.js"),
    holds: chooses,
    added: "const boxes=new MutationObserver(change);\
        boxes.observe(root,{childList:true,subtree:true,characterData:true,attributes:true});\
        boxes.observe(document.documentElement,{attributeFilter:['style','class']});\
        settle=()=>boxes.takeRecords();",
    ended: "known.clear();sizes.disconnect();boxes.disconnect();document.fonts.removeEventListener('loading',loading);root.removeEventListener('load',loaded,true);",
};

/// Until the script has chosen, a box shows its first child. The script then gives the attribute
/// a value. While it is `measure`, each child has a grid column of its natural width. A dialog or a
/// popover is in the viewport and is no version.
pub(crate) const RULE: &str = concat!(
    ":where([data-exact-view-that-fits]:not([data-exact-view-that-fits=\"\"])){contain:inline-size;min-width:0}",
    "[data-exact-view-that-fits=\"\"]>:not(:first-child,dialog,[popover]),",
    "[data-exact-view-that-fits=chosen]>:not([data-exact-fits],dialog,[popover]){display:none!important}",
    "[data-exact-view-that-fits=measure]{display:grid!important;grid-auto-flow:column!important;",
    "grid-auto-columns:max-content!important;gap:0!important}",
    "[data-exact-view-that-fits=measure]>:not(dialog,[popover]){grid-area:1/auto!important;position:relative!important}",
);

pub(crate) fn chooses(plan: &Plan, _: usize, node: &NodesRow) -> bool {
    node.node_type == NodeType::View as u8
        && mode::style(plan, node, StyleId::ViewThatFits)
            .and_then(|row| crate::plan::literal_string(plan, row.expr))
            == Some("horizontal")
}

#[cfg(test)]
mod tests;
