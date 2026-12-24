//! The viewport policy a document states before it has layout.
use crate::active::{reads_resource, walk};
use crate::bindings::constant_value;
use crate::expr::{lower, Scope};
use crate::plan::Plan;
use exact_kernel_style::PropId;
use exact_plan::{BindingKind, Code, Opcode, Value};

/// Write each `viewport-fit` as a constant where the app declares `document_fit`. A fit that
/// reads state or a resource takes that value on the root and stays as it is elsewhere, for
/// `viewport_meta` to refuse. The page then has no fit to compute or to watch.
pub(crate) fn settle_fits(compiled: &mut exact_plan::Plan, document_fit: &str) {
    let plan = Plan::new(compiled);
    let mut settled = Vec::new();
    for node in plan.nodes.iter() {
        for id in node.bindings.iter() {
            let binding = plan.binding(id);
            if binding.kind != BindingKind::Prop
                || binding.id != PropId::ViewportFit as u16
                || crate::plan::literal_string(&plan, binding.expr).is_some()
            {
                continue;
            }
            let value = known(&plan, binding.expr).or_else(|| {
                (node.parent.is_none() && node.arm.is_none() && live(&plan, binding.expr))
                    .then(|| Value::str(document_fit))
            });
            settled.extend(value.filter(|v| v.as_str().is_some()).map(|v| (id, v)));
        }
    }
    for (id, value) in settled {
        let expr = crate::viewport_pointer::literal(compiled, &value);
        let row = &mut compiled.bindings.to_mut()[id.0 as usize];
        let old = std::mem::replace(&mut row.expr, expr);
        let mut shared = false;
        compiled.each_code(&mut |code| shared |= code == old);
        if !shared {
            // Later passes look for resource reads in all the code of a plan.
            let body = old.offset as usize..(old.offset + old.len) as usize;
            compiled.code_mut()[body].fill(Opcode::Return as u8);
        }
    }
}

fn known(plan: &Plan, code: Code) -> Option<Value> {
    // Lowering reads through a `let` of the view, which the evaluator cannot run.
    let printed = lower(plan, code, &Scope::default()).ok();
    printed
        .and_then(|text| serde_json::from_str::<String>(&text).ok())
        .map(|value| Value::str(&value))
        .or_else(|| constant_value(plan, code))
}

fn live(plan: &Plan, code: Code) -> bool {
    walk(plan, vec![code])
        .iter()
        .any(|op| op.op == Opcode::LoadSlot || reads_resource(op.op))
}

/// The viewport tag's values after the width and scale. Every fit must agree with
/// `document_fit`, the app's own choice for its standalone documents.
pub(crate) fn viewport_meta(
    plan: &Plan,
    fragment: bool,
    document_fit: Option<&str>,
) -> Result<String, (usize, String)> {
    let root = plan.nodes.iter().position(|node| node.parent.is_none());
    let mut content = String::new();
    for (prop, name, choices) in [
        (
            PropId::ViewportFit,
            "viewport-fit",
            ["auto", "contain", "cover"],
        ),
        (
            PropId::InteractiveWidget,
            "interactive-widget",
            ["resizes-content", "resizes-visual", "overlays-content"],
        ),
    ] {
        if fragment && prop == PropId::ViewportFit {
            continue;
        }
        let mut selected = document_fit
            .filter(|_| prop == PropId::ViewportFit)
            .map(str::to_owned);
        for (site, node) in plan.nodes.iter().enumerate() {
            for binding in crate::plan::bindings(plan, &node)
                .filter(|binding| binding.kind == BindingKind::Prop && binding.id == prop as u16)
            {
                if prop == PropId::InteractiveWidget && (fragment || root != Some(site)) {
                    return Err((
                        site,
                        format!("{name} belongs on the first root of a standalone document"),
                    ));
                }
                let value: String = lower(plan, binding.expr, &Scope::default())
                    .ok()
                    .and_then(|value| serde_json::from_str(&value).ok())
                    .ok_or_else(|| (site, format!("{name} needs constant document metadata")))?;
                if !choices.contains(&value.as_str())
                    || selected.as_ref().is_some_and(|old| old != &value)
                {
                    return Err((
                        site,
                        format!(
                            "{name} conflicts or has an invalid value {value:?}; choose one of {}",
                            choices.join(", ")
                        ),
                    ));
                }
                selected = Some(value);
            }
        }
        if let Some(value) = selected {
            content.push_str(&format!(",{name}={value}"));
        }
    }
    Ok(content)
}
