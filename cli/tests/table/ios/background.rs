use super::{run, Files};

const FEEDS: Files = &[
    (
        "app.json",
        include_bytes!("../../../../modules/packages/background/tests/feeds/app.json"),
    ),
    (
        "app.contract",
        include_bytes!("../../../../modules/packages/background/tests/feeds/app.contract"),
    ),
    (
        "app.ts",
        include_bytes!("../../../../modules/packages/background/tests/feeds/app.ts"),
    ),
    (
        "modules/feeds/module.contract",
        include_bytes!(
            "../../../../modules/packages/background/tests/feeds/modules/feeds/module.contract"
        ),
    ),
    (
        "modules/feeds/ios/Feeds.swift",
        include_bytes!(
            "../../../../modules/packages/background/tests/feeds/modules/feeds/ios/Feeds.swift"
        ),
    ),
];

#[test]
fn only_ios_answers_the_calls_that_schedule_a_task() {
    let (out, _) = run("exact check ios", FEEDS);
    assert_eq!(out.exit_code, 0, "{:?}", out.findings);
    for host in ["android", "macos", "linux", "windows"] {
        let (out, _) = run(&format!("exact check {host}"), FEEDS);
        for call in ["registerSync", "unregisterSync"] {
            let named = format!("`{call}` from `@exact/background` is not available on `{host}`");
            let refused = out.findings.iter().any(|f| f.message.contains(&named));
            assert!(refused, "{host}: {:?}", out.findings);
        }
        let permission = (out.findings.iter()).any(|f| f.message.contains("android.permission"));
        assert!(!permission, "{host}: {:?}", out.findings);
    }
}

#[test]
fn a_scheduled_task_is_declared_in_the_manifest() {
    let manifest = std::str::from_utf8(FEEDS[0].1).unwrap();
    let source = std::str::from_utf8(FEEDS[1].1).unwrap();
    let mut calls = Vec::new();
    for (index, line) in source.lines().enumerate() {
        if line.contains("taskId=") {
            calls.push(index + 1);
        }
    }
    assert_eq!(calls.len(), 2);
    for (from, to) in [
        (r#""id": "feeds""#, r#""id": "news""#),
        // The app's own module runs this kind.
        (r#""kind": "refresh""#, r#""kind": "module""#),
    ] {
        let other = manifest.replacen(from, to, 1);
        assert_ne!(other, manifest, "{from}");
        let files = [&[("app.json", other.as_bytes())][..], &FEEDS[1..]].concat();
        let (out, _) = run("exact check ios", &files);
        let undeclared = (out.findings.iter())
            .filter(|f| f.message.contains("Declare `feeds` in `background_tasks`"));
        let lines: Vec<_> = undeclared.map(|f| f.range.as_ref().unwrap().line).collect();
        assert_eq!(lines, calls, "{:?}", out.findings);
    }

    // An app without a scheduled task links no scheduler, whichever call it makes.
    let mut other: serde_json::Value = serde_json::from_str(manifest).unwrap();
    other.as_object_mut().unwrap().remove("background_tasks");
    let page = r#"use queryAvailability, BackgroundAvailability from "@exact/background"

component App:
  mutation can as shape BackgroundAvailability
  action ask:
    send can = queryAvailability()
  view:
    button press=ask:
      text "Ask"
"#;
    let files = [
        ("app.json", other.to_string()),
        ("app.contract", page.into()),
    ];
    let files = files
        .each_ref()
        .map(|(name, text)| (*name, text.as_bytes()));
    let (out, _) = run("exact check ios", &files);
    let declare = |f: &exact_diag::Diagnostic| f.message.contains("Declare `refresh` in");
    assert!(out.findings.iter().any(declare), "{:?}", out.findings);
}
