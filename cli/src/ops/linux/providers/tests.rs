use super::*;
use crate::ops::linux;

#[test]
fn an_app_links_the_search_for_nearby_services() {
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../modules/packages/local-network/tests");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for file in ["app.json", "app.contract"] {
        fs::copy(fixture.join("speakers").join(file), root.join(file)).unwrap();
    }
    let (app, plan, _) = linux::compile(root, false, None).unwrap();
    let recommended = linux::recommends(&app.images, &plan);
    assert_eq!(recommended, "Recommends: avahi-daemon\n");
    let (mut sources, _) = Sources::verified(root, &plan, &app).unwrap();
    sources.main(b"");
    let main = String::from_utf8_lossy(&sources.stage.files["src/main.rs"]);
    assert!(main.contains("Package::nearby_services(include_bytes!(\"nearby.json\"))"));
    assert!(sources.stage.files.contains_key(NEARBY));
    let source = "src/providers/nearby.rs";
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/linux");
    assert!(sdk.join(source).exists());
    let id = local::local_network::PACKAGE_ID;
    binds_installed_source(&mut sources, root, id, source);
}

/// The app of the guide, and one that also has reminders.
#[test]
fn an_app_links_the_login_item() {
    let guide = include_str!("../../../../../docs/site/pages/platforms/linux.md");
    let section = guide.split_once("\n## Open at login\n").unwrap().1;
    let example = section.split_once("```contract\n").unwrap().1;
    let menu = example.split_once("```").unwrap().0;
    let reminders = menu
        .replace(
            "component App:",
            "use cancelLocal from \"@exact/notifications\"\ncomponent App:",
        )
        .replace("    focus()", "    focus()\n    cancelLocal(id=\"one\")");
    let deliver = r#", "@exact/notifications"], "grants": ["notifications.deliver""#;
    for (source, packages, service) in [
        (menu, "", "desktop\""),
        (&*reminders, deliver, "\"notifications\""),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let manifest = format!(
            r#"{{"app":{{"id":"org.example.tray","name":"My \"tray\""}},"packages":["@exact/login-item"{packages}]}}"#
        );
        fs::write(root.join("app.json"), manifest).unwrap();
        fs::write(root.join("app.contract"), source).unwrap();
        let (app, plan, _) = linux::compile(root, false, None).unwrap();
        let (mut sources, _) = Sources::verified(root, &plan, &app).unwrap();
        let (features, _) = linked(&sources, &app, &plan);
        assert!(features.contains(service), "{features}");
        assert!(features.contains("\"login-item") && features.contains("\"tray"));
        sources.main(b"");
        let main = String::from_utf8_lossy(&sources.stage.files["src/main.rs"]);
        let package = r#"Package::login_item(include_bytes!("login.json"), "org.example.tray", "My \"tray\"")?"#;
        assert!(main.contains(package), "{main}");
        if packages.is_empty() {
            let id = local::login_item::PACKAGE_ID;
            binds_installed_source(&mut sources, root, id, "src/providers/login.rs");
        }
    }
}
