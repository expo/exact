use super::*;

fn exercise(app: impl AsRef<Path>, name: &str, checks: &str) -> tempfile::TempDir {
    exercise_window(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(app),
        &workspace_root().join(format!("target/macos-{}", name.to_lowercase())),
        name,
        &[include_str!("PaneChecks.swift"), checks].concat(),
        true,
    )
}

#[test]
#[ignore = "hides the library of one Mac window with the menu, its shortcut and the app"]
fn each_window_hides_its_own_pane() {
    let home = exercise("tests/panes", "Panes", include_str!("PaneWindows.swift"));
    run_window(&home, "Panes", ["--relaunch"]);
}

#[test]
#[ignore = "switches between a tab with a split and one without in a Mac window"]
fn the_menu_hides_the_pane_of_its_tab_alone() {
    exercise(
        "tests/panes/tabs",
        "PaneTabs",
        include_str!("PaneTabs.swift"),
    );
}

#[test]
#[ignore = "narrows a Mac window with two drawing views until one page covers the other"]
fn a_covered_view_takes_no_frames() {
    exercise(
        "../../apple/tool/tests/native_views/frames",
        "Frames",
        include_str!("FramesWindow.swift"),
    );
}

#[test]
#[ignore = "moves a split route's detail toolbar in an AppKit window"]
fn book_toolbar() {
    exercise(
        "tests/panes/book",
        "LibraryBook",
        include_str!("Book.swift"),
    );
}

#[test]
#[ignore = "centers the default detail's wordmark in a Mac split"]
fn default_toolbar() {
    let app = tempfile::tempdir().unwrap();
    let dir = app.path();
    fs::create_dir(dir.join("assets")).unwrap();
    fs::write(
        dir.join("assets/mark.png"),
        include_bytes!("../../../../game/fixtures/easel/assets/art/tiles.png"),
    )
    .unwrap();
    fs::write(dir.join("app.json"), r#"{"app":{"name":"Decks","id":"org.exact.decks"},"host":{"macos":{"workerEngine":false}}}"#).unwrap();
    fs::write(dir.join("app.contract"), include_str!("decks.contract")).unwrap();
    exercise(dir, "Decks", include_str!("Decks.swift"));
}
