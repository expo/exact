//! Warnings that ask for no change.

use super::run;

fn messages(command: &str, source: &str) -> (i32, Vec<String>) {
    let manifest = br#"{"app":{"id":"org.exact.test","name":"Test"},
        "host":{"ios":{},"macos":{},"web":{}}}"#;
    let design = b"forma test\n\ntheme\n  AccentColor = light-dark(#1b6b4a, #1b6b4a)\n";
    let (out, _scratch) = run(
        command,
        &[
            ("app.contract", source.as_bytes()),
            ("app.forma", design),
            ("app.json", manifest),
        ],
    );
    let said = out.findings.into_iter().map(|d| d.message).collect();
    (out.exit_code, said)
}

/// macOS draws the switch in its own accent, and the design keeps its token for the other hosts.
#[test]
fn a_strict_check_leaves_out_what_the_author_cannot_change() {
    let source = r#"component App:
  state on = false
  action set(value: bool):
    on = value
  view:
    input type="checkbox" switch checked=on change=set aria-label="Sound"
"#;
    let (code, said) = messages("exact check macos", source);
    assert!(
        code == 0 && said.len() == 1 && said[0].contains("Keep `AccentColor`"),
        "{said:?}"
    );
    let strict = messages("exact check macos --strict", source);
    assert_eq!(strict, (0, Vec::new()));
}
