//! Collect the rules a document's animation shorthands can name (LLP 1055 D5).
use crate::{lowering, plan::Plan};
use exact_kernel_style::StyleId;
use exact_motion::animation::Animations;
use exact_plan::BindingKind;
use std::collections::BTreeSet;

const ANIMATIONS: [u16; 2] = [StyleId::Animation as u16, StyleId::ExitAnimation as u16];

fn names(value: &lowering::Expr, used: &mut BTreeSet<String>) -> Option<()> {
    match value {
        lowering::Expr::Text(text) => {
            used.extend(Animations::parse(text).ok()?.0.into_iter().map(|a| a.name));
            Some(())
        }
        lowering::Expr::Choose(_, yes, no) => {
            names(yes, used)?;
            names(no, used)
        }
        _ => None,
    }
}

pub(crate) fn stylesheet(plan: &Plan) -> String {
    if plan.keyframes.is_empty() {
        return String::new();
    }
    let looks = plan
        .looks
        .iter()
        .filter(|look| plan.baked_site(&plan.node(look.node)))
        .flat_map(|look| look.bindings.iter().map(|id| plan.binding(id)));
    let mut used = BTreeSet::new();
    let dynamic = plan
        .view_bindings()
        .chain(looks)
        .filter(|b| b.kind == BindingKind::Style && ANIMATIONS.contains(&b.id))
        .any(|b| {
            lowering::lower(plan, b.expr)
                .ok()
                .and_then(|body| names(&body.value, &mut used))
                .is_none()
        });
    // A child must not inherit the exit its removed ancestor plays.
    let mut css = if exits(plan) {
        "@property --exact-exit-animation{syntax:'*';inherits:false}".to_owned()
    } else {
        String::new()
    };
    for rule in &plan.keyframes {
        let name = plan.str(rule.name);
        if dynamic || used.contains(name) {
            css.push_str("@keyframes ");
            cssparser::serialize_identifier(name, &mut css).expect("write to string");
            css.push('{');
            css.push_str(plan.str(rule.css));
            css.push('}');
        }
    }
    css
}

/// Whether a node can name an exit animation, which the patch then plays
/// before it removes the node (LLP 1063).
pub(crate) fn exits(plan: &Plan) -> bool {
    plan.view_bindings()
        .chain(
            plan.looks
                .iter()
                .flat_map(|look| look.bindings.iter().map(|id| plan.binding(id))),
        )
        .any(|b| b.kind == BindingKind::Style && b.id == ANIMATIONS[1])
}
