// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "argument_routes.rs"]
mod argument_routes;
#[path = "arguments.rs"]
mod arguments;
#[path = "content_headers.rs"]
mod content_headers;
#[path = "default_codec.rs"]
mod default_codec;
#[path = "delivery_layouts.rs"]
mod delivery_layouts;
#[path = "guide.rs"]
mod guide;
#[path = "harness.rs"]
mod harness;
#[path = "layouts.rs"]
mod layouts;
#[path = "malformed.rs"]
mod malformed;
#[path = "migrations.rs"]
mod migrations;
#[path = "registration.rs"]
mod registration;
#[path = "report_fields.rs"]
mod report_fields;
