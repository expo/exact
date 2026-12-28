use super::{fs, keys::observer, output, root, stage};
use exact_apple_tool::{build, simulator::Simulator, Result};

#[test]
#[ignore = "presses a button of an app whose crate draws and answers on a simulator"]
fn one_crate_draws_what_it_answers() -> Result<()> {
    let out = output();
    let app = stage(&out, "canvas-queries", serde_json::json!({}))?;
    let logic = format!(
        r#"[package]
name = "resident-canvas-logic"
version = "0.0.0"
edition = "2021"
[lib]
crate-type = ["cdylib"]
[dependencies]
resident-canvas-data = {{ path = "../data" }}
exact-logic-abi = {{ path = {:?} }}
"#,
        root().join("logic/abi")
    );
    fs::create_dir_all(app.join("logic/src"))?;
    for (file, text) in [
        ("app.contract", include_str!("queries.contract")),
        (
            "app.json",
            r#"{"app": {"id": "org.exact.canvas-queries", "name": "Canvas Queries"}, "rust": {"module": {"package": "resident-canvas-logic"}}}"#,
        ),
        ("logic/Cargo.toml", &logic),
        (
            "logic/src/lib.rs",
            "exact_logic_abi::export!(resident_canvas_data::App, resident_canvas_data::App);\nexact_logic_abi::export_draw!(resident_canvas_data::App);\n",
        ),
    ] {
        fs::write(app.join(file), text)?;
    }
    let product = build::build_simulator_app("canvas-queries", &app.join("app.contract"))?;
    let mut device = Simulator::named(&format!("canvas-queries-{}", std::process::id()))?;
    let run = out.join("observe-queries");
    let swift =
        include_str!("Queries.swift").replace("org.exact.canvas-queries", &product.identifier);
    let log = fs::create_dir_all(&run)
        .map_err(Into::into)
        .and_then(|()| observer::install(&device.id, &product.bundle))
        .and_then(|()| observer::observe(&device.id, &run, &swift, "Test Case"));
    device.delete()?;
    let log = log?;
    let passed = |line: &str| line.contains("testDrawsWhat") && line.contains("passed");
    assert!(log.lines().any(passed), "{log}");
    Ok(())
}
