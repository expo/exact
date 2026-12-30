// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "acceptance.rs"]
mod acceptance;
#[path = "axis.rs"]
mod axis;
#[path = "compositions.rs"]
mod compositions;
#[path = "content_start.rs"]
mod content_start;
#[path = "dense.rs"]
mod dense;
#[path = "interface.rs"]
mod interface;
#[path = "oversized.rs"]
mod oversized;
#[path = "scratch.rs"]
mod scratch;
#[path = "warnings.rs"]
mod warnings;
#[path = "wasm_drive.rs"]
mod wasm_drive;
