//! The status of the request that each visit of a route's screen owns (LLP 1212 D2).
//!
//! The page writes the slots that the compiler declares each time it reads a family's members.
use crate::plan::Plan;
use exact_plan::VisitStatus;

/// The slots that the document reads, each with its variable, resource and status.
fn told<'a>(plan: &'a Plan) -> impl Iterator<Item = (usize, usize, VisitStatus)> + 'a {
    plan.visit_status().filter_map(|(slot, resource, status)| {
        let variable = crate::resource::slots(plan).binary_search(&slot.0).ok()?;
        Some((variable, resource.0 as usize, status))
    })
}

pub(crate) fn enabled(plan: &Plan) -> bool {
    told(plan).next().is_some()
}

/// The function of a family that lists the visits for each status that a screen reads.
pub(crate) fn member(plan: &Plan, row: &exact_plan::ResourcesRow) -> String {
    let own = |id: usize| plan.resources[id].name == row.name;
    let writes = told(plan).filter(|&(_, id, _)| own(id));
    let writes = writes.map(|(variable, _, status)| {
        let (holds, value) = match status {
            VisitStatus::Pending => ("r.pending", "key"),
            VisitStatus::Failed => ("r.failed", "key"),
            VisitStatus::Current => ("r.enabled&&r.told===r.signature", "key"),
            VisitStatus::Failures => ("r.failed", "failure"),
        };
        format!("next=rows.filter(r=>{holds}).map(r=>r.{value});if(!cacheEqual(next,s{variable}))s{variable}=next;")
    });
    let writes: String = writes.collect();
    if writes.is_empty() {
        return writes;
    }
    format!("tell:rows=>{{let {writes}}},")
}
