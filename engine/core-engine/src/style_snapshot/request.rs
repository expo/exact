use super::*;

/// Project a [`Plan`] at `url` with per-request resource answers from `query(source, args)`.
/// A resource is asked once its gate holds and its arguments evaluate; one that reads an earlier answer is asked on a
/// later pass. A refused query is recorded as the resource's failure and its static value still renders.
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
    let mut eval = initial_eval(index, url, cached_routes, slot_overrides)?;
    let mut settled = Vec::new();
    let mut resolved: Vec<_> = plan
        .resources
        .iter()
        .map(|row| exact_plan::host_owned_source(plan.str(row.source)))
        .collect();
    // Each pass can only make more gates hold and more arguments evaluate, so a pass without progress is the last.
    loop {
        let mut progress = false;
        for (i, row) in plan.resources.iter().enumerate() {
            if resolved[i] {
                continue;
            }
            let gated_on = row.gate.iter().all(|g| {
                matches!(
                    eval.eval_in(plan, plan.arg(g).expr, &[]),
                    Ok(Value::Bool(true))
                )
            });
            let Some(args) = gated_on
                .then(|| {
                    row.args
                        .iter()
                        .map(|code| eval.eval_in(plan, plan.arg(code).expr, &[]))
                        .collect::<Result<Vec<_>, _>>()
                        .ok()
                })
                .flatten()
            else {
                continue;
            };
            resolved[i] = true;
            progress = true;
            match query(plan.str(row.source), &args) {
                Ok(answer) => {
                    eval.resources[i] = Some(answer.clone());
                    eval.resource_is_placeholder[i] = false;
                    eval.pending_resources[i] = false;
                    eval.current_resources[i] = true;
                    eval.cached_derives.borrow_mut().fill(None);
                    settled.push((plan.str(row.name).to_owned(), answer));
                }
                Err(e) => eval.failed_resources[i] = Some(e),
            }
        }
        if !progress {
            break;
        }
    }
    Ok((snapshot_of(index, eval, "request")?, settled))
}
