//! `-exact-confirm-leave` in the browser (LLP 1212.001, "Departure from an editor").
//!
//! The root of the page carries the committed condition as `data-exact-leave`. A page with the
//! property keeps its whole route session, because a split of the session would load the question
//! after the press that needs it.
use crate::{events::Template, plan::Plan};

pub(crate) const REASON: &str = "A route asks before it is left";

pub(crate) fn selected(plan: &Plan) -> bool {
    *plan
        .facts
        .view
        .confirms_leave
        .get_or_init(|| plan.router.is_some() && exact_core_plan::confirms_leave(plan))
}

/// The functions that the session calls.
pub(crate) fn runtime(plan: &Plan) -> String {
    if !selected(plan) {
        return String::new();
    }
    crate::projection::styles::add_alert_rules(plan, false);
    let slide = plan.facts.route_options.slide;
    let source = crate::events::compact_script(include_str!("route-leave.js"));
    let mounted = plan.facts.route_options.embedded;
    let source = crate::routes::select_template(&source, "mounted", mounted);
    crate::routes::select_template(&source, "slide", slide)
}

/// Runs the move of a person, in `source`, in a turn that can ask.
pub(crate) fn asks(plan: &Plan, source: String) -> String {
    if !selected(plan) {
        return source;
    }
    source.replace("turn(()=>{nav=routeMove(", "leaveTurn(()=>{nav=routeMove(")
}

/// The name of the turn that an event of a person runs.
pub(crate) fn turn(plan: &Plan) -> &'static str {
    crate::control_emission::choose(selected(plan), "leaveTurn", "turn")
}

/// Ask after the guards, whose redirect can remove a page too, and before anything is requested or
/// drawn.
pub(crate) fn wire(plan: &Plan, runtime: &mut String) -> Result<(), String> {
    if !selected(plan) {
        return Ok(());
    }
    runtime.after("/*guard.enforce*/", "leaveCheck(body);")?;
    runtime.before("/*guard.save*/", "asked:(leaveReset=false),")?;
    runtime.before("/*guard.commit*/", "leaveSettle();")?;
    Ok(())
}

/// A development page reports a refused turn. A move that waits for the answer is not one.
pub(crate) fn unreported(plan: &Plan, runtime: String) -> String {
    if !selected(plan) {
        return runtime;
    }
    runtime.replace(
        "if(!error?.handleLength)console",
        "if(error!==leaveStop&&!error?.handleLength)console",
    )
}
