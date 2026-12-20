//! Collect the rules a document's animation shorthands can name (LLP 1055 D5).
use crate::{lowering, plan::Plan};
use exact_kernel_style::StyleId;
use exact_motion::animation::Animations;
use exact_plan::{BindingKind, BindingsRow};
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

fn animations<'a>(plan: &'a Plan) -> impl Iterator<Item = BindingsRow> + 'a {
    let looks = plan
        .looks
        .iter()
        .filter(|look| plan.baked_site(&plan.node(look.node)))
        .flat_map(|look| look.bindings.iter().map(|id| plan.binding(id)));
    plan.view_bindings()
        .chain(looks)
        .filter(|b| b.kind == BindingKind::Style && ANIMATIONS.contains(&b.id))
}

pub(crate) fn stylesheet(plan: &Plan) -> String {
    if plan.keyframes.is_empty() {
        return String::new();
    }
    let mut used = BTreeSet::new();
    let dynamic = animations(plan).any(|b| {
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

pub(crate) fn exits(plan: &Plan) -> bool {
    animations(plan).any(|b| b.id == StyleId::ExitAnimation as u16)
}

/// Measure siblings before placement, inside the recursive writer even when
/// a focus guard wraps the outer patch (LLP 1172.011 E10).
pub(crate) fn wire(dom: &mut String) -> Result<(), String> {
    const PATCH: &str = "function patch(parent,rows";
    let (prefix, signature) = dom
        .split_once(PATCH)
        .ok_or("Restore the keyed patch for exit animations")?;
    let body = signature.find('{').ok_or("Restore the keyed patch body")?;
    let offset = prefix.len() + PATCH.len() + body + 1;
    dom.insert_str(offset, "const leaving=exitBoxes(parent,rows);");
    let runtime: String = include_str!("exit-animation.js")
        .lines()
        .map(str::trim_start)
        .filter(|line| !line.starts_with("//"))
        .collect();
    dom.insert_str(0, &runtime);
    Ok(())
}
