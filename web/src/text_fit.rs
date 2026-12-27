//! `text-fit` on a text that wraps. Browsers shrink only a line that does not wrap (CSS Text 5
//! §8.2), so a script finds the size there.

use crate::{mode, plan::Plan, scroll_start::BoxScript};
use exact_kernel_style::{NodeType, StyleId};
use exact_plan::{BindingsRow, NodesId, NodesRow};

pub(crate) const ATTRIBUTE: &str = "data-exact-text-fit";

pub(crate) const SCRIPT: BoxScript = BoxScript {
    attribute: ATTRIBUTE,
    source: include_str!("text-fit.js"),
    holds: wraps,
    added: "const boxes=new MutationObserver(change);\
        boxes.observe(root,{childList:true,subtree:true,characterData:true,attributeFilter:['style','class']});\
        settle=()=>boxes.takeRecords();",
    ended: "known.clear();sizes.disconnect();boxes.disconnect();document.fonts.removeEventListener('loadingdone',again);",
};

/// Whether the node is a text that can wrap and shrink. Both properties inherit. The runs of a
/// paragraph shrink with it.
pub(crate) fn wraps(plan: &Plan, site: usize, node: &NodesRow) -> bool {
    let text = |node: &NodesRow| node.node_type == NodeType::Text as u8;
    if !text(node) || mode::parent(plan, node).is_some_and(|id| text(&plan.node(id))) {
        return false;
    }
    let inherited = |style| -> Option<BindingsRow> {
        mode::ancestry(plan, Some(NodesId(site as u32)))
            .find_map(|id| mode::style(plan, &plan.node(id), style))
    };
    let says = |row: &BindingsRow, word| {
        crate::plan::literal_string(plan, row.expr).is_some_and(|value| value.trim() == word)
    };
    inherited(StyleId::Fit).is_some_and(|row| !says(&row, "none"))
        && !inherited(StyleId::WhiteSpace).is_some_and(|row| says(&row, "nowrap"))
}

#[cfg(test)]
mod tests;
