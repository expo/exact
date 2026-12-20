//! Per-instance arm-local and framed-component state lowering for the static web route runtime.
use crate::plan::Plan;
use serde_json::json;

use super::{checked_route_hooks, commit_body, enabled, kept, select_template, InstanceSlots};

pub(crate) fn instances(
    plan: &Plan,
    (head, tail): (&mut String, &mut String),
    view: String,
    development: bool,
    startup: bool,
    routed: bool,
    slots: &InstanceSlots<'_>,
) -> Result<String, String> {
    let reached = crate::resource::slots(plan);
    let mut depths = vec![0isize; reached.len()];
    let mut framed_slots = false;
    for (i, id) in reached.iter().enumerate() {
        let mut arm = plan.slots[*id as usize].owner;
        if let Some(depth) = slots.kept_depth(i) {
            depths[i] = depth as isize;
            continue;
        }
        if arm.is_some_and(|owner| {
            plan.component_def_frames
                .iter()
                .any(|df| plan.component_def(df.def).arm == owner)
        }) {
            depths[i] = -1;
            framed_slots = true;
            continue;
        }
        while let Some(a) = arm {
            let region = plan.region(plan.arm(a).region);
            depths[i] += isize::from(region.kind == exact_plan::RegionKind::Each);
            arm = region.arm;
        }
    }
    if plan.facts.cold_region.is_some() {
        return Ok(view);
    }
    let delayed = plan
        .slots
        .iter()
        .any(|s| s.owner.is_some() && crate::resource::sources::delayed(plan, s));
    let snapshot = slots.snapshot(plan);
    let runtime = kept::instances(plan, development, delayed, startup, slots);
    let own = slots.keeps();
    let runtime = if plan.facts.binding_graph.get() {
        crate::bindings::scope_runtime(plan, &runtime, snapshot.then_some(reached.len()))?
    } else {
        runtime
    };
    let runtime = if framed_slots {
        checked_route_hooks(
            runtime,
            &[(
                "JSON.parse(key||'[]').slice(0,routeDepth[slot])",
                "(routeDepth[slot]<0?JSON.parse(key||'[]'):JSON.parse(key||'[]').slice(0,routeDepth[slot]))",
            )],
        )?
    } else {
        runtime
    };
    let runtime = if delayed {
        let runtime = if own {
            checked_route_hooks(
                runtime,
                &[("keptValue(slot,key)", "keptValue(slot,key,init)")],
            )?
        } else {
            runtime
        };
        checked_route_hooks(
            runtime,
            &[
                (
                    "function routeLocal(slot,key){",
                    "function routeLocal(slot,key,init){",
                ),
                ("{value:read()[slot]}", "{value:init?init():read()[slot]}"),
            ],
        )?
    } else {
        runtime
    };
    let route_enabled = enabled(plan);
    let locals = !route_enabled
        || reached
            .iter()
            .any(|&id| plan.slots[id as usize].owner.is_some());
    if snapshot && locals {
        head.push_str(&format!("const routeDepth={};", json!(depths)));
    }
    let runtime = select_template(&runtime, "ordinary-local", !own || slots.ordinary);
    head.push_str(&select_template(&runtime, "route-locals", locals));
    let commit = commit_body(plan, routed);
    if snapshot {
        *tail = kept::wire(std::mem::take(tail), commit, own)?;
    }
    let scope = if plan.facts.binding_graph.get() {
        *tail = crate::bindings::scope_wire(plan, tail, commit, snapshot)?;
        "scopeNew()"
    } else {
        "new Set()"
    };
    Ok(format!("{{routeSeen={scope};return {view}}}"))
}
