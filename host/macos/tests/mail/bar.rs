//! Pages that hide the navigation bar in the window toolbar (LLP 1252 D3).
use super::exercise_list_fixture;

#[test]
#[ignore = "pushes pages that hide the navigation bar in an AppKit window"]
fn a_hidden_bar_removes_back_from_the_toolbar() {
    exercise_list_fixture(
        false,
        "Chromeless",
        include_str!("chromeless.contract"),
        include_str!("ChromelessWindow.swift"),
    );
}

fn follow(case: &str, contract: &str, steps: &str) {
    let window = include_str!("BarSteps.swift");
    exercise_list_fixture(
        false,
        case,
        contract,
        &format!("private let steps: [(String, [String]?)] = {steps}\n{window}"),
    );
}

#[test]
#[ignore = "opens a split inside a tab beside a leading search field"]
fn the_detail_decides_back_in_a_tabbed_split() {
    follow(
        "BarTabs",
        include_str!("bar-tabs.contract"),
        r#"[
          ("folder", ["Back", "Search"]),
          ("plain", ["Back", "Search"]),
          ("back", ["Back", "Search"]),
          ("bare", ["Search"]),
          ("back", ["Back", "Search"]),
          ("quiet", nil),
          ("auto", ["Back", "Share"]),
        ]"#,
    );
}

#[test]
#[ignore = "mounts only the current page in an AppKit window"]
fn the_only_mounted_page_decides_back() {
    follow(
        "BarSingle",
        include_str!("bar-single.contract"),
        r#"[("next", nil), ("next", nil), ("bar", ["Back"]), ("bar", nil), ("back", nil)]"#,
    );
}
