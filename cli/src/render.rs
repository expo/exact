//! An envelope for a terminal: what a person acts on, never contradicting
//! the JSON form, which is the complete result. A finding that repeats is said once, with the
//! places of the others.

use exact_diag::{render_argv, Diagnostic, Range};
use exact_op::Envelope;

pub fn envelope(e: &Envelope) -> String {
    let mut out = String::new();
    if !e.text.is_empty() {
        out.push_str(&e.text);
        if !e.text.ends_with('\n') {
            out.push('\n');
        }
        out.push('\n');
    }
    // With the same range in both, two findings differ only in what they say.
    let cause = |d: &Diagnostic| d.clone().range(Range::in_text("", "", 0, 0));
    for places in e.findings.chunk_by(|a, b| cause(a) == cause(b)) {
        out.push_str(&exact_diag::render(&places[0]));
        let others = places[1..].iter().filter_map(|d| d.range.as_ref());
        out.extend(others.map(|r| format!("  also at   {}:{}:{}\n", r.file, r.line, r.column)));
        out.push('\n');
    }
    if !e.next.is_empty() {
        out.push_str("next:\n");
        let lines: Vec<String> = e.next.iter().map(|n| render_argv(&n.argv)).collect();
        let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        for (line, next) in lines.iter().zip(&e.next) {
            let level = next.applicability.describe();
            out.push_str(&format!("  {line:<width$}  {} [{level}]\n", next.why));
        }
        out.push('\n');
    }
    if !e.artifacts.is_empty() {
        out.push_str("wrote:\n");
        for a in &e.artifacts {
            out.push_str(&format!(
                "  {}  {} bytes  {}\n",
                a.path, a.bytes, a.revision
            ));
        }
        out.push('\n');
    }
    let input = serde_json::to_string(&e.receipt.input).expect("JSON");
    out.push_str(&format!(
        "{} (exit {}) · {} {} · {} ms\nreceipt: {}\ninput:   {input}\n",
        e.verdict.word(),
        e.exit_code,
        e.receipt.tool,
        e.receipt.version,
        e.receipt.elapsed_ms,
        render_argv(&e.receipt.argv),
    ));
    out
}
