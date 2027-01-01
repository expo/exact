use super::sidebar::{observer, Device};
use exact_apple_tool::{build, root, simulator::simctl, Result};

#[test]
#[ignore = "hides the library of a split with UIKit's button on an owned iPad simulator"]
fn uikits_button_and_the_app_hide_the_same_pane() -> Result<()> {
    observe_panes("panes", "app.contract", include_str!("panes/Observe.swift"))
}

#[test]
#[ignore = "checks a split's default page in a release app on an owned iPad simulator"]
fn the_default_detail_owns_its_navigation_bar() -> Result<()> {
    observe_panes("decks", "decks.contract", include_str!("panes/Decks.swift"))
}

#[test]
#[ignore = "checks the title of a fixed-width split on an owned iPad simulator"]
fn the_empty_detail_shows_its_wordmark_before_the_sidebar_moves() -> Result<()> {
    observe_panes(
        "fixedempty",
        "empty.contract",
        include_str!("panes/Empty.swift"),
    )
}

#[test]
#[ignore = "checks sidebar selection across a sheet on an owned iPad simulator"]
fn the_sidebar_keeps_its_selection_after_a_sheet() -> Result<()> {
    observe_panes(
        "selection",
        "selection.contract",
        include_str!("panes/Selection.swift"),
    )
}

fn observe_panes(name: &str, file: &str, swift: &str) -> Result<()> {
    let source = root().join("apple/tool/tests/navigation/panes").join(file);
    let product = build::build_simulator_app(name, &source)?;
    let out = build::product_directory("ui-tests").join(name);
    let device = Device(simctl(&[
        "create",
        &format!("exact3-{name}"),
        "iPad Pro 11-inch (M5)",
    ])?);
    simctl(&["bootstatus", &device.0, "-b"])?;
    observer::install(&device.0, &product.bundle)?;
    let log = observer::observe(&device.0, &out, swift, "Test Case")?;
    let passed = |line: &str| line.contains("testPanes") && line.contains("passed");
    assert!(log.lines().any(passed));
    Ok(())
}
