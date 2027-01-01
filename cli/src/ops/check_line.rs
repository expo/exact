//! The line that `exact check web` keeps on a terminal while it runs.

use exact_static_web::{Listen, Provisional};
use std::io::Write;
use std::sync::{Arc, Mutex, PoisonError};

/// Short enough not to wrap, so that a carriage return goes back to the start of the line.
const WIDTH: usize = 78;

/// Erases its line when it goes out of scope, before the result is printed.
pub(super) struct Line<W: Write>(Arc<Mutex<State<W>>>);

struct State<W> {
    out: W,
    findings: usize,
}

impl<W: Write> State<W> {
    fn show(&mut self, text: &str) {
        let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        // A closed terminal does not stop the check.
        let _ = write!(self.out, "\r{text:<WIDTH$.WIDTH$}");
        let _ = self.out.flush();
    }
}

impl<W: Write + Send + 'static> Line<W> {
    pub(super) fn new(out: W) -> Self {
        Self(Arc::new(Mutex::new(State { out, findings: 0 })))
    }

    pub(super) fn listen(&self) -> Listen {
        let state = self.0.clone();
        Arc::new(move |heard| {
            let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
            let text = match heard {
                Provisional::Finding(d) => {
                    state.findings += 1;
                    let place = (d.range.as_ref())
                        .map_or_else(String::new, |at| format!("{}:{} ", at.file, at.line));
                    format!("{} so far: {place}{}", state.findings, d.message)
                }
                Provisional::Again(findings) => {
                    format!("{findings} found. Checking if a constant condition clears them")
                }
            };
            state.show(&text);
        })
    }
}

impl<W: Write> Drop for Line<W> {
    fn drop(&mut self) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.findings > 0 {
            state.show("");
            let _ = write!(state.out, "\r");
            let _ = state.out.flush();
        }
    }
}

#[test]
fn the_line_names_the_last_finding_and_leaves_nothing_behind() {
    #[derive(Clone, Default)]
    struct Terminal(Arc<Mutex<Vec<u8>>>);
    impl Write for Terminal {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let terminal = Terminal::default();
    let shown = || String::from_utf8(terminal.0.lock().unwrap().clone()).unwrap();
    drop(Line::new(terminal.clone()));
    assert_eq!(shown(), "");

    let line = Line::new(terminal.clone());
    let mut finding = exact_diag::Diagnostic::new(
        exact_diag::ids::CHECK_FINDING,
        format!("The width\nneeds é {}", "x".repeat(200)),
    );
    finding.range = Some(exact_diag::Range::in_text("app.contract", "a\nb", 2, 3));
    let listen = line.listen();
    listen(Provisional::Finding(&finding));
    listen(Provisional::Again(1));
    drop(line);
    let rows = shown();
    let rows: Vec<_> = rows.split('\r').collect();
    assert!(
        rows[1].starts_with("1 so far: app.contract:2 The width needs é x"),
        "{rows:?}"
    );
    assert!(rows[2].starts_with("1 found. Checking if"), "{rows:?}");
    assert!(
        rows[1..4].iter().all(|row| row.chars().count() == WIDTH),
        "{rows:?}"
    );
    assert_eq!((rows[3].trim(), rows[4], rows.len()), ("", "", 5));
}
