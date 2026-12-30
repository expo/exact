// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "edge.rs"]
mod edge;
#[path = "gpu.rs"]
mod gpu;
#[path = "keepers.rs"]
mod keepers;
#[path = "kept.rs"]
mod kept;
#[path = "laws.rs"]
mod laws;
#[path = "mixed.rs"]
mod mixed;
#[path = "path.rs"]
mod path;
#[path = "pivots.rs"]
mod pivots;
#[path = "rectangle.rs"]
mod rectangle;
mod support;
#[path = "work.rs"]
mod work;
