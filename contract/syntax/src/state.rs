//! A state part's row as Contract carries it (LLP 1121 D8).

/// The states a part may name: the runner's (`disabled`, `checked`, `destructive`) and the
/// host's (`active`, `hover`, `focus-visible`).
pub const STATES: [&str; 6] = [
    "active",
    "hover",
    "focus-visible",
    "disabled",
    "checked",
    "destructive",
];

/// States whose conditions the runner already knows, from lowest to highest priority.
pub const FOLDED: [&str; 3] = ["destructive", "checked", "disabled"];

/// Whether lowering folds this state into a binding on the element.
pub fn folded(state: &str) -> bool {
    FOLDED.contains(&state)
}

/// The attribute a state part's row is carried as: `:disabled
/// background-color` beside the node's own attributes, a name no author can
/// write as one.
pub fn state_attr(state: &str, property: &str) -> String {
    format!("{state} {property}")
}

/// A state part's attribute split into its state (without the `:`) and its
/// row; `None` for any other attribute (a part's `::placeholder color` too).
/// A named child's row (`:hover #dot opacity`) is `opacity`; [`child_of`]
/// says whose.
pub fn state_of(attr: &str) -> Option<(&str, &str)> {
    split(attr).map(|(state, _, row)| (state, row))
}

/// The `id` of the child that a state part's row styles, where it names one.
pub fn child_of(attr: &str) -> Option<&str> {
    split(attr)?.1
}

/// Where a state part's row applies: its state, and the child it names (`:hover #dot`).
pub fn layer(attr: &str) -> Option<&str> {
    let (_, _, row) = split(attr)?;
    Some(attr[..attr.len() - row.len()].trim_end())
}

fn split(attr: &str) -> Option<(&str, Option<&str>, &str)> {
    let rest = attr.strip_prefix(':').filter(|r| !r.starts_with(':'))?;
    let (state, row) = rest.split_once(' ').filter(|(s, _)| STATES.contains(s))?;
    Some(
        match row.strip_prefix('#').and_then(|r| r.split_once(' ')) {
            Some((child, row)) => (state, Some(child), row),
            None => (state, None, row),
        },
    )
}
