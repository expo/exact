//! `lower-row-inset`: a list row that native apps set in though the box inside it has its own margins.

use std::path::Path;

fn warned(row: &str, list: &str, host: Option<&str>) -> usize {
    let source = format!(
        "style Padded\n  padding=12\n\ncomponent App\n  state names = [\"a\", \"b\"]\n  view\n    list virtualized=true height=300 estimated-item-height=40{list}\n      for name in names key=name\n{row}"
    );
    let report = contract::CompileSession::new().check_path_source_for_target(
        Path::new("app.contract"),
        &source,
        host,
    );
    assert!(report.ok, "{source}\n{:?}", report.diagnostics);
    let found = report.diagnostics.iter();
    found.filter(|d| d.error.id == "lower-row-inset").count()
}

const DOUBLED: &str = "        column\n          row padding=12\n            text name\n";

#[test]
fn a_row_whose_box_has_its_own_margins_is_named_on_native_hosts_alone() {
    for host in ["ios", "macos", "android", "linux", "windows"] {
        assert_eq!(warned(DOUBLED, "", Some(host)), 1, "{host}");
    }
    assert_eq!(warned(DOUBLED, "", Some("web")), 0);
    assert_eq!(warned(DOUBLED, "", None), 0);
    for card in [
        "        column\n          column background-color=\"red\"\n            text name\n",
        "        column\n          column class=Padded\n            text name\n",
    ] {
        assert_eq!(warned(card, "", Some("ios")), 1, "{card}");
    }
}

#[test]
fn a_row_that_says_its_padding_or_wants_the_inset_is_quiet() {
    assert_eq!(warned(DOUBLED, " listStyle=\"none\"", Some("ios")), 0);
    for row in [
        "        text name\n",
        "        row\n          text name\n          button \"Open\" padding=8\n",
        "        column padding=0\n          row padding=12\n            text name\n",
        "        column class=Padded\n          row padding=12\n            text name\n",
    ] {
        assert_eq!(warned(row, "", Some("ios")), 0, "{row}");
    }
}
