use super::*;

#[test]
#[ignore = "hides the library of one Mac window with the menu, its shortcut and the app"]
fn each_window_hides_its_own_pane() {
    exercise_window(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/panes"),
        &workspace_root().join("target/macos-panes-window"),
        "Panes",
        include_str!("PaneWindows.swift"),
        true,
    );
}
