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
  view:
    main width="100%" height="100%":
      outlet

component Start:
  view:
    text "Start" testId="start"

component Home:
  action addUnicode:
    write rooms.put(Room(id="é", title="East", description="", visits=0))
  action add:
    write rooms.put(Room(id="general", title="General", description="", visits=0))
    write rooms.put(Room(id="a b", title="Library", description="Quiet, please", visits=0))
    write rooms.put(Room(id="old", title="Old", description="", visits=0))
  view:
    column:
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
    for step in ["write", "refused", "read", "stop"] {
        if step == "stop" {
            fs::remove_file(&mark).unwrap();
        }
        if step == "refused" {
            fs::write(&refuses, "").unwrap();
        } else if refuses.exists() {
            fs::remove_file(&refuses).unwrap();
        }
        let log = dir.path().join(step);
        let mut cmd = Command::new(&built.executable);
        // The app's own folder, which Foundation finds below this home.
        cmd.env("CFFIXED_USER_HOME", &home)
            .env("INDEX", &index)
            .env("STEP", step)
            .arg("--exact-background")
            .stdout(fs::File::create(&log).unwrap());
        assert!(
            run_probe_command(&built.executable, &mut cmd).success(),
            "{step}"
        );
        if step == "stop" {
            assert!(mark.is_file());
            assert_eq!(fs::read_to_string(index.join("general")).unwrap(), "Lobby");
        } else {
            assert!(fs::read_to_string(log).unwrap().contains("done"), "{step}");
        }
    }
    manifest["intents"]["entities"]["room"]["search"] = false.into();
    fs::write(app.join("app.json"), manifest.to_string()).unwrap();
    let quiet = build_app(
        &app,
        &release_in(workspace_root().join("target/macos-rows")),
    )
    .unwrap();
    for step in ["quiet", "quietAgain"] {
        let mut cmd = Command::new(&quiet.executable);
        cmd.env("CFFIXED_USER_HOME", &home)
            .env("INDEX", &index)
            .env("STEP", step)
            .arg("--exact-background");
        assert!(run_probe_command(&quiet.executable, &mut cmd).success());
        assert!(!mark.exists());
    }
}
