// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "census.rs"]
mod census;
#[path = "container_link.rs"]
mod container_link;
#[path = "events.rs"]
mod events;
#[path = "expressions.rs"]
mod expressions;
#[path = "fixed.rs"]
mod fixed;
#[path = "hello.rs"]
mod hello;
#[path = "lazy_bodies.rs"]
mod lazy_bodies;
#[path = "localized.rs"]
mod localized;
#[path = "nan_bits.rs"]
mod nan_bits;
#[path = "regions.rs"]
mod regions;
#[path = "routes.rs"]
mod routes;
#[path = "row_slots.rs"]
mod row_slots;
#[path = "select.rs"]
mod select;
#[path = "state.rs"]
mod state;
#[path = "traps.rs"]
mod traps;
#[path = "unreadable_styles.rs"]
mod unreadable_styles;
