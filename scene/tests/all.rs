// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "compact_rows_and_diff.rs"]
mod compact_rows_and_diff;
#[path = "entry_index_parity.rs"]
mod entry_index_parity;
#[path = "exgl_wire.rs"]
mod exgl_wire;
#[path = "read_hot_path_parity.rs"]
mod read_hot_path_parity;
#[path = "snapshot_and_row_pairs_parity.rs"]
mod snapshot_and_row_pairs_parity;
#[path = "tier.rs"]
mod tier;
