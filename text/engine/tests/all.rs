// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "css_text_and_shaping.rs"]
mod css_text_and_shaping;
#[path = "inline_edits.rs"]
mod inline_edits;
#[path = "place_rule.rs"]
mod place_rule;
#[path = "streaming_edits.rs"]
mod streaming_edits;
#[path = "unicode_conformance.rs"]
mod unicode_conformance;
#[path = "walk_and_tight.rs"]
mod walk_and_tight;
