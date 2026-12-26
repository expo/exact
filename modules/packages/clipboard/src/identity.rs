//! Schema identifiers shared with native plan selection without linking the adapter.
pub const PACKAGE_ID: &str = "@exact/clipboard";
pub const CORE: &str = "core";
pub const READ_TEXT: &str = "readText";
pub const WRITE_TEXT: &str = "writeText";
/// The most UTF-8 text that a native host reads from the clipboard.
pub const MAX_READ_BYTES: usize = 1 << 20;
