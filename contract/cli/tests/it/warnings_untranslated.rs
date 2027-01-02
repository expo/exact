//! `lower-text-untranslated`: words written in the view of an app that has tables of strings.

use crate::folder::Folder;

/// The source lines that the warning names in an app with one table for each of `languages`.
fn lines(view: &str, languages: &[&str]) -> Vec<u32> {
    let tables: Vec<_> = languages.iter().map(|l| (*l, TABLE)).collect();
    lines_with(view, &tables)
}

fn lines_with(view: &str, tables: &[(&str, &str)]) -> Vec<u32> {
    let folder = Folder::new();
    for (language, table) in tables {
        folder.write(&format!("strings/{language}.json"), table);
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

const TABLE: &str = r#"{"save": "Save"}"#;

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
fn joined_words_and_every_branch_are_named_in_source_order() {
    let view = r#"      text "Hello " + t("save")
      text `${n} ${n == 1 ? "item" : "items"}`
      if n > 1
        text "Many"
      else
        text "Few"
      select aria-label=t("save")
        option "Small" value="small"
      input type="range" min=0 max=9 value=n aria-label=t("save") aria-valuetext="three of nine"
      head title="Shop"
      head title=t("save") description=t("save")
      text `${n}${n > 1 ? "!" : "?"}`
      text t("save") + "!"
"#;
    assert_eq!(lines(view, &["en", "de"]), [5, 6, 8, 10, 12, 13, 14]);
}

#[test]
fn an_app_in_one_language_is_quiet() {
    assert_eq!(lines(VIEW, &["en"]), [0; 0]);
    assert_eq!(lines(VIEW, &["en", "en-GB"]), [0; 0]);
    assert_eq!(lines(VIEW, &["en", "zh-CN", "zh-TW"]).len(), 5);
    // An empty table chooses only how dates and numbers are written.
    assert_eq!(lines_with(VIEW, &[("en", TABLE), ("ja", "{}")]), [0; 0]);
}
