// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "ambiguous_shapes.rs"]
mod ambiguous_shapes;
#[path = "byte_list.rs"]
mod byte_list;
#[path = "hash.rs"]
mod hash;
#[path = "index.rs"]
mod index;
#[path = "paths.rs"]
mod paths;
#[path = "reshaped.rs"]
mod reshaped;
#[path = "slots.rs"]
mod slots;
#[path = "text.rs"]
mod text;
