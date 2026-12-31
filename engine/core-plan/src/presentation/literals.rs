//! Presentation changes that leave the running program intact (LLP 1231.000 D30).
use crate::{sites::BindingKey, translate, Links, PlanRef};
use exact_plan::{bytecode::instructions, BindingKind, Opcode, Operand, Plan};
use exact_schema::PropId;
use std::collections::BTreeSet;

/// Keep table rows and string ids fixed. Only literal text and
/// style operands private to presentation may change. A query or action can
/// share either a string or a bytecode range with a label.
pub fn interface(plan: &Plan) -> Result<Plan, String> {
    literal_interface(plan, true, &BTreeSet::new())
}

/// A staged Android host can specialize layout and text support on any style value.
pub fn text_interface(plan: &Plan) -> Result<Plan, String> {
    literal_interface(plan, false, &BTreeSet::new())
}

fn literal_interface(
    plan: &Plan,
    allow_styles: bool,
    labels: &BTreeSet<u32>,
) -> Result<Plan, String> {
    let mut fixed = plan.clone();
    for (index, b) in fixed.bindings.to_mut().iter_mut().enumerate() {
        if labels.contains(&(index as u32)) {
            b.expr = Default::default();
            continue;
        }
        if !(allow_styles && b.kind == BindingKind::Style
            || b.kind == BindingKind::Prop && b.id == PropId::Text as u16)
        {
            continue;
        }
        let mut body = exact_plan::bytecode::instructions_of(plan.code_at(b.expr));
        if let Some(Ok(i)) = body.next() {
            if matches!(i.op, Opcode::Str | Opcode::Number)
                && body
                    .next()
                    .is_some_and(|v| v.is_ok_and(|v| v.op == Opcode::Return))
                && body.next().is_none()
            {
                b.expr = Default::default();
            }
        }
    }
    let mut keep = vec![false; plan.strings.len()];
    fixed.each_table_string(&mut |s| keep[s.0 as usize] = true);
    // The compiler interns identical expressions. A label may stop sharing
    // a literal with a query, shifting the offsets of all later programs.
    let mut moved = std::collections::HashMap::new();
    let mut code = Vec::new();
    let mut valid = true;
    fixed.each_code_mut(&mut |c| {
        if !valid || c.len == 0 {
            return;
        }
        if let Some(offset) = moved.get(c) {
            c.offset = *offset;
            return;
        }
        let body = plan.code_at(*c);
        if code.len() + body.len() > plan.code_len() {
            valid = false;
            return;
        }
        let offset = code.len() as u32;
        moved.insert(*c, offset);
        c.offset = offset;
        code.extend_from_slice(&body);
        for instruction in instructions(&body) {
            let Ok(i) = instruction else {
                valid = false;
                return;
            };
            for (kind, arg) in i.op.operands().iter().zip(i.args) {
                if matches!(kind, Operand::Str) {
                    let Some(used) = keep.get_mut(arg as usize) else {
                        valid = false;
                        return;
                    };
                    *used = true;
                }
            }
        }
    });
    if !valid {
        return Err("Invalid code in a drawing plan.".into());
    }
    fixed.replace_code(code);
    for (index, used) in keep.into_iter().enumerate() {
        if !used {
            fixed.strings.set(index, "");
        }
    }
    Ok(fixed)
}

/// A change is valid only for the exact program from which it was prepared.
pub struct Edit {
    pub(crate) before: PlanRef,
    pub(crate) after: PlanRef,
    pub(crate) sites: BTreeSet<u32>,
}

fn addresses(plan: &Plan) -> Vec<exact_plan::Code> {
    let mut refs = Vec::new();
    plan.each_code(&mut |code| refs.push(code));
    refs
}

fn supported<const SELECT: u32>(
    plan: &Plan,
    binding: &exact_plan::BindingsRow,
    links: Links,
) -> bool {
    use translate::Binding::*;
    let Some(rule) = crate::rule_of(binding, links.selected_columns::<SELECT>()) else {
        return false;
    };
    let Ok(value) = crate::code::Scan::default().literal(&plan.code_at(binding.expr)) else {
        return false;
    };
    matches!(
        translate::binding::<SELECT>(plan, binding, rule, value, links),
        Some(Text(_) | Style(..) | Linked(..) | Clear(_))
    )
}

/// Remove a computed label from the comparison only after checking its entire
/// program. Other references to the same code or string still pin its value.
fn changed_label(
    before: &Plan,
    after: &Plan,
    a: &exact_plan::BindingsRow,
    b: &exact_plan::BindingsRow,
) -> bool {
    use exact_plan::bytecode::{direct, returns_value};
    if a.kind != BindingKind::Prop || a.id != PropId::Text as u16 || a.expr != b.expr {
        return false;
    }
    let body = before.code_at(a.expr);
    if direct(&body, Opcode::Str).is_some() || body != after.code_at(b.expr) {
        return false;
    }
    let mut changed = false;
    let mut ops = crate::code::Scan::instructions(&body).peekable();
    while let Some(op) = ops.next() {
        for (kind, arg) in op.op.operands().iter().zip(op.args) {
            if !matches!(kind, Operand::Str)
                || before.strings.get(arg as usize) == after.strings.get(arg as usize)
            {
                continue;
            }
            // A guard, lookup key or function argument must retain its value.
            // A suffix may be joined to the preceding text before it returns.
            if op.op != Opcode::Str {
                return false;
            }
            ops.next_if(|next| next.op == Opcode::Concat);
            if !ops
                .peek()
                .is_some_and(|next| returns_value(&body, next.pc) == Some(true))
            {
                return false;
            }
            changed = true;
        }
    }
    changed
}

impl Edit {
    /// Development saves can also repaint the results of unchanged text expressions.
    pub fn prepare_save<const SELECT: u32>(
        before: PlanRef,
        after: PlanRef,
        links: Links,
    ) -> Result<Self, String> {
        let mut labels = BTreeSet::new();
        for (index, (a, b)) in before
            .bindings
            .iter()
            .zip(after.bindings.iter())
            .enumerate()
        {
            if changed_label(&before, &after, &a, &b) {
                labels.insert(index as u32);
            }
        }
        Self::checked::<SELECT>(before, after, links, labels)
    }

    /// The release digest permits relocating code. Retained callbacks still
    /// address the old byte ranges, so a live edit must also keep those ranges.
    pub fn prepare<const SELECT: u32>(
        before: PlanRef,
        after: PlanRef,
        links: Links,
    ) -> Result<Self, String> {
        Self::checked::<SELECT>(before, after, links, BTreeSet::new())
            .map_err(|why| format!("Open this release on the next launch. {why}"))
    }

    fn checked<const SELECT: u32>(
        before: PlanRef,
        after: PlanRef,
        links: Links,
        mut sites: BTreeSet<u32>,
    ) -> Result<Self, String> {
        if addresses(&before) != addresses(&after)
            || literal_interface(&before, true, &sites)?.encode()
                != literal_interface(&after, true, &sites)?.encode()
        {
            return Err("The app structure, logic or code addresses changed.".into());
        }
        #[cfg(exact_date_metrics)]
        crate::check_date_limits(&before, &after)?;
        for (i, (a, b)) in before
            .bindings
            .iter()
            .zip(after.bindings.iter())
            .enumerate()
        {
            if crate::literal_value(&before, &a) == crate::literal_value(&after, &b) {
                continue;
            }
            if !supported::<SELECT>(&before, &a, links) || !supported::<SELECT>(&after, &b, links) {
                return Err(format!("Binding {i} requires a new mount."));
            }
            sites.insert(i as u32);
        }
        Ok(Self {
            before,
            after,
            sites,
        })
    }
}

/// Whether `b` can say no more than that root tabs or an `aside` may be a sidebar. A host without
/// native sidebar projection draws the authored element where it is written.
pub fn optional_sidebar(
    plan: &Plan,
    node: &exact_plan::NodesRow,
    b: &exact_plan::BindingsRow,
) -> bool {
    if !b.is_prop(PropId::ToolbarPlacement) {
        return false;
    }
    let aside = super::node_bindings(plan, node)
        .any(|p| p.is_prop(PropId::SemanticTag) && p.direct_text(plan) == Some("aside"));
    crate::literal_values(plan, b).is_some_and(|all| {
        (all.iter()).all(|v| {
            matches!(v.as_str(), Some("" | "sidebar-adaptable"))
                || (aside && v.as_str() == Some("sidebar"))
        })
    })
}
