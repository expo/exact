//! Per-instance arm-local and framed-component state lowering for the static web route runtime.
use crate::events::Template;
use crate::plan::Plan;
use exact_plan::RegionKind;
use serde_json::json;

use super::{commit_body, enabled, kept, select_template, InstanceSlots};

#[path = "route_covered.rs"]
pub(crate) mod covered;

/// A task needs a mount that ends with its component. State that a visit keeps outlives it.
const CLOCK_MOUNT: &str = "function clockMount(identity){(/*graph{*/routeSeen.locals??=new Set()/*}else{*/routeSeen/*}graph*/).add(identity);if(!routeLocals.has(identity))routeLocals.set(identity,{});return identity;}";

/// A row or a repeated fill can extend the key of the component that owns the state.
fn extends_state_key(plan: &Plan) -> bool {
    let owners: std::collections::BTreeSet<_> = plan
        .component_def_frames
        .iter()
        .filter(|df| df.slots.len > 0)
        .map(|df| plan.component_def(df.def).arm)
        .collect();
    let lists = plan
        .regions
        .iter()
        .filter(|r| r.kind == RegionKind::Each)
        .flat_map(|r| plan.lexical_arms(r.arm))
        .map(|(arm, _)| arm);
    lists
        .chain(plan.keyed_fill_arms())
        .any(|arm| owners.contains(&arm))
}

// A shared component body can belong to a row through any of its callers.
fn repeated_default(plan: &Plan, reached: &[u32]) -> bool {
    let mut pending: Vec<_> = reached
        .iter()
        .filter_map(|&id| {
            let owner = plan.slots[id as usize].owner?;
            (!plan.delayed_slot(id as usize) && !plan.conditional_mutations().contains_key(&id))
                .then_some(owner)
        })
        .collect();
    let callers = std::cell::LazyCell::new(|| kept::callers(plan));
    let mut seen = std::collections::BTreeSet::new();
    while let Some(owner) = pending.pop() {
        if !seen.insert(owner) {
            continue;
        }
        if plan.repeated(Some(owner)) {
            return true;
        }
        for (_, region) in plan.arm_path(Some(owner)) {
            if let Some(arms) = callers.get(&region) {
                pending.extend(arms.iter().flatten().copied());
            }
        }
    }
    false
}

pub(crate) struct InstancePaths {
    depths: Vec<isize>,
    pub(crate) cache: bool,
}

impl InstanceSlots<'_> {
    pub(crate) fn paths(&self, plan: &Plan, development: bool) -> InstancePaths {
        let framed = |owner| {
            plan.component_def_frames
                .iter()
                .any(|df| plan.component_def(df.def).arm == owner)
        };
        let reached = crate::resource::slots(plan);
        let mut depths = Vec::with_capacity(reached.len());
        for (i, &id) in reached.iter().enumerate() {
            let arm = plan.slots[id as usize].owner;
            let depth = if let Some(depth) = self.kept_depth(i) {
                depth as isize
            } else if arm.is_some_and(framed) {
                -1
            } else {
                plan.repeat_regions(arm).count() as isize
            };
            depths.push(depth);
        }
        // Four root calls save more bytes than the turn-local path table.
        let cache = !development
            && plan.router.is_none()
            && depths.contains(&-1)
            && plan.keyed_fills().is_empty()
            && plan
                .component_uses
                .iter()
                .filter(|u| plan.caller_arm(u).is_none())
                .nth(3)
                .is_some();
        InstancePaths { depths, cache }
    }
}

pub(crate) fn instances(
    plan: &Plan,
    (head, tail): (&mut String, &mut String),
    view: String,
    development: bool,
    startup: bool,
    routed: bool,
    (slots, paths): (&InstanceSlots<'_>, InstancePaths),
) -> Result<String, String> {
    let reached = crate::resource::slots(plan);
    if plan.facts.cold_region.is_some() {
        return Ok(view);
    }
    let mut local_slots = plan
        .slots
        .iter()
        .enumerate()
        .filter(|(_, s)| s.owner.is_some());
    let mutations = plan.conditional_mutations();
    let initializers = local_slots.clone().any(|(id, _)| plan.delayed_slot(id))
        || plan.direct_local_defaults()
            && reached
                .iter()
                .any(|&id| plan.slots[id as usize].owner.is_some() && !mutations.contains_key(&id));
    let snapshot = slots.snapshot(plan);
    let mut runtime = kept::instances(plan, development, initializers, startup, slots);
    let own = slots.keeps();
    let graph = plan.facts.binding_graph.get();
    let observers = !mutations.is_empty();
    if graph {
        runtime = crate::bindings::scope_runtime(plan, &runtime, snapshot.then_some(reached.len()));
        if observers {
            runtime.patch("routeLocals.delete(k);", "detachMutation(k);")?;
        }
    }
    let depths = &paths.depths;
    let framed_slots = depths.contains(&-1);
    let uniform = !development
        && plan.router.is_none()
        && framed_slots
        && !own
        && reached
            .iter()
            .zip(depths)
            .all(|(&id, &depth)| depth < 0 || plan.slots[id as usize].owner.is_none());
    if framed_slots {
        let path = if paths.cache {
            head.push_str("let paths;");
            "(paths||{})[key]??=JSON.parse(key||'[]')"
        } else {
            "JSON.parse(key||'[]')"
        };
        // Slice a fresh prefix for each owner. Rows and shown children
        // extend the path after the last component step.
        let prefix = match (extends_state_key(plan), uniform) {
            (false, true) => path.to_owned(),
            (true, true) => format!("(p=>p.slice(0,p.findLastIndex(s=>s[0]==='u')+1))({path})"),
            (true, false) => format!("(p=>p.slice(0,routeDepth[slot]<0?p.findLastIndex(s=>s[0]==='u')+1:routeDepth[slot]))({path})"),
            (false, false) if !paths.cache => format!("(routeDepth[slot]<0?{path}:{path}.slice(0,routeDepth[slot]))"),
            (false, false) => format!("(p=>routeDepth[slot]<0?p:p.slice(0,routeDepth[slot]))({path})"),
        };
        runtime.patch("JSON.parse(key||'[]').slice(0,routeDepth[slot])", &prefix)?;
    }
    if initializers {
        if own {
            runtime.patch("keptValue(slot,key)", "keptValue(slot,key,init)")?;
        }
        // Kept visits and early input replay refer to init by name. With only
        // delayed locals, the fallback is always null (sources::initial).
        let shared = own || plan.facts.adoption.get().is_some_and(|a| a.locals);
        let (signature, value) = if shared || local_slots.any(|(id, _)| !plan.delayed_slot(id)) {
            (
                "function routeLocal(slot,key,init){",
                "{value:init?init():read()[slot]}",
            )
        } else {
            ("function routeLocal(slot,key,f){", "{value:f?f():null}")
        };
        runtime.patch("function routeLocal(slot,key){", signature)?;
        runtime.patch("{value:read()[slot]}", value)?;
    }
    if !plan.component_def_timers.is_empty() {
        let mounts = crate::component_factories::mounts_tasks(plan, slots);
        tail.patch(
            "routeLocals=new Map(saved.instances);",
            "routeLocals=new Map(saved.instances);clockDraft=new Map(clockRows);",
        )?;
        runtime.push_if(mounts, &select_template(CLOCK_MOUNT, "graph", graph));
        runtime.patch(
            "routeLocals.set(identity,{value:",
            "routeLocals.set(identity,{identity,value:",
        )?;
    }
    let locals = !enabled(plan) || own || slots.ordinary;
    if snapshot && locals && !uniform {
        head.push_str(&format!("const routeDepth={};", json!(depths)));
    }
    let runtime = select_template(&runtime, "ordinary-local", !own || slots.ordinary);
    let mut runtime = select_template(&runtime, "route-locals", locals);
    // read() copies every slot. For wide pages, pay that cost once per view
    // with new rows. Outside a view (false), actions still read live state.
    let share = !development
        && reached.len() >= 64
        && !plan.direct_local_defaults()
        && runtime.contains("read()[slot]")
        && repeated_default(plan, reached);
    if share {
        head.push_str("let defaults=false;");
        runtime = runtime.replace(
            "read()[slot]",
            "(defaults===false?read():(defaults??=read()))[slot]",
        );
    }
    head.push_str(&runtime);
    head.push_str(&crate::visit_inputs::runtime(
        plan,
        own,
        !own || slots.ordinary,
    )?);
    let commit = commit_body(plan, routed);
    if snapshot {
        *tail = kept::wire(std::mem::take(tail), commit, own)?;
    }
    let scope = if graph {
        *tail = crate::bindings::scope_wire(plan, tail, commit, snapshot)?;
        "scopeNew()"
    } else {
        if observers {
            tail.patch(
                "if(!routeSeen.has(key))routeLocals.delete(key);",
                "if(!routeSeen.has(key))detachMutation(key);",
            )?;
        }
        "new Set()"
    };
    let covered = covered::before_view(plan);
    if share {
        Ok(format!(
            "{{{covered}routeSeen={scope};defaults=null;try{{return {view}}}finally{{defaults=false}}}}"
        ))
    } else {
        Ok(format!("{{{covered}routeSeen={scope};return {view}}}"))
    }
}
