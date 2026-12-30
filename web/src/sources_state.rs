//! The first value of each state slot, and why a slot cannot have one.
use super::*;

pub(crate) fn constant(plan: &Plan, slot: &exact_plan::SlotsRow) -> bool {
    use exact_plan::Opcode::*;
    exact_plan::bytecode::instructions(plan.code(slot.init)).all(|i| {
        i.is_ok_and(|i| {
            crate::derive::literal_op(i.op)
                || matches!(i.op, Unit | BindLocal | LoadLocal | DropLocal | Field)
        })
    })
}

pub(super) fn state<'a>(plan: &'a Plan, index: u32) -> Checked<&'a exact_plan::SlotsRow> {
    use exact_plan::Opcode::*;
    #[cfg(test)]
    crate::census::record_visit(&plan.facts.publication_work.initializer_visits);
    let slot = plan
        .slots
        .get(index as usize)
        .ok_or("initializer slot is absent")?;
    if slot.persist && slot.owner.is_some() {
        return Err(crate::list_maximum::without_carrier(
            plan,
            slot.ty,
            plan.str(slot.name),
            "source persisted state needs a session persistence carrier; remove persist",
        ));
    }
    // The first view sets a delayed root slot. Requests and adoption of the saved values
    // come before it. Contract keeps a late slot out of both.
    if slot.owner.is_none() && !slot.late && plan.delayed_slot(index as usize) {
        let requested = || {
            (plan.resources.iter())
                .flat_map(|row| crate::active::resource_inputs(plan, row))
                .any(|code| crate::derive::dependencies(plan, code).contains(&index))
        };
        let early = if slot.persist {
            "persists"
        } else if requested() {
            "is read by a request"
        } else {
            ""
        };
        if !early.is_empty() {
            return Err(format!("source state `{}` {early}, but its initializer waits for a resource, derive or later state; start it from a value that is ready at launch", plan.str(slot.name)));
        }
    }
    for instruction in exact_plan::bytecode::instructions(plan.code(slot.init)) {
        let i = instruction.map_err(|e| format!("source state initializer instruction: {e:?}"))?;
        let allowed = match i.op {
            LoadSlot => {
                let input = i.args[0] as usize;
                let target = &plan.slots[input];
                input < index as usize
                    || plan.router.is_some_and(|r| r.0 as usize == input)
                    || (target.owner.is_none()
                        && (constant(plan, target)
                            || (slot.late || slot.owner.is_some()) && !plan.delayed_slot(input)))
            }
            LoadItem | LoadBound | LoadIndex => slot.owner.is_some(),
            // A validated arithmetic body can read only the arguments checked here.
            CallFn => true,
            Call => exact_plan::Stdlib::from_wire(i.args[0] as u8).is_some_and(|f| {
                matches!(
                    crate::expr::function(f),
                    crate::expr::Disposition::Lowered(_) | crate::expr::Disposition::Elsewhere(_)
                )
            }),
            op => matches!(
                crate::expr::opcode(op),
                crate::expr::Disposition::Lowered(_)
            ),
        };
        if !allowed {
            let read = match i.op {
                LoadSlot => format!(
                    "reads state `{}`",
                    plan.str(plan.slots[i.args[0] as usize].name)
                ),
                op => format!("uses {op:?}"),
            };
            return Err(format!("source state initializer `{}` {read} before its input is available; read earlier state, route inputs, or a resource in an activated component", plan.str(slot.name)));
        }
    }
    Ok(slot)
}

pub(crate) fn initial(plan: &Plan, id: u32, census: &mut crate::census::Census) -> String {
    let site = format!("slot:{id}");
    match state(plan, id) {
        Err(why) => {
            census.refuse(site, why);
            "null".into()
        }
        Ok(_) if plan.delayed_slot(id as usize) => "null".into(),
        Ok(slot) => crate::list_maximum::admit(
            plan,
            slot.ty,
            census.expression(plan, slot.init, &crate::expr::Scope::initializer(), &site),
            plan.str(slot.name),
        ),
    }
}

pub(crate) fn delayed_roots<'a>(plan: &'a Plan) -> impl Iterator<Item = (usize, u32)> + 'a {
    crate::resource::slots(plan)
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, id)| {
            plan.slots[id as usize].owner.is_none() && plan.delayed_slot(id as usize)
        })
}

pub(crate) fn root_initializers(plan: &Plan, census: &mut crate::census::Census) -> Option<String> {
    let body = delayed_roots(plan)
        .map(|(i, id)| {
            let slot = &plan.slots[id as usize];
            let value = census.expression(
                plan,
                slot.init,
                &crate::expr::Scope::default(),
                &format!("slot:{id}"),
            );
            let value = crate::list_maximum::admit(plan, slot.ty, value, plan.str(slot.name));
            format!("s{i}={value};")
        })
        .collect::<String>();
    (!body.is_empty()).then(|| {
        format!("let initialized=false;function initialize(){{if(!initialized){{{body}initialized=true;}}}}")
    })
}
