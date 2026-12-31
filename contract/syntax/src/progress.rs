//! Progress of a compile on standard error with `EXACT_FRAMING_CENSUS=progress` (LLP 1243.002 D4).
//!
//! A page whose calls multiply can exhaust memory before the framing census has a plan to
//! describe. These records are written as the work happens, so the last one names what was
//! running when the compile stopped. Each counts one expansion, which a later pass can discard.

use std::fmt::Write as _;
use std::io::Write as _;

/// How many sites an expansion has at its first count. Each later count waits for twice as many.
pub(crate) const FIRST_COUNT: usize = 1_024;

/// How many components and fills a count names.
pub(crate) const NAMED: usize = 5;

/// Whether this compile reports its progress.
pub(crate) fn asked() -> bool {
    std::env::var_os("EXACT_FRAMING_CENSUS").is_some_and(|v| v == "progress")
}

/// Report that `phase` begins, with its counts.
pub fn phase(phase: &str, counts: &[(&str, usize)]) {
    if asked() {
        record("phase", phase, counts, "");
    }
}

/// Write one line. `rest` holds further JSON fields, each after a comma.
/// A closed standard error does not stop the compile.
pub(crate) fn record(event: &str, name: &str, counts: &[(&str, usize)], rest: &str) {
    let mut line = format!("EXACT_FRAMING_PROGRESS {{\"provisional\":true,\"{event}\":\"{name}\"");
    for (count, value) in counts {
        let _ = write!(line, ",\"{count}\":{value}");
    }
    line.push_str(rest);
    line.push_str("}\n");
    let _ = std::io::stderr().write_all(line.as_bytes());
}
