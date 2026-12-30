//! `-exact-animation-start-time`: the start of an element's animations on the clock of
//! `performanceNow()`, which is the clock of the document's timeline.

use crate::{plan::Plan, scroll_start::BoxScript};
use exact_kernel_style::StyleId;
use exact_plan::BindingKind;

pub(crate) const ATTRIBUTE: &str = "data-exact-start";

pub(crate) const SCRIPT: BoxScript = BoxScript {
    attribute: ATTRIBUTE,
    source: include_str!("animation-start.js"),
    holds: |plan: &Plan, _, node| {
        let mut bindings = node.bindings.iter();
        bindings.any(|id| {
            let binding = plan.binding(id);
            binding.kind == BindingKind::Style && binding.id == StyleId::AnimationStartTime as u16
        })
    },
    added: "const starts=new MutationObserver(find);starts.observe(root,{childList:true,subtree:true,attributeFilter:['data-exact-start','style','class']});",
    ended: "starts.disconnect();",
};
