// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "acceptance.rs"]
mod acceptance;
#[path = "compressed.rs"]
mod compressed;
#[path = "compute.rs"]
mod compute;
#[path = "lifecycle.rs"]
mod lifecycle;
#[path = "offsets.rs"]
mod offsets;
#[path = "order.rs"]
mod order;
#[path = "record.rs"]
mod record;
#[path = "replies.rs"]
mod replies;
#[path = "surfaces.rs"]
mod surfaces;
#[path = "wire_bounds.rs"]
mod wire_bounds;
