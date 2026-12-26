use super::*;

#[test]
fn each_entry_becomes_a_widget_of_the_bundle() {
    let row = |kind: String| {
        json!({"kind": kind, "component": "Card", "props": "Props", "refresh": "card",
            "families": ["systemSmall", "accessoryRectangular"], "preview": {}})
    };
    let mut rows: Vec<_> = (1..12).map(|i| row(format!("card-{i}"))).collect();
    rows[0]["title"] = r#"Say "hi" \(now)"#.into();
    let manifest = contract::Manifest {
        json: json!({"widgets": rows}),
        ..Default::default()
    };
    let widgets = manifest.widgets().unwrap();
    let swift = bundle(&widgets.iter().collect::<Vec<_>>());
    for part in [
        r#"StaticConfiguration(kind: "card-1", provider: WidgetProvider(kind: "card-1"))"#,
        r#".declared("Say \"hi\" \\(now)", "Card 1", [.systemSmall, .accessoryRectangular])"#,
        r#".declared("Card 11", "Card 11", "#,
        "private struct Group1: WidgetBundle {\n  var body: some Widget {\n    Widget10()\n  }\n}\n",
        "@main struct ExactWidgets: WidgetBundle {\n  var body: some Widget {\n    Group0().body\n    Group1().body\n  }\n}\n",
    ] {
        assert!(swift.contains(part), "{part}\n{swift}");
    }
}
