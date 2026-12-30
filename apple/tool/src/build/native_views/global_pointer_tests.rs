use super::*;

#[test]
fn seeded_global_pointer_counts_each_button_and_removes_the_monitor() {
    let test = concat!(
        include_str!("../../../tests/GlobalPointerClicks.swift"),
        include_str!("../../../tests/GlobalPointerTest.swift")
    );
    let provider = provider_source("global-pointer")
        .replace("NSEvent.addGlobal", "probe.get()!.addGlobal")
        .replace("NSEvent.removeMonitor", "probe.get()!.removeMonitor");
    run_provider(test, &provider);
    for (from, to, exit) in [
        (
            "event.cgEvent?.location",
            "event.cgEvent?.unflippedLocation",
            41,
        ),
        (
            "override func destroy() { finish() }",
            "override func destroy() {}",
            42,
        ),
    ] {
        let (_dir, mut program) = build_provider(test, &provider.replace(from, to));
        assert_eq!(program.status().unwrap().code(), Some(exit), "{from}");
    }
}

#[test]
fn global_pointer_requires_a_person_to_start() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    for (file, text) in local::install::files("global-pointer").unwrap() {
        let path = app.join("modules/global-pointer").join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::write(
        app.join("app.json"),
        r#"{
          "app":{"id":"example.guide","name":"Guide"},
          "packages":["local/global-pointer"],
          "grants":["device.global-pointer"]
        }"#,
    )
    .unwrap();
    fs::copy(
        root().join("modules/schema/src/local/install/global-pointer/example.contract"),
        app.join("app.contract"),
    )
    .unwrap();
    let pkg = packages_for(app, "macos");
    assert!(pkg.purposes.is_empty());
    let mut args = build("macos", &pkg, app);
    fs::write(
        app.join("Test.swift"),
        concat!(
            include_str!("../../../tests/GlobalPointerClicks.swift"),
            include_str!("../../../tests/GlobalPointerWindow.swift")
        ),
    )
    .unwrap();
    args.extend(strings(&[
        "-parse-as-library",
        "-I",
        ".",
        "Test.swift",
        "-o",
        "test",
    ]));
    crate::run_swift_in(app, &args, app).unwrap();
    let mut command = std::process::Command::new(app.join("test"));
    if std::env::var("EXACT_GLOBAL_POINTER_WINDOW").as_deref() == Ok("1") {
        command.arg("--window");
    }
    assert!(command.status().unwrap().success());
}
