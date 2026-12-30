// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "acceptance.rs"]
mod acceptance;
#[path = "bake.rs"]
mod bake;
#[path = "delivery.rs"]
mod delivery;
#[path = "fuzz.rs"]
mod fuzz;
#[path = "hints.rs"]
mod hints;
#[path = "limits.rs"]
mod limits;
#[path = "linear.rs"]
mod linear;
#[path = "linked.rs"]
mod linked;
#[path = "look_part.rs"]
mod look_part;
#[path = "measure.rs"]
mod measure;
#[path = "required_looks.rs"]
mod required_looks;
#[path = "resident.rs"]
mod resident;
#[path = "values.rs"]
mod values;
#[path = "work.rs"]
mod work;
