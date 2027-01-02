use super::*;
use contract::PortCompiled;
use serde_json::{json, Value};
use std::fs;

const ROOMS: &str = r#"type Room = { id: string, topic: string, description: string, name: string }

collection rooms: Room key id origin:
  order (id)

routes nav:
  home "/" Home:
    room "/rooms/:id" Detail

component App:
  view:
    main:
      outlet

component Home:
  view:
    list virtualized=true height=240 estimated-item-height=48:
      for r in rooms:
        row height=48:
          text r.name

component Detail(id: string):
  view:
    text id
"#;

/// What a Mac build of `source` offers, as its generated Swift, or why the check refuses it.
fn rooms(source: &str, entities: Value) -> Result<Option<Rows>, String> {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("app.contract");
    fs::write(&entry, source).unwrap();
    let manifest = json!({
        "app": {"id": "org.example.rooms", "name": "Rooms"},
        "intents": {"entities": entities},
    });
    fs::write(dir.path().join("app.json"), manifest.to_string()).unwrap();
    let compiled = contract::compile_path_ported_for_target(&entry, "macos")
        .map_err(|errors| errors[0].message.clone())?;
    let PortCompiled::Collection(compiled) = compiled else {
        panic!("expected a collection")
    };
    let checked = crate::admit::admit_collection(&compiled);
    let rows = select(&compiled.plan, &Manifest::read(dir.path())?);
    assert_eq!(checked.err(), rows.as_ref().err().cloned());
    rows
}

#[test]
fn a_kind_offers_the_rows_of_the_local_collection() {
    let room = json!({"title": "Room", "rows": "rooms", "url": "/rooms/%s", "search": true});
    let rows = rooms(ROOMS, json!({"room": room})).unwrap().unwrap();
    assert_eq!((rows.label, rows.detail), (3, Some(2)));
    let (mut header, mut swift) = Default::default();
    swift += "func appOriginLinks() {\n    return links\n}\n";
    rows.link(&mut header, &mut swift);
    assert!(swift.contains(
        r#"rows(links, "room", "/rooms/%s", 3, 2, true, collectionRowsChanged)
    return links
"#
    ));
    for text in [
        "func appSpotlightRoute(_ id: String) -> String",
        r#"let template = "/rooms/%s""#,
    ] {
        assert!(swift.contains(text), "{text}\n{swift}");
    }
    let dir = tempfile::tempdir().unwrap();
    let handler = |rows: &Rows| {
        (rows.sources(dir.path()).unwrap().iter()).any(|p| p.ends_with("MacSpotlight.swift"))
    };
    assert!(handler(&rows));

    let quiet = json!({"title": "Room", "rows": "rooms", "url": "/rooms/%s"});
    let quiet = rooms(ROOMS, json!({"room": quiet})).unwrap().unwrap();
    let mut swift = String::from("    return links\n");
    quiet.link(&mut String::new(), &mut swift);
    assert!(swift.contains("3, 2, false, collectionRowsChanged)"));
    assert!(!swift.contains("appSpotlightRoute") && !handler(&quiet));
    let other = json!({"city": {"title": "City", "rows": "cities"}, "tag": {"title": "Tag"}});
    assert!(rooms(ROOMS, other).unwrap().is_none());
}

#[test]
fn a_kind_that_cannot_offer_its_rows_says_what_to_change() {
    let room = json!({"title": "Room", "rows": "rooms", "url": "/rooms/%s"});
    let with = |key: &str, value: Value| {
        let mut room = room.clone();
        room[key] = value;
        json!({ "room": room })
    };
    for (source, entities, remedy) in [
        (
            ROOMS,
            json!({"room": {"rows": "rooms", "url": "/rooms/%s"}}),
            "/intents/entities/room/title: Add the required member",
        ),
        (
            ROOMS,
            with("title", json!("  \t")),
            "intents.entities.room.title needs a name",
        ),
        (
            ROOMS,
            json!({"room": {"title": "Room", "rows": "rooms"}}),
            "Add the path",
        ),
        (
            ROOMS,
            with("url", json!("/halls/%s")),
            "intents.entities.room.url cannot open /halls/%s",
        ),
        (ROOMS, with("rows", json!("halls")), "Set `rows` to `rooms`"),
        (
            ROOMS,
            json!({"room": room, "hall": room}),
            "another kind names already",
        ),
        (
            &ROOMS.replace("name", "label"),
            json!({"room": room}),
            "`title` or `name`",
        ),
    ] {
        let error = rooms(source, entities).err().unwrap();
        assert!(error.contains(remedy), "{remedy}: {error}");
    }
}

#[test]
fn an_app_without_a_local_collection_refuses_its_keys() {
    let dir = tempfile::tempdir().unwrap();
    let source = "component App:\n  view:\n    text \"Rooms\"\n";
    let plan = contract::compile(source).unwrap();
    for (key, value) in [("url", json!("/rooms/%s")), ("search", json!(true))] {
        let mut room = json!({"title": "Room", "rows": "rooms"});
        room[key] = value;
        let manifest = json!({
            "app": {"id": "org.example.rooms", "name": "Rooms"},
            "intents": {"entities": {"room": room}},
        });
        fs::write(dir.path().join("app.json"), manifest.to_string()).unwrap();
        let errors = crate::admit::admit_plan(&plan, dir.path(), false).unwrap_err();
        let named = format!("intents.entities.room.{key}");
        assert!(
            errors.iter().any(|e| e.message.contains(&named)
                && e.message.contains("Remove `url` and `search: true`")),
            "{errors:?}"
        );
    }
    let quiet = json!({
        "app": {"id": "org.example.rooms", "name": "Rooms"},
        "intents": {"entities": {"room": {"title": "Room", "rows": "rooms", "search": false}}},
    });
    fs::write(dir.path().join("app.json"), quiet.to_string()).unwrap();
    crate::admit::admit_plan(&plan, dir.path(), false).unwrap();
}

#[test]
fn account_rows_stay_out_of_search() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("app.contract");
    fs::write(
        &entry,
        include_str!("../../../apps/notes/release/app.contract"),
    )
    .unwrap();
    let mut manifest: Value =
        serde_json::from_str(include_str!("../../../apps/notes/release/app.json")).unwrap();
    for (key, value) in [("url", json!("/notes/%s")), ("search", json!(true))] {
        let mut note = json!({"title": "Note", "rows": "notes"});
        note[key] = value;
        manifest["intents"] = json!({"entities": {"note": note}});
        fs::write(dir.path().join("app.json"), manifest.to_string()).unwrap();
        let PortCompiled::Collection(compiled) =
            contract::compile_path_ported_for_target(&entry, "macos").unwrap()
        else {
            panic!()
        };
        let error = crate::admit::admit_collection(&compiled).unwrap_err();
        assert!(
            error.contains(&format!("intents.entities.note.{key}")),
            "{error}"
        );
        let errors = crate::admit::check_macos_product(
            compiled.plan.plan(),
            dir.path(),
            Some(&compiled.map),
            true,
            true,
            false,
            false,
        )
        .unwrap_err();
        let named = format!("intents.entities.note.{key}");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains(&named) && e.message.contains("without an account")),
            "{errors:?}"
        );
    }
}
