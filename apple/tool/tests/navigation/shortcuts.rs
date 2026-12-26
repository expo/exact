#[path = "../navigation_forms/observer.rs"]
mod observer;

use exact_apple_tool::{build, root, simulator::simctl, Result};

struct Tablet(String);

impl Drop for Tablet {
    fn drop(&mut self) {
        let _ = simctl(&["shutdown", &self.0]);
        let _ = simctl(&["delete", &self.0]);
    }
}

#[test]
fn focused_field_receives_header_and_body_shortcuts() -> Result<()> {
    let source = root().join("apple/tool/tests/navigation/shortcuts/app.contract");
    let product = build::build_simulator_app("shortcuts", &source)?;
    let out = build::product_directory("ui-tests").join("shortcuts");
    let tablet = Tablet(simctl(&[
        "create",
        "exact3-shortcuts",
        "iPad Pro 11-inch (M5)",
    ])?);
    simctl(&["bootstatus", &tablet.0, "-b"])?;
    observer::install(&tablet.0, &product.bundle)?;
    let log = observer::observe(
        &tablet.0,
        &out,
        include_str!("shortcuts/Observe.swift"),
        "Test Case",
    )?;
    for name in [
        "testFocusedShortcuts",
        "testFullscreenKeys",
        "testSharedShortcut",
        "testPlacedCommands",
        "testGradeByKey",
        "testGradeByMenu",
    ] {
        assert!(
            log.lines()
                .any(|line| line.contains(name) && line.contains("passed")),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn a_hidden_button_leaves_its_shortcut_to_the_shown_one() -> Result<()> {
    let source = root().join("apple/tool/tests/navigation/shortcuts/owners.contract");
    let product = build::build_simulator_app("shortcut-owners", &source)?;
    let out = build::product_directory("ui-tests").join("shortcut-owners");
    let tablet = Tablet(simctl(&[
        "create",
        "exact3-shortcut-owners",
        "iPad Pro 11-inch (M5)",
    ])?);
    simctl(&["bootstatus", &tablet.0, "-b"])?;
    observer::install(&tablet.0, &product.bundle)?;
    let test = include_str!("shortcuts/Owners.swift").replace("BUNDLE_ID", &product.identifier);
    let log = observer::observe(&tablet.0, &out, &test, "Test Case")?;
    assert!(
        log.lines()
            .any(|line| line.contains("testHiddenOwners") && line.contains("passed")),
        "testHiddenOwners"
    );
    Ok(())
}
