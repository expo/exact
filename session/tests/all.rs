// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "build_why.rs"]
mod build_why;
#[path = "build_why_standalone.rs"]
mod build_why_standalone;
#[path = "engine_client.rs"]
mod engine_client;
#[path = "fixtures.rs"]
mod fixtures;
#[path = "handles.rs"]
mod handles;
#[path = "handles_ios.rs"]
mod handles_ios;
#[path = "handles_web.rs"]
mod handles_web;
#[path = "held_style_seeds.rs"]
mod held_style_seeds;
#[path = "interfaces_cli.rs"]
mod interfaces_cli;
#[path = "isolation.rs"]
mod isolation;
#[path = "lifecycle.rs"]
mod lifecycle;
#[path = "notes_cli.rs"]
mod notes_cli;
#[path = "notes_slice.rs"]
mod notes_slice;
#[path = "pinned_sources.rs"]
mod pinned_sources;
#[path = "platform_files.rs"]
mod platform_files;
#[path = "record_cli.rs"]
mod record_cli;
#[path = "scroll_clock.rs"]
mod scroll_clock;
#[path = "scroll_geometry.rs"]
mod scroll_geometry;
#[path = "served_session.rs"]
mod served_session;
#[path = "style_origins.rs"]
mod style_origins;
#[path = "style_selection.rs"]
mod style_selection;
mod support;
#[path = "wait_conditions.rs"]
mod wait_conditions;
