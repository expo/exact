// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "delegated_seam.rs"]
mod delegated_seam;
#[path = "fit.rs"]
mod fit;
#[path = "fresh.rs"]
mod fresh;
#[path = "incremental_boundary.rs"]
mod incremental_boundary;
#[path = "laws.rs"]
mod laws;
#[path = "parts.rs"]
mod parts;
#[path = "reviewed.rs"]
mod reviewed;
#[path = "runs.rs"]
mod runs;
#[path = "table_sparse_grid.rs"]
mod table_sparse_grid;
#[path = "width_toggle_equivalence.rs"]
mod width_toggle_equivalence;
