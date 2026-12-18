use super::*;

/// Project a [`Plan`] at `url` with per-request resource answers from `source` (`exact_data_seam::DataSource`).
/// Each resource whose gate evaluates true (or has no gate) is queried against `source` with its evaluated arguments;
/// resources that return `Err` or `UnknownSource` keep their static/placeholder value so partial SSR still renders.
pub fn project_request_snapshot_indexed<F>(
    index: &Rc<PlanIndex>,
    url: &str,
    cached_routes: Option<Rc<Routes>>,
    slot_overrides: &[(&str, Value)],
    mut query: F,
) -> Result<(DevStyleSnapshot, Vec<(String, Value)>), String>
where
    F: FnMut(&str, &[Value]) -> Result<Value, String>,
{
    let plan = &index.plan;
    let routes = match cached_routes {
        Some(r) => Some(r),
        None => plan
            .router
            .is_some()
            .then(|| Routes::new(plan).map(Rc::new))
            .transpose()?,
    };
    let (resources, resource_is_placeholder) = static_resources(plan);
    let pending_resources = resource_is_placeholder.clone();
    let current_resources = resource_is_placeholder.iter().map(|p| !*p).collect();
    let mut eval = EvalState {
        slots: vec![Value::Unit; plan.slots.len()],
        resources,
        resource_is_placeholder,
        pending_resources,
        current_resources,
        tail: HashMap::new(),
        failed_resources: vec![None; plan.resources.len()],
        pending_mutations: vec![false; plan.mutations.len()],
        mutation_failures: vec![Value::NONE; plan.mutations.len()],
        routes,
        now_ms: 0.0,
        index: Rc::clone(index),
        cached_derives: RefCell::new(vec![None; plan.derives.len()]),
    };
    if let (Some(router_slot), Some(r)) = (plan.router, eval.routes.as_deref()) {
        let initial = r.launch(url).or_else(|_| r.launch("/"))?;
        eval.slots[router_slot.0 as usize] = initial;
    }
    for (i, s) in plan.slots.iter().enumerate() {
        if Some(SlotsId(i as u32)) != plan.router && s.init.len > 0 {
            if let Ok(val) = eval.eval_in(plan, s.init, &[]) {
                eval.slots[i] = val;
            }
        }
    }
    for &(name, ref val) in slot_overrides {
        for (i, s) in plan.slots.iter().enumerate() {
            if s.owner.is_none() && plan.str(s.name) == name {
                eval.slots[i] = val.clone();
            }
        }
    }
    // Settle per-request resources in up to 4 passes so dependent resources see earlier answers.
    let mut settled_answers: Vec<(String, Value)> = Vec::new();
    let mut resolved = vec![false; plan.resources.len()];
    for _pass in 0..4 {
        let mut progress = false;
        for (i, row) in plan.resources.iter().enumerate() {
            if resolved[i] {
                continue;
            }
            let src_name = plan.str(row.source);
            if exact_plan::host_owned_source(src_name) {
                resolved[i] = true;
                continue;
            }
            if row.gate.len > 0 {
                let mut gated_on = true;
                for g in row.gate.iter() {
                    match eval.eval_in(plan, plan.arg(g).expr, &[]) {
                        Ok(Value::Bool(true)) => {}
                        _ => {
                            gated_on = false;
                            break;
                        }
                    }
                }
                if !gated_on {
                    continue;
                }
            }
            let mut args = Vec::new();
            let mut ok_args = true;
            for code in row.args.iter() {
                match eval.eval_in(plan, plan.arg(code).expr, &[]) {
                    Ok(v) => args.push(v),
                    Err(_) => {
                        ok_args = false;
                        break;
                    }
                }
            }
            if !ok_args {
                continue;
            }
            if let Ok(answer) = query(src_name, &args) {
                eval.resources[i] = Some(answer.clone());
                eval.resource_is_placeholder[i] = false;
                eval.pending_resources[i] = false;
                eval.current_resources[i] = true;
                eval.cached_derives.borrow_mut().fill(None);
                settled_answers.push((plan.str(row.name).to_owned(), answer));
                resolved[i] = true;
                progress = true;
            }
        }
        if !progress {
            break;
        }
    }
    let mut builder = Builder::new(plan, index, &eval);
    builder.build_roots();
    let mut tree = StyleTree::new();
    if !builder.ops.is_empty() {
        tree.apply(&builder.ops)
            .map_err(|e| format!("request style tree apply failed: {e}"))?;
    }
    let mut core_to_kernel = HashMap::new();
    let mut kernel_to_core = HashMap::new();
    for &view in builder.sites.keys() {
        core_to_kernel.insert(view, view);
        kernel_to_core.insert(view, view);
    }
    let Builder {
        sites,
        tokens,
        tuples,
        collections,
        active_regions,
        journal,
        ..
    } = builder;
    Ok((
        DevStyleSnapshot {
            plan: Arc::clone(plan),
            tree,
            core_to_kernel,
            kernel_to_core,
            sites,
            tokens,
            tuples,
            collections,
            active_regions,
            viewport_dark: false,
            journal,
            eval,
        },
        settled_answers,
    ))
}
