// Generated from app-library/tables/capabilities.toml (P15). Edit the table, never this file.

pub const VERSION: u32 = 1;

/// Cause of a request that belongs to the library rather than to a single call (LLP 1279.000 D3).
pub const SESSION: u64 = 0;

/// WebAssembly batch and memory limits derived from `capabilities.toml`.
/// Native hosts impose no batch or kept-table limit of Exact's own.
pub mod wasm_limit {
    /// The most records one WebAssembly batch of work holds. More ends the library, so split with EXACT_AGAIN.
    pub const RECORDS: usize = 4096;
    /// The most bytes of records and all views together in one WebAssembly batch.
    pub const BYTES: usize = 16777216;
    /// The most bytes one open WebAssembly library may keep at a time.
    pub const KEPT: usize = 268435456;
}

pub mod export {
    pub const SOURCE: u8 = 1;
    pub const FUNCTION: u8 = 2;
}

pub mod event {
    /// whether an earlier library failed
    pub const OPENED: u8 = 1;
    /// call, source, arguments, places of its views
    pub const CALL: u8 = 2;
    /// call. Nobody waits for it any more
    pub const DROPPED: u8 = 3;
    /// request, status, headers (list of [name, value]), place of the body
    pub const REPLY: u8 = 4;
    /// request, reason
    pub const REPLY_FAILED: u8 = 5;
    /// handle, whether Exact keeps it
    pub const KEPT: u8 = 6;
}

pub mod work {
    /// call, value
    pub const ANSWER: u8 = 1;
    /// call, code, message
    pub const FAIL: u8 = 2;
    /// call (or EXACT_SESSION), request, method, url, headers (list of [name, value]), place of the body or none, timeout in ms or none (0 means no limit)
    pub const SEND: u8 = 3;
    /// a handle from this turn's events
    pub const KEEP: u8 = 4;
    /// handle, once however often it was kept
    pub const RELEASE: u8 = 5;
    /// another turn, after the events that wait
    pub const AGAIN: u8 = 6;
    /// close this library, and open a new one at the next call. Of the same batch, only answers and failures still count
    pub const REOPEN: u8 = 7;
    /// call, place of the table
    pub const ANSWER_VIEW: u8 = 8;
    /// call, handle of a table Exact holds
    pub const ANSWER_HANDLE: u8 = 9;
}

pub mod tag {
    /// f64
    pub const NUMBER: u8 = 0;
    /// u8
    pub const BOOL: u8 = 1;
    /// u32 length, UTF-8
    pub const TEXT: u8 = 2;
    pub const UNIT: u8 = 3;
    pub const NONE: u8 = 4;
    /// a value
    pub const SOME: u8 = 5;
    /// u32 count, values
    pub const LIST: u8 = 6;
    /// u32 count, values
    pub const RECORD: u8 = 7;
}
