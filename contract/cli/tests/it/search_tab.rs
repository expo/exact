//! The search tab's words (LLP 1141.002 D1): `rel="search"` on a root tab. And what stands
//! between the pages and the tabs.

use crate::warnings::{tabs, warned};

#[test]
fn only_a_native_tab_bar_can_host_a_sidebar_or_accessory_on_ios() {
    use crate::vocab::{stdout, vocab};

    let help: serde_json::Value =
        serde_json::from_str(&stdout(&vocab(&["--json", "duo"]))).unwrap();
    let source = help["concept"]["contract"][0].as_str().unwrap();
    let lookup: serde_json::Value =
        serde_json::from_str(&stdout(&vocab(&["--json", "accessory"]))).unwrap();
    assert_eq!(lookup["concept"]["name"], "duo");
    let path = std::path::Path::new("app.contract");
    let (plan, map) = contract::compile_path_source_mapped(path, source).unwrap();
    contract::check_plan_target(&plan, "ios", Some(&map), path).unwrap();
    let notices = |source: &str, host| {
        let plan = contract::compile(source).unwrap();
        contract::unheeded_uses(&plan, host)
            .into_iter()
            .map(|(_, message)| message)
            .collect::<Vec<_>>()
    };
    assert!(notices(source, "ios").is_empty());
    let plain = source.replace("image \"symbol:list\"", "");
    let action = format!("{source}\n        button \"Undo\" press=undo\n");
    let third = format!(
        "{}\n        button role=\"tab\" press=pick(\"more\"):\n          text \"More\"\n",
        source.replace("  tab log", "  tab more \"/more\"\n  tab log")
    );
    let photo = third.replace(
        "text \"More\"",
        "image \"https://example.org/icon.png\"\n          text \"More\"",
    );
    assert!(notices(&photo, "ios").is_empty());
    for broken in [
        &plain,
        &third,
        &photo.replace("icon.png\"", "icon.png\" loading=\"only-if-cached\""),
        &action,
        &source.replace(
            "image \"symbol:list\"",
            "image \"symbol:list\" display=\"none\"",
        ),
        &source.replace("role=\"tablist\"", "role=\"tablist\" appearance=\"none\""),
        &source.replace(
            "role=\"tablist\"",
            "role=\"tablist\" aria-orientation=\"vertical\"",
        ),
    ] {
        let found = notices(broken, "ios");
        assert_eq!(found.len(), 2, "{found:?}");
        for word in ["sidebar-adaptable", "navigationTabAccessory"] {
            assert!(found
                .iter()
                .any(|s| s.contains(word) && s.contains("symbol:")));
        }
        assert!(notices(broken, "web").is_empty());
    }
    let drawn = plain
        .replace(" navigationTabAccessory=true", "")
        .replace(" toolbarPlacement=\"sidebar-adaptable\"", "");
    assert!(notices(&drawn, "ios").is_empty());
    let hidden = third.replace(
        "press=pick(\"more\")",
        "press=pick(\"more\") display=\"none\"",
    );
    assert!(notices(&hidden, "ios").is_empty());
    let conditional = action.replace(
        "        button \"Undo\" press=undo",
        "        if glasses > 0:\n          button \"Undo\" press=undo",
    );
    assert!(notices(&conditional, "ios").is_empty());
    let labeled = source
        .replace(
            "press=pick(\"log\")",
            "press=pick(\"log\") aria-label=\"Log\"",
        )
        .replace("text \"Log\"", "");
    assert!(notices(&labeled, "ios").is_empty());
    let (pages, tail) = source
        .split_once("      row navigationTabAccessory")
        .unwrap();
    let (accessory, tabs) = tail.split_once("      row role=\"tablist\"").unwrap();
    let in_page = format!(
        "{pages}                row navigationTabAccessory{}      row role=\"tablist\"{tabs}",
        accessory.replace("\n        ", "\n                  ")
    );
    let found = notices(&in_page, "ios");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("navigationTabAccessory"));
    let desktop = r#"component App:
  view:
    aside toolbarPlacement="sidebar":
      text "Account"
"#;
    assert!(notices(desktop, "ios").is_empty());

    let favorites = include_str!("../../../../apps/duo-lab/favorites.contract");
    assert!(notices(favorites, "ios").is_empty());
    let wrapped = source.replace(
        "      row role=\"tablist\"",
        "      column:\n        column toolbarPlacement=\"sidebar\":\n          header:\n            text \"Profile\"\n      row role=\"tablist\"",
    );
    assert_eq!(notices(&wrapped, "ios").len(), 1);
    let sibling = wrapped.replace(
        "      column:\n        column",
        "      if glasses > 0:\n        column",
    );
    assert!(notices(&sibling, "ios").is_empty());
    let detached = favorites.replace(" toolbarPlacement=\"sidebar-adaptable\"", "");
    let found = notices(&detached, "ios");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("sidebar-adaptable"));
}

/// LLP 1141.002 D1: a root tab that says `rel="search"` is the app's search
/// tab. Written last it compiles quietly; anywhere else, or a second one,
/// is named. `rel` off a tab, a link or a form, and `role="search"` on a
/// tab, are refused with their repair.
#[test]
fn a_search_tab_is_written_last_and_once() {
    const HOME: &str = "  button role=\"tab\" aria-controls=\"panel-home\" aria-selected=true";
    const MORE: &str = "  button role=\"tab\" aria-controls=\"panel-more\" aria-selected=false";
    let last = tabs(&format!(
        "{HOME}\n    text \"Home\"\n{MORE} rel=\"search\"\n    text \"Search\""
    ));
    assert_eq!(warned(&last), []);
    let first = tabs(&format!(
        "{HOME} rel=\"Search\"\n    text \"Home\"\n{MORE}\n    text \"More\""
    ));
    assert_eq!(warned(&first), [("lower-search-tab-last".to_string(), 13)]);
    let both = tabs(&format!(
        "{HOME} rel=\"search\"\n    text \"Home\"\n{MORE} rel=\"search\"\n    text \"More\""
    ));
    assert_eq!(
        warned(&both),
        [
            ("lower-search-tab-second".to_string(), 15),
            ("lower-search-tab-last".to_string(), 13)
        ]
    );
    // Other link types say nothing about search.
    let other = tabs(&format!(
        "{HOME} rel=\"help\"\n    text \"Home\"\n{MORE}\n    text \"More\""
    ));
    assert_eq!(warned(&other), []);
    let off_tab = tabs(&format!(
        "{HOME}\n    text \"Home\" rel=\"search\"\n{MORE}\n    text \"More\""
    ));
    let e = contract::compile(&off_tab)
        .expect_err("rel on a text")
        .to_string();
    assert!(
        e.contains("lower-attr-tag") && e.contains("`rel` belongs to `link` and `form`"),
        "{e}"
    );
    let role = tabs(&format!("  button role=\"search\" aria-controls=\"panel-home\"\n    text \"Home\"\n{MORE}\n    text \"More\""));
    let e = contract::compile(&role)
        .expect_err("role=search on a tab")
        .to_string();
    assert!(
        e.contains("keep `role=\"tab\"`; write `rel=\"search\"`"),
        "{e}"
    );
}

/// UIKit's tab bar covers a box between the pages and the tabs.
#[test]
fn a_row_between_the_pages_and_a_native_tab_bar_is_named() {
    let app = |bar: &str, row: &str| {
        let source = format!(
            r#"routes nav:
  tab home "/"
  tab more "/more"
style Floating:
  position="absolute"
component App:
  state offline = true
  action pick(name: string):
    nav = select(nav, name)
  view:
    main height="100%" navigationKey=`${{top(nav).id}}`:
      row padding=8:
        text "Above the pages"
      column flex=1 navigationKey=`${{top(nav).id}}`:
        text "Page"
      if offline:
        {row}
      row role="tablist"{bar}:
        button role="tab" press=pick("home"):
          image "symbol:home"
          text "Home"
        button role="tab" press=pick("more"):
          image "symbol:list"
          text "More"
"#
        );
        warned(&source)
    };
    let words = "row padding=8:\n          text \"No connection\"";
    let named = [("lower-row-above-tabs".to_string(), 17)];
    assert_eq!(app("", words), named);
    assert_eq!(
        warned(include_str!("../../../../apps/duo-lab/favorites.contract")),
        []
    );
    // A bar that the app draws itself covers nothing.
    assert_eq!(app(" appearance=\"none\"", words), []);
    for quiet in [
        "row padding=8 navigationTabAccessory=true:\n          text \"No connection\"",
        "row class=Floating:\n          text \"No connection\"",
        "column height=1",
        "column popover=\"auto\" role=\"menu\":\n          button \"Settings\" press=pick(\"more\")",
    ] {
        assert_eq!(app("", quiet), [], "{quiet}");
    }
}

/// Only iOS sets the search tab apart. Another platform takes a tab without the word.
#[test]
fn only_the_search_tab_of_an_ios_app_stands_apart() {
    let path = std::path::Path::new("app.contract");
    let app = |tab: &str| {
        format!(
            r#"type Page = {{ platform: string }}
routes nav:
  tab home "/"
  tab find "/find"
component App:
  resource page = exactPage() as shape Page
  action pick(name: string):
    nav = select(nav, name)
  view:
    main navigationKey=`${{top(nav).id}}`:
      row role="tablist":
        button role="tab" aria-selected=(nav.tab == "home") press=pick("home"):
          image "symbol:home"
          text "Home"
        {tab}
"#
        )
    };
    let plain = r#"button "Find" role="tab" rel="search" aria-selected=(nav.tab == "find") press=pick("find")"#;
    let separate = plain.replace("press", r#"tabPlacement="separate" press"#);
    for role in ["TAB", "fallback tab"] {
        let link = format!(
            r#"link role="{role}" href="/find" rel="search" tabPlacement="separate":
          image "symbol:search"
          text "Find""#
        );
        let plan = contract::compile(&app(&link)).unwrap();
        assert!(exact_core_link::plan_uses_native_tab_bar(&plan), "{role}");
        let button = separate.replace(r#"role="tab""#, &format!(r#"role="{role}""#));
        contract::compile(&app(&button)).unwrap();
    }
    let source = app(&separate);
    let (plan, map) = contract::compile_path_source_mapped(path, &source).unwrap();
    for &host in contract::MODULE_TARGETS {
        let saved = contract::check_plan_target(&plan, host, None, path);
        if host == "ios" {
            contract::check_plan_target(&plan, host, Some(&map), path).unwrap();
            saved.unwrap();
            continue;
        }
        let built = contract::check_plan_target(&plan, host, Some(&map), path).unwrap_err();
        let refusal = built.iter().find(|e| e.message.contains("tabPlacement"));
        let refusal = refusal.unwrap_or_else(|| panic!("{host}: {built:?}"));
        assert_eq!(refusal.span.line, 15);
        assert_eq!(saved.unwrap_err()[0].message, refusal.message);
    }
    let arms = app(&format!(
        "if page.platform == \"ios\":\n          {separate}\n        else:\n          {plain}"
    ));
    let mut session = contract::CompileSession::new();
    session.set_contract_overlay(path, arms);
    for host in ["ios", "android", "macos"] {
        let admitted = session.check_target(path, Some(host), &mut Default::default());
        assert!(admitted.is_ok(), "{host}: {:?}", admitted.err());
    }
    for (bad, reason) in [
        (separate.replace(r#" rel="search""#, ""), "search tab"),
        (separate.replace("search", "help"), "search tab"),
        (
            separate.replace(r#""separate""#, r#""apart""#),
            r#"takes "separate""#,
        ),
        (
            separate.replace(r#""separate""#, r#"(nav.tab == "home" ? "separate" : "")"#),
            "literal",
        ),
    ] {
        let error = contract::compile(&app(&bad)).unwrap_err().to_string();
        assert!(error.contains(reason), "{error}");
    }
}
