//! Every paint in the accent, read back from the screen of a simulator.
#[path = "../navigation_forms/observer.rs"]
mod observer;

use exact_apple_tool::{
    build::{self, Options},
    root,
    simulator::Simulator,
    Result,
};

#[test]
#[ignore = "reads the pixels of an app on an owned simulator"]
fn every_paint_follows_the_accent_around_it() -> Result<()> {
    let source = root().join("apple/tool/tests/appearance/accent/app.contract");
    let options = Options {
        simulator: true,
        development: false,
        reference: false,
    };
    let product = build::build_app_core_from(options, "accent-roles", &source)?;
    let mut device = Simulator::named(&format!("accent-roles-{}", std::process::id()))?;
    observer::install(&device.id, &product.bundle)?;
    let out = build::product_directory("ui-tests").join("accent-roles");
    let swift = include_str!("accent/Observe.swift").replace("BUNDLE_ID", &product.identifier);
    let log = observer::observe(&device.id, &out, &swift, "Test Case")?;
    let passed = |line: &str| line.contains("testAccent") && line.contains("passed");
    assert!(log.lines().any(passed), "{log}");
    device.delete()
}
