//! The number on the app's icon on a simulated Home Screen, with and without the permission.
#![cfg(target_os = "macos")]

#[path = "navigation_forms/observer.rs"]
mod observer;

use exact_apple_tool::{
    build, root,
    simulator::{pin, simctl},
    Result,
};

struct Phone(String);

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = simctl(&["shutdown", &self.0]);
        let _ = simctl(&["delete", &self.0]);
    }
}

#[test]
#[ignore = "answers the system's permission request on an owned iOS simulator"]
fn the_icon_shows_the_number_only_with_the_permission() -> Result<()> {
    let app = root().join("modules/packages/notifications/tests/badge/app.contract");
    let product = build::build_simulator_app("app-badge", &app)?;
    let out = build::product_directory("ui-tests").join("app-badge");
    let pin = pin();
    let phone = Phone(simctl(&[
        "create",
        "exact3-app-badge",
        pin.device_type,
        pin.runtime,
    ])?);
    simctl(&["bootstatus", &phone.0, "-b"])?;
    // Each case answers the request of a new installation.
    for case in ["granted", "afterReminder", "beforeReminder", "refused"] {
        let _ = simctl(&["uninstall", &phone.0, &product.identifier]);
        observer::install(&phone.0, &product.bundle)?;
        let source = include_str!("app_badge/Home.swift")
            .replace("BUNDLE_ID", &product.identifier)
            .replace(&format!("func {case}"), &format!("func test_{case}"));
        let log = observer::observe(&phone.0, &out, &source, "Test Case")?;
        assert!(
            log.lines()
                .any(|line| line.contains(case) && line.contains("passed")),
            "{case}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "taps a local reminder on an owned iOS simulator"]
fn reminder_opens_the_import() -> Result<()> {
    let app = root().join("modules/packages/notifications/tests/route/app.contract");
    let product = build::build_simulator_app("reminder-route", &app)?;
    let out = build::product_directory("ui-tests").join("reminder-route");
    let pin = pin();
    let phone = Phone(simctl(&[
        "create",
        "exact3-g-notif-route",
        pin.device_type,
        pin.runtime,
    ])?);
    simctl(&["bootstatus", &phone.0, "-b"])?;
    observer::install(&phone.0, &product.bundle)?;
    let source = include_str!("app_badge/Home.swift")
        .replace("BUNDLE_ID", &product.identifier)
        .replace("func reminderRoute", "func test_reminderRoute");
    let log = observer::observe(&phone.0, &out, &source, "Test Case")?;
    assert!(
        log.lines()
            .any(|line| line.contains("reminderRoute") && line.contains("passed")),
        "{log}"
    );
    Ok(())
}
