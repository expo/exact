use exact_macos::build::{emit_links, select_for_plan};
use exact_macos::MacosAppConfig;

/// A reminder's tap is compiled into an app that keeps its window and into one that does not.
#[test]
fn macos_reminder_tap_reads_only_what_every_app_declares() {
    let tap = include_str!("../../../../modules/packages/notifications/swift/MacReminderTap.swift");
    let reads: Vec<&str> = tap
        .split("keptWindow.")
        .skip(1)
        .map(|rest| rest.split(|c: char| !c.is_alphanumeric()).next().unwrap())
        .collect();
    assert!(!reads.is_empty());
    let plan = contract::compile("component App:\n  view:\n    text \"Tea\"\n").unwrap();
    for keeps in [true, false] {
        let config = format!(r#"{{"host":{{"macos":{{"window":{{"keepRunning":{keeps}}}}}}}}}"#);
        let config = MacosAppConfig::parse_json(&config, "tea").unwrap();
        let selected = select_for_plan(&plan, &config, true);
        assert_eq!(selected.keep_running, keeps);
        let (_, swift) = emit_links(&selected);
        let (_, kept) = swift.split_once("struct MacKeptWindow {").unwrap();
        let (kept, _) = kept.split_once("\n}\n").unwrap();
        for name in &reads {
            assert!(
                kept.contains(&format!("var {name}: ")),
                "keepRunning {keeps} declares no `{name}`"
            );
        }
    }
}

#[test]
fn beforeunload_requires_a_permanent_root_in_one_standalone_window() {
    use exact_macos::admit::admit_plan;
    use std::path::Path;
    let source = include_str!("../mail/unload.contract");
    let plan = contract::compile(source).unwrap();
    admit_plan(&plan, Path::new("."), false).unwrap();
    let config = MacosAppConfig::defaults_for("review");
    for release in [false, true] {
        let (_, swift) = emit_links(&select_for_plan(&plan, &config, release));
        assert!(swift.contains("class MacUnloadReview"));
    }
    let nested = source.replace(
        "column beforeunload=before:",
        "column:\n      row beforeunload=before:\n        text \"Nested\"",
    );
    let errors =
        admit_plan(&contract::compile(&nested).unwrap(), Path::new("."), false).unwrap_err();
    assert!(format!("{errors:?}").contains("permanent root"));
}
