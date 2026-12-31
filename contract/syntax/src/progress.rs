//! Progress of a compile on standard error with `EXACT_FRAMING_CENSUS=progress` (LLP 1243.002 D4).
//!
//! A page whose calls multiply can exhaust memory before the framing census has a plan to
//! describe. These records are written as the work happens, so the last one names what was
//! running when the compile stopped. Each counts one expansion, which a later pass can discard.

use std::fmt::Write as _;
use std::io::Write as _;
use std::time::Instant;

/// How many sites an expansion has at its first count. Each later count waits for twice as many.
pub(crate) const FIRST_COUNT: usize = 1_024;

/// How many components and fills a count names.
pub(crate) const NAMED: usize = 5;

/// The environment variable that asks for a report. The commands set it for `--progress`.
pub const VARIABLE: &str = "EXACT_FRAMING_CENSUS";

/// The name of the thread that compiles the program for one target while another compiles the
/// whole one. Its records carry this name, since those of both programs mix.
pub const SELECTED: &str = "selected";

/// Whether this compile reports its progress.
pub fn asked() -> bool {
    std::env::var_os(VARIABLE).is_some_and(|v| v == "progress")
}

/// A phase that runs. When it goes out of scope, by an error too, a record gives its time.
#[must_use = "a phase ends when this is dropped"]
pub struct Phase(Option<(&'static str, Instant)>);

/// Report that the phase `name` begins. `counts` is not called when nobody asked.
pub fn phase<const N: usize>(
    name: &'static str,
    counts: impl FnOnce() -> [(&'static str, usize); N],
) -> Phase {
    Phase(asked().then(|| {
        record("phase", name, &counts(), "");
        (name, Instant::now())
    }))
}

impl Phase {
    /// End the phase with what it counted. `counts` is not called when nobody asked.
    pub fn end<const N: usize>(mut self, counts: impl FnOnce() -> [(&'static str, usize); N]) {
        if let Some(running) = self.0.take() {
            let ms = elapsed(running.1);
            write_end(running.0, ms, &counts());
        }
    }
}

impl Drop for Phase {
    fn drop(&mut self) {
        if let Some((name, began)) = self.0.take() {
            write_end(name, elapsed(began), &[]);
        }
    }
}

fn elapsed(began: Instant) -> usize {
    began.elapsed().as_millis() as usize
}

fn write_end(name: &str, ms: usize, counts: &[(&str, usize)]) {
    record("ended", name, &[&[("ms", ms)], counts].concat(), "");
}

/// Write one line. `rest` holds further JSON fields, each after a comma.
/// A closed standard error does not stop the compile.
pub(crate) fn record(event: &str, name: &str, counts: &[(&str, usize)], rest: &str) {
    let mut line = format!("EXACT_FRAMING_PROGRESS {{\"provisional\":true,\"{event}\":\"{name}\"");
    if std::thread::current().name() == Some(SELECTED) {
        let _ = write!(line, ",\"program\":\"{SELECTED}\"");
    }
    for (count, value) in counts {
        let _ = write!(line, ",\"{count}\":{value}");
    }
    if let Some(mib) = resident_kib().map(|kib| kib / 1024) {
        let _ = write!(line, ",\"rss_mib\":{mib}");
    }
    line.push_str(rest);
    line.push_str("}\n");
    let _ = std::io::stderr().write_all(line.as_bytes());
}

/// The resident memory of this process. Windows gives it only to unsafe code.
fn resident_kib() -> Option<u64> {
    let first = |text: &str| text.split_whitespace().next()?.parse().ok();
    if cfg!(target_os = "linux") {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        status
            .lines()
            .find_map(|l| first(l.strip_prefix("VmRSS:")?))
    } else if cfg!(unix) {
        let pid = std::process::id().to_string();
        let ps = std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &pid])
            .output();
        first(&String::from_utf8(ps.ok()?.stdout).ok()?)
    } else {
        None
    }
}
