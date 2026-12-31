// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "allowlist_regressions.rs"]
mod allowlist_regressions;
#[path = "command_args.rs"]
mod command_args;
#[path = "localized_texts.rs"]
mod localized_texts;
#[path = "omitted_defaults.rs"]
mod omitted_defaults;
#[path = "short_circuit.rs"]
mod short_circuit;
#[path = "string_calls.rs"]
mod string_calls;
#[path = "unit_calls.rs"]
mod unit_calls;
