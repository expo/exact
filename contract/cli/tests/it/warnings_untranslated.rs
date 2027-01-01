//! `lower-text-untranslated`: words written in the view of an app that has tables of strings.

use crate::folder::Folder;

/// The source lines that the warning names in an app with one table for each of `languages`.
fn lines(view: &str, languages: &[&str]) -> Vec<u32> {
    let folder = Folder::new();
    for language in languages {
        folder.write(&format!("strings/{language}.json"), "{\"save\": \"Save\"}");
    }
    let source = format!("component App\n  state n = 1\n  view\n    column\n{view}");
    folder.write("app.contract", &source);
    let folder = folder.at("app.contract");
    let report =
        contract::CompileSession::new().check_path_source_for_target(&folder, &source, Some("web"));
    assert!(report.ok, "{source}\n{:?}", report.diagnostics);
    let found = report.diagnostics.iter();
    found
        .filter(|d| d.error.id == "lower-text-untranslated")
        .map(|d| d.error.span.line)
        .collect()
}

const VIEW: &str = r#"      text "Welcome back"
      button "Delete"
      input placeholder="Your name" aria-label=t("save")
      text n > 1 ? "Many" : t("save")
      text `${n} unread`
      text t("save")
      text `${n}%`
      text "·"
      text "Exact" lang="en"
      image "symbol:star" alt=t("save")
"#;

#[test]
fn words_outside_the_tables_are_named_where_they_are_written() {
    assert_eq!(lines(VIEW, &["en", "de"]), [5, 6, 7, 8, 9]);
}

#[test]
fn an_app_in_one_language_is_quiet() {
    assert_eq!(lines(VIEW, &["en"]), [0; 0]);
}
