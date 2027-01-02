//! A local collection gives its rows to Spotlight and Shortcuts.
use super::*;

const ROOMS: &str = r#"type Room = { id: string, title: string, description: string, visits: number }

collection rooms: Room key id origin:
  order (id)

routes nav:
  root "/" Start
  home "/inbox" Home:
    about "/about" About
    room "/rooms/:id" Detail

component App:
  state draft = "" restore
  view:
    main width="100%" height="100%":
      outlet

component Start:
  view:
    text "Start" testId="start"

component Home:
  action addBadKey:
    write rooms.put(Room(id="team\\general", title="Backslash", description="", visits=0))
    write rooms.put(Room(id="z", title="Last", description="", visits=0))
  action addUnicode:
    write rooms.put(Room(id="é", title="East", description="", visits=0))
  action add:
    write rooms.put(Room(id="general", title="General", description="", visits=0))
    write rooms.put(Room(id="a b", title="Library", description="Quiet, please", visits=0))
    write rooms.put(Room(id="old", title="Old", description="", visits=0))
  view:
    column:
      button "Bad key" press=addBadKey testId="bad"
      button "Unicode" press=addUnicode testId="unicode"
      button "Add" press=add testId="add"
      a "About" href="/about" testId="about"
      list virtualized=true height=240 estimated-item-height=48:
        for r in rooms:
          row height=48:
            text r.title

component About:
  state visited = false
  action rename:
    write rooms.put(Room(id="general", title="Lobby", description="", visits=0))
  action visit:
    write rooms.put(Room(id="general", title="Lobby", description="", visits=1))
    visited = true
  action remove:
    write rooms.remove("old")
  view:
    column:
      button "Rename" press=rename testId="rename"
      button "Visit" press=visit testId="visit"
      button "Remove" press=remove testId="remove"
      if visited:
        text "Visited" testId="visited"

component Detail(id: string):
  view:
    scroll display="flex" height=80 flex-direction=`column${id == "z" ? "-reverse" : ""}`:
      text `Room ${id}` testId=`opened-${id}`
"#;

#[test]
#[ignore = "builds and launches a collection app with a Spotlight index double"]
fn a_collection_gives_its_rows_to_spotlight_and_shortcuts() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    let launch = app.join("modules/double/apple/launch");
    fs::create_dir_all(&launch).unwrap();
    fs::write(
        launch.join("Double.swift"),
        include_str!("RowsLaunch.swift"),
    )
    .unwrap();
    fs::write(app.join("app.contract"), ROOMS).unwrap();
    let mut manifest = serde_json::json!({
        "app": {"id": "org.example.rows", "name": "Rooms"},
        "start_url": "/inbox",
        "launch": ["double"],
        "intents": {"entities": {
            "room": {"title": "Room", "rows": "rooms", "url": "/rooms/%s", "search": true}
        }}
    });
    fs::write(app.join("app.json"), manifest.to_string()).unwrap();
    let built = build_app(
        &app,
        &release_in(workspace_root().join("target/macos-rows")),
    )
    .unwrap();

    let metadata = built
        .bundle
        .join("Contents/Resources/Metadata.appintents/extract.actionsdata");
    let metadata: serde_json::Value = serde_json::from_slice(&fs::read(metadata).unwrap()).unwrap();
    let action = &metadata["actions"]["OpenCollectionRow"];
    assert_eq!(action["title"]["key"], "Open Room", "{metadata}");
    assert!(
        metadata["entities"]["CollectionRow"].is_object(),
        "{metadata}"
    );

    let (home, index) = (dir.path().join("home"), dir.path().join("index"));
    fs::create_dir(&home).unwrap();
    fs::create_dir(&index).unwrap();
    let refuses = dir.path().join("index.refuses");
    let mark = home.join("Library/Application Support/org.example.rows/Origin.rows.given");
    let launch = |exe: &Path, step: &str| {
        let mut cmd = Command::new(exe);
        cmd.env("CFFIXED_USER_HOME", &home)
            .env("INDEX", &index)
            .env("STEP", step);
        if step == "storeRefused" {
            // A headless app exits when the store refuses the first window.
            cmd.arg("--exact-origin-dir").arg(&mark);
        } else {
            cmd.arg("--exact-background");
        }
        let log = dir.path().join(step);
        cmd.stdout(fs::File::create(&log).unwrap());
        let errors = dir.path().join("errors");
        cmd.stderr(fs::File::create(&errors).unwrap());
        let success = run_probe_command(exe, &mut cmd).success();
        let errors = fs::read_to_string(errors).unwrap();
        assert!(success, "{step}: {errors}");
        if step != "stop" {
            assert!(fs::read_to_string(log).unwrap().contains("done"), "{step}");
        }
        match step {
            "bad" => assert!(errors.contains("intents.entities.room: "), "{errors}"),
            "refusedBoot" => assert!(errors.contains("layout.reverse-scroll"), "{errors}"),
            "removedRoute" => assert!(errors.contains("exact-macos refusal:"), "{errors}"),
            _ => {}
        }
        assert!(!errors.contains("team"), "the log names a key: {errors}");
    };
    launch(&built.executable, "write");
    fs::write(&refuses, "").unwrap();
    launch(&built.executable, "refused");
    fs::remove_file(&refuses).unwrap();
    for step in [
        "read",
        "cold",
        "restored",
        "missing",
        "intent",
        "warm",
        "tail",
        "empty",
        "storeRefused",
        "pending",
        "stuck",
        "retry",
        "bad",
        "badCold",
        "duringLookup",
    ] {
        launch(&built.executable, step);
    }

    let separate = ROOMS.replace("Detail\n", "Detail window=new\n");
    fs::write(app.join("app.contract"), separate).unwrap();
    let windows = build_app(
        &app,
        &release_in(workspace_root().join("target/macos-rows")),
    )
    .unwrap();
    for step in [
        "cold",
        "restored",
        "missing",
        "reopen",
        "bad",
        "duringLookup",
        "refusedBoot",
        "io",
    ] {
        launch(&windows.executable, step);
    }

    // The reindex in "io" waits for the final acknowledgement byte.
    let acknowledged = fs::read(&mark).unwrap();
    fs::remove_file(&mark).unwrap();
    launch(&windows.executable, "stop");
    assert!(mark.is_file());
    assert_eq!(fs::read_to_string(index.join("general")).unwrap(), "Lobby");
    manifest["intents"]["entities"]["room"]["search"] = false.into();
    manifest["host"] = serde_json::json!({"macos": {"window": {"keepRunning": true}}});
    let kept = ROOMS.replace(
        "component App:",
        "component App:\n  mutation saved as shape string keep 5m",
    );
    fs::write(app.join("app.contract"), kept).unwrap();
    fs::write(app.join("app.json"), manifest.to_string()).unwrap();
    let quiet = build_app(
        &app,
        &release_in(workspace_root().join("target/macos-rows")),
    )
    .unwrap();
    launch(&quiet.executable, "quiet");
    launch(&quiet.executable, "quietAgain");
    launch(&quiet.executable, "removedRoute");
    fs::write(&mark, &acknowledged).unwrap();
    fs::write(index.join("general"), "Lobby").unwrap();
    launch(&quiet.executable, "blocked");
    assert_eq!(fs::read(&mark).unwrap(), acknowledged);
    launch(&quiet.executable, "quiet");
    fs::write(index.join("general"), "Lobby").unwrap();
    fs::remove_dir_all(mark.parent().unwrap()).unwrap();
    launch(&quiet.executable, "lost");
}
