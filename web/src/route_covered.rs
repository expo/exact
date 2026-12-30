//! Which visits are not on screen, for `visitVisible()` (LLP 1212.000 D2).
//!
//! The page keeps them in the slot that the compiler declares, and counts them again before it
//! reads the gates of requests and tasks.
use crate::{
    events::Template,
    plan::Plan,
    routes::{expanded, select_template, split},
};

/// Where a document that opens runs the check, before the tools it registers.
const CHECK: &str = "coverCheck();";

/// The covered slot's variable, in a document that reads it.
fn variable(plan: &Plan) -> Option<String> {
    let slot = plan.covered_slot()?;
    let index = crate::resource::slots(plan).binary_search(&slot.0).ok()?;
    Some(format!("s{index}"))
}

/// Whether the document counts the visits that are not on screen.
pub(crate) fn enabled(plan: &Plan) -> bool {
    variable(plan).is_some()
}

/// Whether only a mounted page tells what it covers, since it can ask for a presentation or a width.
fn late(plan: &Plan) -> bool {
    split::has_route_modal(plan)
        || beside(plan)
        || !plan.route_splits.is_empty() && split::any_asks(plan)
}

/// Whether a page can stay beside the page on top without a declared split.
fn beside(plan: &Plan) -> bool {
    plan.facts.split_navigation && plan.route_splits.is_empty()
}

/// Counts the visits as a view is made, for a document without requests.
pub(crate) fn before_view(plan: &Plan) -> &'static str {
    crate::control_emission::pick(enabled(plan), "coverVisits();")
}

/// What runs once the document is adopted.
pub(crate) fn opened(plan: &Plan) -> &'static str {
    crate::control_emission::pick(enabled(plan) && late(plan), CHECK)
}

/// Adds the count to the page's functions.
///
/// `coveredVisits` counts as `exact_route::covered_visits` does, from what the browser draws. Without
/// a split, it draws a declared sheet as a whole page if the page below was never shown
/// (`routeSheet`), and what a page asks for replaces the declared presentation.
///
/// `coverVisits` writes the slot before a turn reads a gate. If only the commit tells whether a visit
/// shows, one that opens counts as covered until then. `coverCheck` starts a turn after a change that
/// is no navigation, and does not repeat one that failed for the same visits.
pub(crate) fn wire(plan: &Plan, js: &mut String) -> Result<(), String> {
    let Some(variable) = variable(plan) else {
        return Ok(());
    };
    let split = plan.facts.split_navigation && !plan.route_splits.is_empty();
    let mut source = include_str!("route-covered.js").to_owned();
    for (choice, selected) in [
        // A marker MUST expand before one that encloses it.
        ("tabs", expanded(plan)),
        ("leaving", plan.facts.leaving.get().any),
        ("compact", split::compact_sheets(plan)),
        ("sheets", split::declared_sheets(plan)),
        ("split", split),
        ("asks", split::has_route_modal(plan)),
        ("declared", split::has_presentation(plan)),
        ("beside", beside(plan)),
        // A split's first commit tells the width of its host, and any commit which pane a hinge hides.
        ("asking", late(plan)),
        ("late", late(plan) || split),
    ] {
        source = select_template(&source, choice, selected);
    }
    js.push_script(&source.replace("$covered", &variable));
    if js.contains("function gates(){") {
        js.after("function gates(){", "coverVisits();")?;
    }
    if late(plan) && !split {
        js.push_str("const coverCommit=commitView;commitView=(...args)=>{coverCommit(...args);coverCheck();};");
    }
    Ok(())
}
