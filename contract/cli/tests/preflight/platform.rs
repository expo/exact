use super::*;

const SHARED: &str =
    "component ExtLink(url: string):\n  view:\n    link href=url:\n      text \"Open\"\n";
const BROWSER: &str = r#"use { openBrowser, BrowserResult } from "@exact/in-app-browser"
component ExtLink(url: string):
  mutation reply as shape BrowserResult
  action go:
    send reply = openBrowser(url=url)
  view:
    button "Open" press=go
    if failed(reply):
      text "Failed"
"#;
const APP: &str = r#"use { ExtLink } from "./links.contract" by platform
component App:
  view:
    column:
      ExtLink(url="https://example.com")
"#;
const UNUSED: &str = "manifest-package-unused";
const UNSUPPORTED: &str = "contract-module-target-unsupported";

fn listed(packages: &[&str]) -> Value {
    json!({"app": {"id": "example.platformpkg", "name": "PlatformPkg"}, "packages": packages,
        "host": {"web": {}, "ios": {"minimumOS": "17.4"}, "macos": {"minimumOS": "15.0"}}})
}

/// An app whose iOS and macOS files open links with `@exact/in-app-browser`.
fn links() -> App {
    let app = App::new();
    app.write("app.contract", APP);
    app.write("links.contract", SHARED);
    app.write("links.ios.contract", BROWSER);
    app.write("links.macos.contract", BROWSER);
    app.manifest(&listed(&["@exact/in-app-browser"]));
    app
}

/// The code and package of each refusal, for a check of `target` or of none.
fn refusals(app: &App, target: Option<&str>) -> Vec<(String, String)> {
    let errors = contract::preflight(&app.0, target).err();
    let rows = errors.into_iter().flatten();
    rows.map(|e| (e.code, e.name.unwrap_or_default())).collect()
}

fn targets() -> impl Iterator<Item = Option<&'static str>> {
    let each = contract::MODULE_TARGETS.iter().copied();
    std::iter::once(None).chain(each.map(Some))
}

#[test]
fn a_package_of_another_platforms_file_is_not_unused() {
    let app = links();
    for target in targets() {
        assert_eq!(refusals(&app, target), [], "{target:?}");
    }
    // A file that the platform's file imports counts too.
    app.write("browser.contract", BROWSER);
    let through = "use { ExtLink as Browser } from \"./browser.contract\"\ncomponent ExtLink(url: string):\n  view:\n    Browser(url=url)\n";
    app.write("links.ios.contract", through);
    std::fs::remove_file(app.0.join("links.macos.contract")).unwrap();
    assert_eq!(refusals(&app, Some("web")), []);

    // No file of any target uses the clipboard.
    app.manifest(&listed(&["@exact/in-app-browser", "@exact/clipboard"]));
    let unused = [(UNUSED.to_owned(), "@exact/clipboard".to_owned())];
    for target in targets() {
        assert_eq!(refusals(&app, target), unused, "{target:?}");
    }
    app.write("links.ios.contract", SHARED);
    assert_eq!(refusals(&app, Some("web")).len(), 2);
}

#[test]
fn a_package_is_refused_only_where_the_hosts_own_file_uses_it() {
    let app = links();
    // The named file uses the package, and each host that refuses it has its own file.
    app.write("links.contract", BROWSER);
    for host in ["linux", "windows"] {
        let own = format!("links.{host}.contract");
        let refused = (UNSUPPORTED.to_owned(), "@exact/in-app-browser".to_owned());
        assert_eq!(refusals(&app, Some(host)), [refused], "{host}");
        app.write(&own, SHARED);
        assert_eq!(refusals(&app, Some(host)), [], "{host}");
    }

    let translation = "use translationStatus from \"@exact/translation\"\ncomponent ExtLink(url: string):\n  mutation reply as shape string\n  action go:\n    send reply = translationStatus(source=\"en\", target=\"fr\")\n  view:\n    button \"Open\" press=go\n";
    app.manifest(&listed(&["@exact/translation"]));
    app.write("links.contract", SHARED);
    app.write("links.macos.contract", SHARED);
    app.write("links.ios.contract", translation);
    for target in targets() {
        assert_eq!(refusals(&app, target), [], "{target:?}");
    }
    app.write("links.web.contract", translation);
    let web = refusals(&app, Some("web"));
    assert!(web.iter().all(|(code, _)| code == UNSUPPORTED), "{web:?}");
    assert!(!web.is_empty());
}

#[test]
fn another_platforms_broken_file_is_reported_by_its_own_check() {
    let app = links();
    app.manifest(&listed(&["@exact/in-app-browser", "@exact/clipboard"]));
    app.write("links.macos.contract", "component ExtLink(\n");
    // Whether that file uses the clipboard is unknown.
    assert_eq!(refusals(&app, Some("web")), []);
    let own = refusals(&app, Some("macos"));
    assert!(!own.is_empty() && own.iter().all(|(code, _)| code != UNUSED));
}

#[test]
fn a_watch_entry_chooses_by_platform_too() {
    let app = links();
    app.write(
        "app.contract",
        "component App\n  view\n    text \"Hello\"\n",
    );
    app.write("watch.contract", APP);
    let mut manifest = listed(&["@exact/in-app-browser"]);
    manifest["watch"] = json!({"source": "watch.contract", "component": "App"});
    app.manifest(&manifest);
    assert_eq!(refusals(&app, Some("android")), []);
    app.write("links.ios.contract", SHARED);
    app.write("links.macos.contract", SHARED);
    assert_eq!(refusals(&app, Some("android"))[0].0, UNUSED);
}

#[test]
fn a_package_of_another_platform_adds_nothing_to_the_plan() {
    let app = links();
    let web = [BUILD, &["--target", "web"]].concat();
    let path = app.0.join("app.plan");
    let build = || {
        app.run(&web, 0);
        std::fs::read(&path).unwrap()
    };
    let bytes = build();
    let plan = exact_plan::Plan::decode(&bytes).unwrap();
    assert!(plan.package_extensions().is_empty());
    // The saved plan passes without the sources of the other platform.
    let replay = || contract::admit_saved_web_plan(&plan, &bytes, &path, &app.0, None, &[]);
    replay().unwrap();
    app.manifest(&listed(&["@exact/in-app-browser", "@exact/clipboard"]));
    let errors = replay().unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].message.contains("@exact/clipboard"), "{errors:?}");
    app.manifest(&listed(&[]));
    replay().unwrap();
    assert_eq!(build(), bytes);
}

#[test]
fn a_check_observes_the_files_of_other_platforms() {
    let app = links();
    let entry = app.0.join("app.contract");
    let mut session = contract::CompileSession::new();
    let (built, paths) = session
        .observe_source_paths(|session| session.compile_path_ported_for_target(&entry, "web"));
    assert!(built.is_ok());
    assert!(paths.contains(&app.0.join("links.ios.contract")));
    app.write("links.ios.contract", SHARED);
    app.write("links.macos.contract", SHARED);
    let errors = session.compile_path_ported_for_target(&entry, "web");
    assert_eq!(errors.err().unwrap()[0].id, UNUSED);
}
