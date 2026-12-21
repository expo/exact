use super::diagnostics::App as TempApp;

#[test]
fn seeded_external_exact_respects_closed_pages_and_local_routes() {
    let app = TempApp::new("exact-siblings");
    let source = r#"routes nav:
  lookup "/de/whois-lookup" render=build
  domain "/domain-extensions/:tld" render=build pages=["com"]
  empty "/empty/:id" render=build pages=[]
  item "/items/:id" render=request
  redirect "/old/:id" -> item
  notfound render=build
component App:
  view:
    link href="/de?from=app#top":
      text "Language"
"#;
    let path = app.write("app.contract", source);
    let check = |extra: &str| {
        app.write(
            "app.json",
            &serde_json::json!({
                "app":{"id":"dev.exact.search","name":"Search"},
                "web_routes":{"external_paths":["/docs"],"external_exact":["/", "/de", extra]}
            })
            .to_string(),
        );
        let report = contract::check_path(&path);
        let build = contract::compile_path_mapped_with_omissions(&path, false).map(drop);
        if report.ok {
            build.unwrap();
            return None;
        }
        let message = &report.diagnostics[0].error.message;
        assert!(message.contains("external_exact"), "{extra}: {message}");
        assert!(message.ends_with(&build.unwrap_err()[0].message), "{extra}");
        Some(message.clone())
    };
    for allowed in ["/domain-extensions/statistics", "/empty/id", "/de/other"] {
        assert_eq!(check(allowed), None);
    }
    for bad in [
        "//host",
        "rel",
        "/de/",
        "/d%65",
        "/a\\b",
        "/a b",
        "/a\t",
        "/a\x7f",
        "/a/.",
        "/../a",
        "/a?q",
        "/a#b",
        "/assets/x",
        "/docs/x",
        "/de",
    ] {
        assert!(check(bad).is_some(), "{bad}");
    }
    let overlaps = |entry: &str, pattern: &str| {
        let message = check(entry).expect(entry);
        assert!(
            message.contains(entry) && message.contains(pattern),
            "{message}"
        );
    };
    for (entry, pattern) in [
        ("/de/whois-lookup", "/de/whois-lookup"),
        ("/domain-extensions/com", "/domain-extensions/:tld"),
        ("/items/x", "/items/:id"),
        ("/old/x", "/old/:id"),
    ] {
        overlaps(entry, pattern);
    }
    app.write(
        "app.contract",
        &source.replace(
            "redirect \"/old/:id\" -> item",
            "redirect \"/old\" -> lookup",
        ),
    );
    overlaps("/old", "/old");
    app.write("app.contract", &source.replace("/old/:id", "/%6Fld/:id"));
    overlaps("/old/x", "/%6Fld/:id");
    app.write(
        "app.contract",
        &source.replace("render=build pages=[\"com\"]", "render=request"),
    );
    overlaps("/domain-extensions/statistics", "/domain-extensions/:tld");
    app.write("app.contract", &source.replace("/de/whois-lookup", "/"));
    assert!(check("/other").unwrap().contains("matches /"));
    app.write(
        "app.contract",
        "component App:\n  view:\n    text \"Root\"\n",
    );
    assert!(check("/other").unwrap().contains("serves /"));
}
