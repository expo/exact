// Explicit paths let each suite resolve sibling modules and #[path] helpers identically to standalone targets.
#[path = "embed_packets.rs"]
mod embed_packets;
#[path = "float_format.rs"]
mod float_format;
#[path = "publication_wire.rs"]
mod publication_wire;
#[path = "timestamp_placement.rs"]
mod timestamp_placement;
