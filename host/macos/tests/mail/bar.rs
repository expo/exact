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
