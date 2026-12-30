#![cfg(target_os = "macos")]

#[path = "navigation_forms/observer.rs"]
mod observer;
#[path = "../../../host/macos/tests/paste/reader.rs"]
mod reader;

use exact_apple_tool::{build, simulator::Simulator, Result};
use std::fs;

/// The macOS window test pastes into the same declarations.
#[test]
#[ignore = "builds a UIKit product and pastes from another app's clipboard on a fresh simulator"]
fn paste_hands_over_files_and_types_text() -> Result<()> {
    let fixture = tempfile::tempdir().map_err(|e| e.to_string())?;
    let source = fixture.path().join("app.contract");
    let contract = include_str!("../../../host/macos/tests/paste/paste.contract")
        .replace(
            "  action pasted(e: ClipboardEvent):\n",
            "  state html = \"\"\n  action pasted(e: ClipboardEvent):\n    html = match e.html { case some(h) => h, case none => \"none\" }\n",
        )
        .replace("      text log testId=\"log\"\n", "      text log testId=\"log\"\n      text html testId=\"html\"\n");
    let device = Simulator::fresh_named("paste")?;
    let options = |development| build::Options {
        simulator: true,
        development,
        reference: false,
    };
    // A release selects its engine for the plan. The development product links the general one.
    for development in [false, true] {
        let mut manifest = serde_json::json!({"app": {"id": "org.example.paste", "name": "Paste"}});
        let mut contract = contract.clone();
        if !development {
            contract = reader::read_first_file(fixture.path(), "ios", &contract);
            reader::admit(&mut manifest);
        }
        fs::write(&source, contract).map_err(|e| e.to_string())?;
        fs::write(fixture.path().join("app.json"), manifest.to_string())
            .map_err(|e| e.to_string())?;
        let product = if development {
            build::build_app_from(options(development), "paste", &source)?
        } else {
            build::build_app_core_from(options(development), "paste", &source)?
        };
        observer::install(&device.id, &product.bundle)?;
        let out = fixture.path().join(format!("development-{development}"));
        fs::create_dir(&out).map_err(|e| e.to_string())?;
        let test = [
            &include_str!("paste/Paste.swift").replace("BUNDLE_ID", &product.identifier),
            include_str!("paste/Composition.swift"),
            include_str!("paste/Copies.swift"),
            include_str!("../../paste/PasteReport.swift"),
            include_str!("../../paste/AreaPaste.swift"),
            include_str!("../../scene/PasteOrder.swift"),
            include_str!("../../scene/PastePlain.swift"),
        ]
        .join("\n");
        observer::observe(&device.id, &out, &test, "PasteTests")?;
    }
    Ok(())
}

#[test]
#[ignore = "copies and pastes cards with the system commands on an owned iPad"]
fn focused_lists_paste_cards() -> Result<()> {
    let fixture = tempfile::tempdir()?;
    let source = fixture.path().join("app.contract");
    fs::write(
        &source,
        include_str!("../../../modules/packages/clipboard/tests/cards.contract"),
    )?;
    fs::copy(
        exact_apple_tool::root().join("modules/packages/clipboard/tests/copy/app.json"),
        fixture.path().join("app.json"),
    )?;
    let product = build::build_app_core_from(
        build::Options {
            simulator: true,
            development: false,
            reference: false,
        },
        "cards",
        &source,
    )?;
    let device = Simulator::pad("f3-list-paste-items")?;
    observer::install(&device.id, &product.bundle)?;
    let test = include_str!("paste/Cards.swift").replace("BUNDLE_ID", &product.identifier);
    observer::observe(&device.id, fixture.path(), &test, "CardTests")?;
    Ok(())
}
