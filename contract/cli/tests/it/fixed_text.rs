//! `lower-fixed-text`: one warning for an app whose text sizes are mostly plain numbers.

/// The place and message of each warning for an app with these text sizes.
fn warned(sizes: &[&str], host: Option<&str>) -> Vec<(u32, String)> {
    let mut source = String::from("component App:\n  view:\n    column:\n");
    source.extend(
        sizes
            .iter()
            .map(|size| format!("      text \"Row\" font-size={size}\n")),
    );
    let path = std::path::Path::new("app.contract");
    let report = contract::CompileSession::new().check_path_source_for_target(path, &source, host);
    assert!(report.ok, "{:?}", report.diagnostics);
    let found = report.diagnostics.into_iter().map(|d| d.error);
    found
        .filter(|e| e.id == "lower-fixed-text")
        .map(|e| (e.span.line, e.message))
        .collect()
}

#[test]
fn an_app_of_plain_text_sizes_is_named_once() {
    let mut sizes = vec!["13"; 12];
    sizes.push("\"1rem\"");
    for host in [None, Some("web"), Some("ios"), Some("android")] {
        let [(4, message)] = &warned(&sizes, host)[..] else {
            panic!("{host:?} needs one warning, at the first size");
        };
        assert!(
            message.starts_with("12 of this app's 13 text sizes"),
            "{message}"
        );
        assert!(
            message.contains("`font-size=\"max(13px, 0.8125rem)\"`"),
            "{message}"
        );
    }
    // Each branch of a choice is a size.
    assert_eq!(warned(&["(1 < 2 ? 13 : 16)"; 5], None).len(), 1);
}

#[test]
fn an_app_that_chose_its_text_sizes_is_quiet() {
    for chosen in ["\"max(13px, 0.8125rem)\"", "\"1rem\"", "\"13px\""] {
        assert_eq!(warned(&[chosen; 12], None), []);
        let half: Vec<_> = [["13"; 10], [chosen; 10]].concat();
        assert_eq!(warned(&half, None), []);
    }
    assert_eq!(warned(&["13"; 9], None), [], "a few badges");
    assert_eq!(
        warned(&["13"; 12], Some("macos")),
        [],
        "text keeps one size there"
    );
}
