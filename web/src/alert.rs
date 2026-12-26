//! What an alert shows beyond its rows: its `aria-label` as the question, as the platform's own
//! alert does, and a plain look while its author has styled nothing on the dialog.
use super::{binding, idref, literal};
use crate::{control_emission::pick, plan::Plan};
use exact_kernel_style::PropId::{
    AccessibilityLabel, AccessibilityLabelledBy, AccessibilityRole, Text,
};
use exact_plan::{BindingKind, NodesId};

pub(super) const MARK: &str = "data-exact-alert";

/// The words of [`MARK`] on the alert at `site`, with their rules in the page.
pub(super) fn words(plan: &Plan, site: usize) -> Option<String> {
    let id = NodesId(site as u32);
    let styled = crate::plan::bindings(plan, &plan.node(id)).any(|b| {
        b.written && (b.kind == BindingKind::Style || super::paint_parts::is_material(&b))
    });
    let words = [pick(!styled, "plain"), pick(asks(plan, id), "ask")];
    let words = words.join(" ").trim().to_owned();
    if words.is_empty() || !crate::projection::styles::dialog(plan, site) {
        return None;
    }
    let rules = include_str!("alert.css").lines().skip(1).collect();
    plan.facts.part_rules.borrow_mut().insert(rules);
    Some(words)
}

/// Whether the question shows nowhere yet: no heading in the alert and no text that repeats it.
fn asks(plan: &Plan, id: NodesId) -> bool {
    let site = id.0 as usize;
    let Some(label) = binding(plan, site, AccessibilityLabel) else {
        return false;
    };
    let question = literal(plan, site, AccessibilityLabel);
    let blank = question.as_ref().is_some_and(|q| q.trim().is_empty());
    let shown = |(row, node): (usize, exact_plan::NodesRow)| {
        let repeats = binding(plan, row, Text).is_some_and(|text| {
            plan.code(text.expr) == plan.code(label.expr)
                || question.is_some() && literal(plan, row, Text) == question
        });
        (repeats || literal(plan, row, AccessibilityRole).as_deref() == Some("heading"))
            && crate::mode::ancestry(plan, node.parent).any(|parent| parent == id)
            && idref::field::shown(plan, node.arm)
    };
    !blank
        && binding(plan, site, AccessibilityLabelledBy).is_none()
        && !plan.nodes.iter().enumerate().any(shown)
}
