use super::{fs, output, stage};
use exact_apple_tool::{build, simulator::Simulator, Result};

#[path = "../navigation_forms/observer.rs"]
mod observer;

#[test]
#[ignore = "types on a focused canvas and box with both keyboards of a simulator"]
fn a_focused_canvas_or_box_hears_each_key() -> Result<()> {
    let out = output();
    let staged = stage(&out, "keys", serde_json::json!({}))?;
    let source = staged.join("app.contract");
    fs::write(&source, include_str!("keys.contract")).map_err(|error| error.to_string())?;
    let manifest = r#"{"app": {"id": "org.exact.canvas-keys", "name": "Canvas Keys"}}"#;
    fs::write(staged.join("app.json"), manifest).map_err(|error| error.to_string())?;
    let product = build::build_simulator_app("canvas-keys", &source)?;
    let mut device = Simulator::named(&format!("canvas-keys-{}", std::process::id()))?;
    let log = observer::install(&device.id, &product.bundle).and_then(|()| {
        observer::observe(&device.id, &out, include_str!("Keys.swift"), "Test Case")
    });
    device.delete()?;
    let log = log?;
    for name in [
        "testHardwareKeys",
        "testSoftwareKeys",
        "testFieldBesideCanvas",
    ] {
        let passed = |line: &str| line.contains(name) && line.contains("passed");
        assert!(log.lines().any(passed), "{name}");
    }
    Ok(())
}
