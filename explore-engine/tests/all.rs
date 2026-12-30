// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "census.rs"]
mod census;
#[path = "differential.rs"]
mod differential;
#[path = "families.rs"]
mod families;
#[path = "findings.rs"]
mod findings;
#[path = "full_queue.rs"]
mod full_queue;
#[path = "ordering.rs"]
mod ordering;
#[path = "replay.rs"]
mod replay;
#[path = "search.rs"]
mod search;
