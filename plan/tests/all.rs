// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "collection_add_id.rs"]
mod collection_add_id;
#[path = "digest.rs"]
mod digest;
#[path = "format.rs"]
mod format;
#[path = "query.rs"]
mod query;
#[path = "served_extended.rs"]
mod served_extended;
#[path = "shared_runs.rs"]
mod shared_runs;
#[path = "string_pool.rs"]
mod string_pool;
#[path = "value_codec_parity.rs"]
mod value_codec_parity;
