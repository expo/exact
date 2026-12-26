//! A check that names a host says a warning of one host only for that host. A check that names
//! none says it for the hosts under `host` in `app.json`.

const APP: &str = r#"component App:
  state remember = false
  state screen = "one"
  action check(checked: bool):
    remember = checked
  action back:
    screen = "one"
  view:
    column navigationKey="root" navigationBack="close":
      column navigationKey=screen:
        header:
          text "Settings" role="heading"
          text "Account" role="heading"
        input type="checkbox" switch accent-color="-exact-system-green" checked=remember change=check aria-label="Remember"
        image "symbol:sf/bird" alt="Bird"
        text "Note" text-wrap="balance"
        button "Back" id="close" press=back
"#;

/// The same app with an arm for one host, which a check compiles for no host first.
fn compared() -> String {
    let page = "type Page = { platform: string }\ncomponent App:\n  resource page = exactPage() as shape Page\n";
    APP.replace("component App:\n", page).replace(
        "        text \"Note\"",
        "        if page.platform == \"web\":\n          text \"Web\"\n        text \"Note\"",
    )
}

/// The warnings of a check, without the advice that is the same for each host.
fn said(source: &str, ships: &str, host: Option<&str>) -> Vec<String> {
    let name = format!("exact-named-host-{}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.contract");
    let manifest =
        format!(r#"{{"app":{{"id":"org.example.hosts","name":"Hosts"}},"host":{{{ships}}}}}"#);
    std::fs::write(dir.join("app.json"), manifest).unwrap();
    std::fs::write(&path, source).unwrap();
    let mut session = contract::CompileSession::new();
    let mut report = session.check_path_source_for_target(&path, source, host);
    assert!(report.ok, "{:?}", report.diagnostics);
    if host.is_some() {
        let admitted = session.check_target(&path, host, &mut Default::default());
        assert!(admitted.is_ok(), "{:?}", admitted.err());
    }
    session.add_target_warnings(&path, &mut report);
    std::fs::remove_dir_all(dir).unwrap();
    let mut ids: Vec<_> = report.diagnostics.into_iter().map(|d| d.error.id).collect();
    ids.sort();
    ids
}

#[test]
fn a_warning_of_one_host_is_said_for_that_host() {
    let all = r#""ios":{},"macos":{},"web":{},"android":{}"#;
    let (ios, symbol) = (
        ["lower-back-twice", "lower-header-no-bar"],
        "lower-symbol-platform",
    );
    for source in [APP.to_owned(), compared()] {
        let declared = said(&source, all, None);
        assert_eq!(
            declared,
            ["forma-unreachable", ios[0], ios[1], symbol].map(String::from)
        );
        assert_eq!(said(&source, all, Some("ios")), ios);
        assert_eq!(said(&source, all, Some("macos")), ["forma-unreachable"]);
        assert_eq!(said(&source, all, Some("web")), [symbol]);
        assert_eq!(said(&source, all, Some("android")), [symbol]);
        assert_eq!(said(&source, r#""macos":{}"#, None), ["forma-unreachable"]);
        assert_eq!(said(&source, r#""web":{}"#, None), [symbol]);
    }
}
