//! The admission rules that identify a compatible runner (LLP 1271.000).
use super::styles::{ANY, ONLY, UNFRAMED, VALUES};
use super::*;
use sha2::{Digest, Sha256};

/// Include rules outside the admission tables so an older runner has a different digest.
const STANDARD: &[&str] = &[
    "translated",
    "menu bar",
    "shortcuts",
    "overlay",
    "text-fit",
    "hints",
    "textarea",
    "shapes that follow state",
    "pointer targets",
    "groups and second lines in a select",
    "key targets",
    "focus targets",
    "event streams",
    "packed fonts",
    "the marks of a slider",
    "pictures downloaded by TypeScript",
    "dialog backdrops with blur",
    "fitted frames",
    "links to the browser",
    "search tabs",
    "a client header to loopback",
    "a page that asks with POST",
    "pictures that a source answers",
    "what a transformed box holds",
    "inputmode on a surface",
    "scrollMetrics",
    "setMode",
    "hover records",
    "transitions",
    "keyframes",
    "headers on a page GET",
    "the turn of the display",
    "a folder in a file input",
    "menus of buttons in the page",
    "appearance none on a radiogroup",
    "appearance none on a list",
];

/// The engine compares the plan's own schema digest when it admits the plan.
pub(crate) fn digest(runner: Runner, decorations: bool) -> String {
    runner_digest(runner, STANDARD, decorations)
}

fn runner_digest(_runner: Runner, standard: &[&str], decorations: bool) -> String {
    let fields = if decorations { "field decorations" } else { "" };
    let lists =
        format!("{ANY:?}{ONLY:?}{VALUES:?}{PROPS:?}{FIELD:?}{IMAGE:?}{VECTOR:?}{FRAME:?}{UNFRAMED:?}{MENU:?}{NODES:?}{CONTROLS:?}{FIELDS:?}{EVENTS:?}{COMMANDS:?}{GRANTS:?}{standard:?}{fields}");
    #[cfg(feature = "video")]
    let lists = if _runner == Runner::Video {
        format!("{lists}{VIDEO:?}{MEDIA_EVENTS:?}{SEEK:?}")
    } else {
        lists
    };
    Sha256::digest(lists)[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn runners_that_lack_a_rule_have_a_different_protocol() {
    for rule in ["setMode", "hover records"] {
        let mut earlier = STANDARD.to_vec();
        earlier.retain(|&entry| entry != rule);
        for runner in [Runner::Plain, Runner::Standard] {
            for decorations in [false, true] {
                assert_ne!(
                    digest(runner, decorations),
                    runner_digest(runner, &earlier, decorations),
                    "{rule}"
                );
            }
        }
    }
}
