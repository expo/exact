//! The names under which a page of `exact dev` hands its state to the next build (LLP 1243.001 D7).
use crate::events::Template;
use crate::{census::Census, plan::Plan, sanitize::escape_inline_script};
use exact_plan::{ArmsId, Opcode, RegionKind};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Names that repeat in one owner count on, in source order.
#[derive(Default)]
struct Names(BTreeMap<String, usize>);

impl Names {
    fn next(&mut self, name: String) -> String {
        let count = self.0.entry(name.clone()).or_default();
        *count += 1;
        match *count {
            1 => name,
            n => format!("{name}#{n}"),
        }
    }
}

/// Only `exact dev` replaces an open page. A canvas world keeps a state that no later build can take.
fn enabled(plan: &Plan, census: &Census) -> bool {
    let facts = &plan.facts;
    let apart = facts.worlds.enabled() || facts.cold_region.is_some();
    census.development && census.dev_previews && !census.edit_only && !apart
}

/// Lets the turn that opens a page take over the state of the last one. The data split needs a
/// `turn` that nothing assigns, so the calls are a part of it.
pub(crate) fn turn(plan: &Plan, census: &Census, runtime: &mut String) -> Result<(), String> {
    if !enabled(plan, census) {
        return Ok(());
    }
    runtime.patch_all(&[
        (
            "/*mode.body*/",
            "r.exactLive?.open?.();/*mode.body*/r.exactLive?.visit?.();",
        ),
        (
            "/*turn.commands*/",
            "r.exactLive?.adopt?.(prepared);/*turn.commands*/",
        ),
        ("/*turn.commit*/", "r.exactLive?.settle?.();/*turn.commit*/"),
    ])
}

/// Notes each write of an instance's state, which tells a changed value from a late initial one.
pub(crate) fn writes(plan: &Plan, census: &Census, runtime: &mut String) -> Result<(), String> {
    let write = "function routeWrite(slot,key,value){";
    if !enabled(plan, census) || !runtime.contains(write) {
        return Ok(());
    }
    runtime.after(write, "r.exactLive?.wrote(slot,key);")
}

/// What the page's documents admitted when they loaded. A page that needs anything else reloads.
fn needs(plan: &Plan) -> Value {
    let (modules, app) = (&plan.facts.modules, &plan.facts.app_module);
    json!([
        modules.grants,
        modules.loaders.keys().collect::<Vec<_>>(),
        app.fetch_origins,
        plan.facts.links_wasm(),
    ])
}

pub(crate) fn runtime(plan: &Plan, census: &Census, reached: &[u32]) -> Result<String, String> {
    if !enabled(plan, census) {
        return Ok(String::new());
    }
    let sent: Vec<_> = plan.mutations.iter().map(|row| row.slot.0).collect();
    let visits: Vec<_> = plan.visit_status().map(|(slot, ..)| slot.0).collect();
    let system = [plan.router, plan.locale, plan.format];
    let mut names = Names::default();
    let mut slots = Vec::new();
    for &id in reached {
        let row = &plan.slots[id as usize];
        let own = sent.contains(&id)
            || visits.contains(&id)
            || system.iter().flatten().any(|slot| slot.0 == id);
        slots.push(if own {
            Value::Null
        } else {
            let mut name = named(&mut names, plan, row.name, row.ty)?;
            if let (Some(name), true) = (name.as_array_mut(), plan.delayed_slot(id as usize)) {
                name.push(json!(
                    ["root", "instance"][usize::from(row.owner.is_some())]
                ));
            }
            name
        });
    }
    let mut names = Names::default();
    let mut resources = Vec::new();
    for row in plan.resources.iter() {
        resources.push(if crate::resource::sources::platform(plan, row) {
            Value::Null
        } else {
            named(&mut names, plan, row.name, row.ty)?
        });
    }
    let mut names = Names::default();
    let mut mutations = Vec::new();
    for row in plan.mutations.iter() {
        mutations.push(if plan.slots[row.slot.0 as usize].owner.is_some() {
            Value::Null
        } else {
            named(&mut names, plan, row.name, row.ty)?
        });
    }

    let owners: BTreeMap<_, _> = plan
        .component_defs
        .iter()
        .map(|def| (def.arm.0, plan.str(def.name)))
        .collect();
    let owner = |arm: Option<ArmsId>| {
        let mut around = plan.arm_path(arm);
        around
            .find_map(|(arm, _)| owners.get(&arm.0).copied())
            .unwrap_or("")
    };
    let mut names = Names::default();
    let uses: Vec<_> = plan
        .component_uses
        .iter()
        .map(|call| {
            let name = plan.str(plan.component_def(call.def).name);
            names.next(format!("{}/{name}", owner(plan.caller_arm(call))))
        })
        .collect();
    // An edit can add a loop over plain elements without moving the rows that hold state.
    let holders = (plan.component_uses.iter().map(|call| plan.caller_arm(call)))
        .chain(plan.slots.iter().map(|slot| slot.owner))
        .flat_map(|arm| plan.lexical_arms(arm))
        .map(|(_, region)| region.0 as usize)
        .collect::<BTreeSet<_>>();
    let loops: BTreeMap<_, _> = (holders.into_iter())
        .map(|id| (id, &plan.regions[id]))
        .filter(|(_, row)| row.kind == RegionKind::Each)
        .map(|(id, row)| {
            let list = read(plan, row.subject);
            (id, names.next(format!("{}/for {list}", owner(row.arm))))
        })
        .collect();

    let print = |value: Value| escape_inline_script(&value.to_string());
    let needs = print(Value::String(needs(plan).to_string()));
    let mut script = crate::events::compact_script(include_str!("live-page.js"));
    script.patch_all(&[
        ("/*needs*/", &needs),
        ("/*slots*/", &print(slots.into())),
        ("/*resources*/", &print(resources.into())),
        ("/*mutations*/", &print(mutations.into())),
        ("/*uses*/", &print(json!(uses))),
        ("/*loops*/", &print(json!(loops))),
    ])?;
    Ok(script)
}

/// The first state, derived value or answer that an expression reads.
fn read<'a>(plan: &'a Plan<'_>, code: exact_plan::Code) -> &'a str {
    let mut steps = exact_plan::bytecode::instructions(plan.code(code)).filter_map(Result::ok);
    let name = steps.find_map(|op| {
        let id = op.args[0] as usize;
        match op.op {
            Opcode::LoadSlot => Some(plan.slots[id].name),
            Opcode::LoadDerive => Some(plan.derives[id].name),
            Opcode::LoadResource => Some(plan.resources[id].name),
            _ => None,
        }
    });
    name.map_or("", |name| plan.str(name))
}

fn named(
    names: &mut Names,
    plan: &Plan,
    name: exact_plan::StrId,
    ty: exact_plan::TypesId,
) -> Result<Value, String> {
    let shape = exact_plan_observe::type_shape(plan, ty)?;
    Ok(json!([names.next(plan.str(name).to_owned()), &shape[..16]]))
}

#[cfg(test)]
#[path = "live_page_tests.rs"]
mod tests;
