// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "bounds.rs"]
mod bounds;
#[path = "camera.rs"]
mod camera;
#[path = "clamp_bounds.rs"]
mod clamp_bounds;
#[path = "director_copies.rs"]
mod director_copies;
#[path = "fixes.rs"]
mod fixes;
#[path = "framing_report.rs"]
mod framing_report;
#[path = "lens_shift.rs"]
mod lens_shift;
#[path = "resolution.rs"]
mod resolution;
#[path = "restore_state.rs"]
mod restore_state;
#[path = "round2.rs"]
mod round2;
#[path = "send.rs"]
mod send;
#[path = "view_hook.rs"]
mod view_hook;
