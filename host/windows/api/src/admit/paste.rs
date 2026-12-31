//! Which fields hear `paste`, and what of it Windows brings.
use exact_plan::{HandlersRow, NodesId, Plan};

const PLACE: &str =
    "Windows sends `paste` only from a `textarea` or a text `input`. Move it there. Password, search and `multiple` inputs keep the paste of Windows.";

const FILES: &str =
    "Windows brings no files with `paste` yet. Read `e.text` or `e.html`, let the person choose files with `input type=\"file\"`, or paste a picture with `readImage` of the clipboard package. An action that hands on the whole record reads its files too.";

const ITEMS: &str =
    "Windows cannot read the `items` of a paste, which only the app that copied them has. Read the public text with `e.text`.";

/// Why Windows cannot run this `paste` action.
pub(super) fn refusal(
    plan: &Plan,
    node: Option<NodesId>,
    handler: &HandlersRow,
) -> Option<&'static str> {
    // A `color` input is a button here.
    let hears = |id| {
        let node = plan.node(id);
        exact_core_plan::hears_paste(plan, &node) && !exact_core_plan::color_input(plan, &node)
    };
    if !node.is_some_and(hears) {
        Some(PLACE)
    } else if plan.reads_paste_files(handler) {
        Some(FILES)
    } else if plan.reads_paste_items(handler) {
        Some(ITEMS)
    } else {
        None
    }
}
