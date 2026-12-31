//! Swift and Kotlin capability suite and guide verification tests (LLP 1279 D6).

#[test]
#[ignore = "compiles app.swift and app.kt across all 7 capability suite rows in hostless and Chrome exact test"]
fn swift_and_kotlin_suite_rows_pass_hostless_and_web() {
    crate::app_code_suite::run_suite_for_languages(&["swift", "kotlin"]);
}
