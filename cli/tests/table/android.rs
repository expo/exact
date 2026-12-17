use super::{finding, run};

#[test]
fn android_open_url_admits_only_the_standalone_call_without_a_reply() {
    let check = |args: &str, manifest: &[u8]| {
        let source = format!(
            "component App:\n  action go:\n    openURL({args})\n  view:\n    button id=\"status\" press=go:\n      text \"Settings\"\n"
        );
        run(
            "exact check android",
            &[("app.contract", source.as_bytes()), ("app.json", manifest)],
        )
        .0
    };
    let app = br#"{"app":{"id":"org.exact.settings","name":"Settings"}}"#;
    let open = check("\"app-settings:\"", app);
    assert_eq!(open.verdict, super::Verdict::Pass, "{:?}", open.findings);
    let reply = check("\"https://example.com\", \"status\"", app);
    assert!(
        finding(&reply, "command.openURL.reply")
            .and_then(|d| d.expected.as_deref())
            .is_some_and(|hint| hint.contains("Call openURL(url)")),
        "{:?}",
        reply.findings
    );
    let world = check(
        "\"app-settings:\"",
        br#"{"app":{"id":"org.exact.game","name":"Game"},"worlds":{"world":"game"}}"#,
    );
    assert!(
        finding(&world, "command.openURL").is_some(),
        "{:?}",
        world.findings
    );
}
