#[test]
fn the_widget_bundle_of_one_platform_leaves_the_widgets_to_the_others() {
    let app = tempfile::TempDir::new().unwrap();
    let write = |name: &str, text: &str| std::fs::write(app.path().join(name), text).unwrap();
    let run = |host: &str| crate::run(&["check".into(), host.into()], app.path()).findings;
    let manifest = |host: &str, component: &str| {
        let text = r#"{"app": {"id": "org.example.gym", "name": "Gym"},
            "host": {"HOST": {"minimumOS": "17.0", "widgetBundle": "Widgets"}},
            "widgets": [{"kind": "next", "component": "Next", "props": "NextProps", "refresh": "next",
                "families": ["systemSmall"], "preview": {"set": "Set 1"}}]}"#;
        write(
            "app.json",
            &text.replace("HOST", host).replace("Next\"", component),
        );
    };
    std::fs::create_dir(app.path().join("Widgets")).unwrap();
    write("Widgets/Bundle.swift", "");
    write(
        "app.contract",
        r#"type NextProps = { set: string }
type Entry = { date: number, props: NextProps }
component Gym:
  state set = "Set 1"
  derive next = [Entry(date=0, props=NextProps(set=set))]
  view:
    text set
component Next:
  props:
    set: string
  view:
    text set
component Film:
  props:
    set: string
  view:
    video "assets/a.mp4"
"#,
    );
    manifest("ios", "Next\"");
    for host in ["ios", "macos", "android"] {
        let findings = run(host);
        assert!(findings.is_empty(), "{host}: {findings:?}");
    }
    // A host with its own bundle draws no entry, so only the others refuse one.
    for (own, others) in [("ios", ["macos", "android"]), ("macos", ["ios", "android"])] {
        manifest(own, "Film\"");
        let findings = run(own);
        assert!(findings.is_empty(), "{own}: {findings:?}");
        for host in others {
            let findings = run(host);
            assert!(
                findings.iter().any(|f| f.message.contains("`video`")),
                "{own}, {host}: {findings:?}"
            );
        }
    }
}

#[test]
fn an_own_bundle_is_why_an_iphone_app_cannot_read_its_placed_widgets() {
    let app = tempfile::TempDir::new().unwrap();
    let write = |name: &str, text: &str| std::fs::write(app.path().join(name), text).unwrap();
    std::fs::create_dir(app.path().join("Widgets")).unwrap();
    write("Widgets/Bundle.swift", "");
    write(
        "app.json",
        r#"{"app": {"id": "org.example.gym", "name": "Gym"},
            "host": {"ios": {"minimumOS": "17.0", "widgetBundle": "Widgets"}}}"#,
    );
    write(
        "app.contract",
        r#"type Placed = { readAt: number? }
component Gym:
  resource placed = placedWidgets(kind="next") as shape Placed
  view:
    text "Gym"
"#,
    );
    let findings = crate::run(&["check".into(), "ios".into()], app.path()).findings;
    let said = |f: &super::Diagnostic| f.message.contains("or a widgetBundle");
    assert!(findings.iter().any(said), "{findings:?}");
}
