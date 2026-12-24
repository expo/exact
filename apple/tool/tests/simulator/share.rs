use super::*;

#[path = "../support/ui.rs"]
mod ui;

#[test]
#[ignore = "presents the system share sheet between two standalone apps"]
fn a_text_share_survives_the_sender_and_opens_once() -> Result<()> {
    let fixtures = root().join("apple/tool/tests/simulator/share");
    let sender = build::build_simulator_app("sender", &fixtures.join("sender/app.contract"))?;
    let app = tempfile::tempdir()?;
    let dir = app.path();
    for file in ["app.json", "app.contract"] {
        fs::copy(fixtures.join("league").join(file), dir.join(file))?;
    }
    fs::copy(fixtures.join("league/share.ts"), dir.join("parse.ts"))?;
    fs::write(dir.join("share.ts"), include_str!("share/faults.ts"))?;
    let league = build::build_simulator_app("league", &dir.join("app.contract"))?;
    assert!(!sender.bundle.join("PlugIns").exists());
    let mut device = Simulator::named_for_automation("share-text")?;
    device.install(&league)?;
    device.install(&sender)?;
    let result = ui::run_xctest(
        &device,
        "testReceiveText",
        include_str!("share/Observe.swift"),
    );
    device.delete()?;
    result
}
