//! `origin serving` names the server of the web page, and no other host has one.
use super::*;

const NATIVE: [&str; 6] = ["ios", "macos", "android", "linux", "windows", "tvos"];

/// An app whose only request is `ask`, with the address of the source on line 3.
fn app(address: &str, declarations: &str, view: &str) -> String {
    format!(
        r#"type Page = {{ platform: string }}
source ask() -> string:
  {address}
component App:
  resource page = exactPage() as shape Page
  derive web = page.platform == "web"
  state open = true
  provide:
    page = page
{declarations}
  view:
    column:
      text "Items"
{view}
component Child:
  inject:
    page: Page
  resource value = ask() when page.platform == "web" as shape string else empty()
  view:
    text value
component Plain:
  resource value = ask() as shape string else empty()
  view:
    text value
"#
    )
}

const PATH: &str = "origin serving\n  url \"/items\"";
const RESOURCE: &str = "  resource value = ask() as shape string else empty()";
const SEND: &str = "  mutation sent as shape string\n  action go:\n    send sent = ask()";
const BUTTON: &str = "      button \"Go\" press=go";

fn build(app: &App, source: &str, target: &str) -> std::process::Output {
    app.write("app.contract", source);
    app.run(&[PLAIN, &["--target", target]].concat())
}

#[test]
fn a_native_request_needs_an_absolute_address() {
    let dir = App::new("request-address");
    let full = "url \"https://example.test/items\"";
    let gated = RESOURCE.replace("ask()", "ask() when open || web");
    for (name, declarations, view) in [
        ("resource", RESOURCE, "      text value"),
        ("live gate", gated.as_str(), "      text value"),
        ("mutation", SEND, BUTTON),
        ("component", "", "      Plain()"),
        ("branch", "", "      if open || web:\n        Plain()"),
    ] {
        for target in NATIVE {
            let run = build(&dir, &app(full, declarations, view), target);
            assert!(run.status.success(), "{name} {target}: {run:?}");
            let errors = diagnostics(&build(&dir, &app(PATH, declarations, view), target), 1);
            assert_eq!(
                errors[0]["id"], "source-line",
                "{name} {target}: {errors:?}"
            );
            assert_eq!(errors[0]["line"], 3, "{name} {target}");
            let message = errors[0]["message"].as_str().unwrap();
            assert!(message.contains("write an absolute `url`"), "{message}");
        }
        let web = build(&dir, &app(PATH, declarations, view), "web");
        assert!(web.status.success(), "{name}: {web:?}");
    }
}

#[test]
fn a_request_that_only_the_web_makes_keeps_its_path() {
    let dir = App::new("request-web-arm");
    let gated = RESOURCE.replace("ask()", "ask() when web && open");
    let inside = SEND.replace("    send", "    if web:\n      send");
    for (name, declarations, view) in [
        ("unused", "", ""),
        ("gate", gated.as_str(), "      text value"),
        ("injected gate", "", "      Child()"),
        ("action", inside.as_str(), BUTTON),
        (
            "button",
            SEND,
            "      if web:\n        button \"Go\" press=go",
        ),
        ("component", "", "      if web:\n        Plain()"),
    ] {
        for target in NATIVE.into_iter().chain(["web"]) {
            let run = build(&dir, &app(PATH, declarations, view), target);
            assert!(run.status.success(), "{name} {target}: {run:?}");
        }
    }
}

#[test]
fn a_routed_screen_needs_an_absolute_address() {
    let dir = App::new("request-route");
    let routed = |route: &str| {
        let routes = format!("routes nav:\n  home \"/\"\n  items \"/items\" {route}\n");
        let view = "      if top(nav).name == \"items\":\n        text \"Open\"";
        format!("{routes}{}", app(PATH, "", view))
    };
    for target in NATIVE {
        let errors = diagnostics(&build(&dir, &routed("Plain"), target), 1);
        assert_eq!(errors[0]["id"], "source-line", "{target}: {errors:?}");
        assert_eq!(errors[0]["line"], 6);
    }
}

/// The program compares no platform, so a native build compiles it once.
#[test]
fn an_error_of_every_host_comes_before_the_missing_address() {
    let dir = App::new("request-other-error");
    let source = |origin: &str, text: &str| {
        format!(
            r#"source ask() -> string:
  origin {origin}
  url "/items"
component App:
  resource value = ask() as shape string else empty()
  view:
    text {text}
"#
        )
    };
    for (origin, text, message) in [
        ("custom", "value", "Use `origin serving`"),
        ("serving", "missing", "unknown name `missing`"),
        ("serving", "value", "`ask` has no address on `ios`"),
    ] {
        let errors = diagnostics(&build(&dir, &source(origin, text), "ios"), 1);
        let shown = errors[0]["message"].as_str().unwrap();
        assert!(shown.starts_with(message), "{shown}");
    }
}

/// A route names a scroller of the web's arm, so a native build takes the whole program. The
/// request of that arm still never runs there.
#[test]
fn a_build_that_keeps_every_arm_still_judges_its_own_requests() {
    let dir = App::new("request-whole-program");
    let source = r#"routes nav:
  home "/"
type Page = { platform: string }
source ask() -> string:
  origin serving
  url "/items"
component App:
  resource page = exactPage() as shape Page
  mutation sent as shape string
  action go:
    send sent = ask()
  view:
    main navigationKey=`${top(nav).id}`:
      for e in stack(nav) key=e.id:
        column navigationKey=`${e.id}` navigationScroll="feed":
          if page.platform == "web":
            list id="feed" height=80:
              button "Go" press=go
"#;
    for target in ["ios", "android", "web"] {
        let run = build(&dir, source, target);
        assert!(run.status.success(), "{target}: {run:?}");
    }
}

/// A collection asks its source on every host that opens it.
#[test]
fn a_served_collection_needs_an_absolute_address() {
    let dir = App::new("request-collection");
    let source = r#"type Item = { id: number, title: string }
source items() -> Item[]:
  origin serving
  url "/items"
collection shown: Item key id from items():
  order (id)
component App:
  view:
    list virtualized=true height=80 estimated-item-height=20:
      for item in shown:
        text item.title
"#;
    let compile = |source: &str| {
        let entry = dir.write("app.contract", source);
        contract::compile_path_ported_for_target(&entry, "macos").map(drop)
    };
    let errors = compile(source).unwrap_err();
    assert_eq!(errors[0].id, "source-line", "{errors:?}");
    assert_eq!(errors[0].span.line, 3);
    let full = source.replace("  origin serving\n", "");
    compile(&full.replace("\"/items", "\"https://example.test/items")).unwrap();
}
