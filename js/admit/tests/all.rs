// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "computed.rs"]
mod computed;
#[path = "escapes.rs"]
mod escapes;
#[path = "matrix.rs"]
mod matrix;
#[path = "method_bodies.rs"]
mod method_bodies;
#[path = "private_names.rs"]
mod private_names;
#[path = "slash_context.rs"]
mod slash_context;
#[path = "spread.rs"]
mod spread;
