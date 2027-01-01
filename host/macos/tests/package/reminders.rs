//! A saved notification can arrive while the collection is still opening.
use super::*;

#[test]
#[ignore = "builds and launches a collection app with a notification center double"]
fn a_room_reminder_opens_its_route_during_use_and_on_relaunch() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let launch = app.join("modules/double/apple/launch");
    fs::create_dir_all(&launch).unwrap();
    fs::write(
        launch.join("Double.swift"),
        include_str!("ReminderDouble.swift"),
    )
    .unwrap();
    fs::write(app.join("app.contract"), include_str!("rooms.contract")).unwrap();
    let manifest = serde_json::json!({
        "app": {"id": "org.example.roomreminder", "name": "Rooms"},
        "packages": ["@exact/notifications"],
        "grants": ["notifications.deliver"],
        "launch": ["double"]
    });
    fs::write(app.join("app.json"), manifest.to_string()).unwrap();

    let built = build_app(&app, &release_in(dir.path().join("out"))).unwrap();
    let run = |steps: &str| {
        let probe = run_probe(
            Command::new(&built.executable)
                .env("REMINDER", dir.path().join("request"))
                .arg("--exact-origin-dir")
                .arg(dir.path().join("data")),
            &dir.path().join("probe.json"),
            Some(steps),
        );
        assert!(probe["script"]["reasons"].is_null(), "{probe}");
        assert!(probe_texts(&probe).contains(&"Room general"), "{probe}");
    };
    run("press:add;wait-for:remind-general:5000;press:remind-general;wait-for:opened-general:5000");
    run("wait-for:opened-general:5000");
}

#[test]
fn a_room_reminder_needs_its_grant_and_the_mac_provider() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("app.contract");
    fs::write(&entry, include_str!("rooms.contract")).unwrap();
    let manifest = |grants: &[&str]| {
        let config = serde_json::json!({
            "app": {"id": "org.example.roomreminder", "name": "Rooms"},
            "packages": ["@exact/notifications"],
            "grants": grants
        });
        fs::write(dir.path().join("app.json"), config.to_string()).unwrap();
    };
    manifest(&["notifications.deliver"]);
    let (plan, _) = exact_macos::build::compile_app_plan(dir.path()).unwrap();
    assert!(plan
        .modules
        .iter()
        .any(|m| plan.str(m.package) == "local/@exact/notifications"));
    let errors =
        exact_macos::admit::check_macos_product(&plan, dir.path(), None, true, true, false, false)
            .unwrap_err();
    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("scheduleLocal") && e.message.contains("account")),
        "{errors:?}"
    );
    let ios = contract::compile_path_ported_for_target(&entry, "ios")
        .err()
        .unwrap();
    assert!(
        ios.iter()
            .any(|e| e.message.contains("scheduleLocal") && e.message.contains("collections")),
        "{ios:?}"
    );
    let listener = include_str!("rooms.contract")
        .replace("use scheduleLocal", "use scheduleLocal, notificationclick, NotificationEvent")
        .replace("component App:", "component App:\n  state selected = \"\"\n  action receive(e: NotificationEvent):\n    selected = e.id")
        .replace("main width=", "main notificationclick=receive width=");
    fs::write(&entry, listener).unwrap();
    let error = exact_macos::build::compile_app_plan(dir.path())
        .err()
        .unwrap();
    assert!(
        error.contains("notificationclick") && error.contains("tapUrl"),
        "{error}"
    );
    fs::write(&entry, include_str!("rooms.contract")).unwrap();
    manifest(&[]);
    let error = exact_macos::build::compile_app_plan(dir.path())
        .err()
        .unwrap();
    assert!(error.contains("notifications.deliver"), "{error}");
}

#[test]
#[ignore = "opens two room windows through the Spotlight delegate"]
fn spotlight_reuses_the_window_of_a_collection_row() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let launch = app.join("modules/double/apple/launch");
    fs::create_dir_all(&launch).unwrap();
    fs::write(
        launch.join("Double.swift"),
        include_str!("SpotlightLaunch.swift"),
    )
    .unwrap();
    let library = app.join("modules/library");
    fs::create_dir_all(library.join("apple")).unwrap();
    fs::write(
        library.join("module.contract"),
        "module:\n  requires app.spotlight\n  async indexRoom(id: string, title: string) -> unit\n  async removeRoom(id: string) -> unit\n",
    )
    .unwrap();
    // Keep the test's items out of the system index.
    let provider =
        include_str!("RoomLibrary.swift").replace("CSSearchableIndex.default()", "TestIndex()");
    fs::write(
        library.join("apple/Library.swift"),
        provider
            + r#"
struct TestIndex {
  let directory = URL(fileURLWithPath: ProcessInfo.processInfo.environment["INDEX"]!)
  func indexSearchableItems(_ items: [CSSearchableItem]) async throws {
    for item in items {
      let file = directory.appendingPathComponent(item.uniqueIdentifier)
      try item.attributeSet.title!.write(to: file, atomically: true, encoding: .utf8)
    }
  }
  func deleteSearchableItems(withIdentifiers ids: [String]) async throws {
    for id in ids { try FileManager.default.removeItem(at: directory.appendingPathComponent(id)) }
  }
}
"#,
    )
    .unwrap();
    fs::write(
        app.join("app.contract"),
        include_str!("room-search.contract"),
    )
    .unwrap();
    let manifest = serde_json::json!({
        "app": {"id": "org.example.roomsearch", "name": "Rooms"},
        "packages": ["local/library"],
        "grants": ["app.spotlight"],
        "launch": ["double"]
    });
    fs::write(app.join("app.json"), manifest.to_string()).unwrap();
    let built = build_app(&app, &release_in(dir.path().join("out"))).unwrap();
    let log = dir.path().join("result");
    let mut cmd = Command::new(&built.executable);
    let index = dir.path().join("index");
    fs::create_dir(&index).unwrap();
    cmd.env("INDEX", index);
    cmd.args(["--exact-background", "--exact-origin-dir"])
        .arg(dir.path().join("data"))
        .stdout(fs::File::create(&log).unwrap());
    assert!(run_probe_command(&built.executable, &mut cmd).success());
    assert!(fs::read_to_string(log).unwrap().contains("reused"));
}
