//! The app of `FormatChecks.swift`, which both Apple hosts run.

#[path = "../../../../markdown/tests/commands/cases.rs"]
mod cases;

/// An app with a button and two texts for each case: the marked source and the marked result.
pub fn app() -> String {
    let quote = |text: &str| serde_json::to_string(text).unwrap();
    let rows = [0, 8, 9].map(|at| {
        let [before, name, value, after] = cases::CASES[at];
        let source = quote(&before.replace('|', ""));
        let [before, name, value, after] = [before, name, value, after].map(quote);
        format!(
            r#"      button "Case {at}" press=start({source}, {name}, {value}, "") testId="case"
      text {before} testId="before" white-space="pre-wrap"
      text {after} testId="after" white-space="pre-wrap""#
        )
    });
    include_str!("formats.contract").replace("CASES", &rows.join("\n"))
}
