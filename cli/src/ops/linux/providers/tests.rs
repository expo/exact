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
            let host = root.join("linux-sdk/host/linux");
            let portal = host.join("src/portal.rs");
            fs::create_dir_all(host.join("src")).unwrap();
            fs::write(&portal, "").unwrap();
            binds_installed_source(&mut sources, root, id, "src/providers/login.rs");
            fs::write(&portal, "+portal").unwrap();
            sources.bind_standard(&host).unwrap();
            let release: local::Release =
                serde_json::from_slice(&sources.stage.files["src/release.json"]).unwrap();
            let digest = exact_module_schema::digest::sha256_hex(b"replacement+portal");
            assert_eq!(release.implementations[id], digest);
        }
    }
}

#[test]
fn a_collection_links_the_login_item() {
    let source = r#"use setLoginItem, LoginItem from "@exact/login-item"
type Note = { id: string, title: string }
collection notes: Note key id origin:
  order (id)
component App:
  mutation saved as shape LoginItem
  action enable:
    send saved = setLoginItem(enabled=true)
  view:
    column:
      button "Open at login" press=enable
      list virtualized=true height=200 estimated-item-height=48:
        for n in notes:
          row height=48:
            text n.title
"#;
    let reminders = source
        .replace(
            "component App:",
            "use cancelLocal from \"@exact/notifications\"\ncomponent App:",
        )
        .replace(
            "    send saved",
            "    cancelLocal(id=\"one\")\n    send saved",
        );
    let notes = Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/notes/release");
    let read = |file| fs::read_to_string(notes.join(file)).unwrap();
    let account = read("app.contract")
        .replacen(
            "component ",
            "use loginItem, LoginItem from \"@exact/login-item\"\ncomponent ",
            1,
        )
        .replacen(
            "  action add:",
            "  resource login = loginItem() as shape LoginItem\n  action add:",
            1,
        );
    let device = r#"{"app":{"id":"org.example.notes","name":"Notes"}}"#;
    let login = "@exact/login-item";
    for (source, manifest, packages, grants, service, lock) in [
        (
            source,
            device,
            vec![login],
            vec![],
            r#"desktop", "commands", "origin", "login-item"#,
            "commands-origin-Provider.lock",
        ),
        (
            &*reminders,
            device,
            vec![login, local::NOTIFICATIONS],
            vec!["notifications.deliver"],
            r#"desktop", "notifications", "origin", "login-item"#,
            "origin-Provider.lock",
        ),
        (
            &*account,
            &*read("app.json"),
            vec![login],
            vec![],
            r#"reads", "commands", "account", "login-item"#,
            "commands-account-Provider.lock",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut manifest: serde_json::Value = serde_json::from_str(manifest).unwrap();
        manifest["packages"] = packages.into();
        manifest["grants"] = grants.into();
        fs::write(root.join("app.json"), manifest.to_string()).unwrap();
        fs::write(root.join("app.contract"), source).unwrap();
        let (app, plan, _) = linux::compile(root, false, None).unwrap();
        linux::tests::open(&app, &plan, root).unwrap();
        let (mut sources, _) = Sources::verified(root, &plan, &app).unwrap();
        let linked = linked(&sources, &app, &plan);
        assert_eq!(linked, (service.to_owned(), lock.to_owned()));
        sources.main(b"");
        let main = String::from_utf8_lossy(&sources.stage.files["src/main.rs"]);
        assert!(main.contains("Package::login_item("), "{main}");
    }

    let compiled = source
        .replace(
            "  mutation saved",
            "  resource total = counted() as shape number\n  mutation saved",
        )
        .replace("\"Open at login\"", "`Open at login ${total}`");
    let rust = r#"use exact_app::Error;
#[derive(Default)]
struct App;
exact_app::export!(App: counted);
impl App {
    async fn counted(&self) -> Result<f64, Error> { Ok(1.0) }
}
"#;
    let named = device.replace("}}", "},\"packages\":[\"@exact/login-item\"]}");
    for script in [false, true] {
        if script && exact_js_ts_build::Tools::resolve().is_err() {
            continue;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("app.json"), &named).unwrap();
        fs::write(root.join("app.rs"), rust).unwrap();
        let mut source = compiled.clone();
        if script {
            fs::write(
                root.join("app.ts"),
                "export const trimmed = (s: string) => s.trim();",
            )
            .unwrap();
            source = source.replace(
                "  mutation saved",
                "  resource tidy = trimmed(\"Tea\") as shape string else empty()\n  mutation saved",
            );
        }
        fs::write(root.join("app.contract"), source).unwrap();
        let (app, plan, _) = linux::compile(root, false, None)
            .unwrap_or_else(|reason| panic!("app.ts {script}: {reason}"));
        assert_eq!(app.app_code.as_ref().unwrap().sources, ["counted"]);
        linux::tests::open(&app, &plan, root).unwrap();
    }

    let fetch = source
        .replace(
            "component App:",
            "source count() -> number:\n  url \"https://example.org/count\"\ncomponent App:",
        )
        .replace(
            "  mutation saved",
            "  resource total = count() as shape number\n  mutation saved",
        );
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("app.json"), named).unwrap();
    fs::write(root.join("app.contract"), fetch).unwrap();
    assert_eq!(
        linux::compile(root, false, None).err().unwrap(),
        "To use the login item in an app with a collection on Linux, omit network requests and remote images."
    );
}

/// The status example of the guide (`modules/PACKAGES.md`) with and without its questions.
#[test]
fn only_an_app_that_asks_links_the_permission_read() {
    let fixture = contract::root::checkout().join("modules/packages/notifications/tests/status");
    let source = fs::read_to_string(fixture.join("app.contract")).unwrap();
    let posts = r#"use scheduleLocal from "@exact/notifications"
component App:
  action remind:
    scheduleLocal(id="42", title="Cards ready")
  view:
    button "Remind" press=remind
"#;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::copy(fixture.join("app.json"), root.join("app.json")).unwrap();
    for (source, asks) in [(&*source, true), (posts, false)] {
        fs::write(root.join("app.contract"), source).unwrap();
        let (app, plan, _) = linux::compile(root, false, None).unwrap();
        linux::tests::open(&app, &plan, root).unwrap();
        let (mut sources, _) = Sources::verified(root, &plan, &app).unwrap();
        sources.main(b"");
        let main = String::from_utf8_lossy(&sources.stage.files["src/main.rs"]);
        let read = "reminders.with_permission(exact_linux::providers::allowed)";
        assert_eq!(main.contains(read), asks, "{main}");
        assert_eq!(main.contains("permission"), asks, "{main}");
        if asks {
            // The answer to a question is part of the release too.
            let host = root.join("linux-sdk/host/linux");
            let part = host.join("src/providers/reminders.rs");
            fs::create_dir_all(part.parent().unwrap()).unwrap();
            fs::write(host.join("src/providers/notifications.rs"), "").unwrap();
            let missing = sources.bind_standard(&host).unwrap_err();
            assert!(missing.contains(part.to_str().unwrap()), "{missing}");
        }
    }
}

#[test]
fn a_refusal_names_the_package_of_an_app_that_only_asks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = r#"use notificationStatus, NotificationStatus from "@exact/notifications"
component App:
  resource permission = notificationStatus() as shape NotificationStatus
  view:
    text permission.state
"#;
    fs::write(root.join("app.contract"), source).unwrap();
    for (key, setting) in [
        ("drawing", r#"{"drawers":["Chart"]}"#),
        ("updates", r#"{"mode":"nextLaunch"}"#),
    ] {
        let manifest = format!(
            r#"{{"app":{{"id":"org.example.notes","name":"Notes"}},"packages":["@exact/notifications"],"grants":["notifications.deliver"],"host":{{"linux":{{"{key}":{setting}}}}}}}"#
        );
        fs::write(root.join("app.json"), manifest).unwrap();
        let reason = linux::compile(root, false, None).err().expect(key);
        let remedy = format!("omit host.linux.{key} from app.json.");
        assert_eq!(
            reason,
            format!("To use @exact/notifications on Linux, {remedy}")
        );
    }
}

#[test]
fn a_window_with_reminders_links_the_browser_for_an_address() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("app.json"), r#"{"app":{"id":"org.example.notes","name":"Notes"},"packages":["@exact/notifications"],"grants":["notifications.deliver"]}"#).unwrap();
    for (action, features, lock) in [
        ("", r#"desktop", "notifications"#, "Provider.lock"),
        (
            "\n    openURL(\"https://help.example/\")",
            r#"desktop", "commands", "notifications", "web-links"#,
            "commands-Provider.lock",
        ),
    ] {
        let source = format!("use cancelLocal from \"@exact/notifications\"\ncomponent Notes:\n  action clear:\n    cancelLocal(id=\"one\"){action}\n  view:\n    button \"Clear\" press=clear\n");
        fs::write(root.join("app.contract"), source).unwrap();
        let (app, plan, _) = linux::compile(root, false, None).unwrap();
        let linked = services(&app, &plan, false);
        assert_eq!(linked, (features.to_owned(), lock.to_owned()));
    }
}
