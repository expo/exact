use super::*;

const SOURCE: &str = "type Card = { title: string }
type Entry = { date: number, props: Card }
component App
  state title = \"Oslo\"
  derive next = [Entry(date=0, props=Card(title=title))]
  view
    text title
component Next
  props
    title: string
  view
    text title
";

fn app(widgets: &str) -> (tempfile::TempDir, Plan) {
    let app = tempfile::tempdir().unwrap();
    fs::write(app.path().join("app.contract"), SOURCE).unwrap();
    let manifest =
        format!(r#"{{"app": {{"id": "org.example.trains", "name": "Trains"}}{widgets}}}"#);
    fs::write(app.path().join("app.json"), manifest).unwrap();
    (app, contract::compile(SOURCE).unwrap())
}

fn widget(kind: &str, families: &str) -> String {
    format!(
        r#"{{"kind": "{kind}", "title": "Bob's \"<{kind}>\"", "component": "Next", "props": "Card", "refresh": "next", "families": [{families}], "preview": {{"title": "Preview"}}}}"#
    )
}

/// The names of the staged files, and the text of those that are text.
fn staged(widgets: &[String]) -> std::collections::BTreeMap<String, String> {
    let (app, plan) = app(&format!(r#", "widgets": [{}]"#, widgets.join(",")));
    let out = app.path().join("out");
    let count = stage_widgets(app.path(), &plan, &out).unwrap().widgets;
    assert_eq!(
        count,
        widgets.iter().filter(|w| w.contains("system")).count()
    );
    let mut found = std::collections::BTreeMap::new();
    let mut folders = vec![out.clone()];
    while let Some(folder) = folders.pop() {
        for file in fs::read_dir(folder).into_iter().flatten() {
            let path = file.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path
                .strip_prefix(&out)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
            if name.ends_with(".xml") && name != "receivers.xml" {
                roxmltree::Document::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
            }
            found.insert(name, text);
        }
    }
    found
}

#[test]
fn each_entry_has_a_receiver_and_a_provider_that_follow_its_kind() {
    let [a, b] = [
        widget("a", r#""systemSmall", "systemLarge""#),
        widget("b-1", r#""systemMedium""#),
    ];
    let files = staged(&[a.clone(), b.clone()]);
    let swapped = staged(&[b, a]);
    for files in [&files, &swapped] {
        let receivers = &files["receivers.xml"];
        assert_eq!(receivers.matches("<receiver ").count(), 2);
        for (slug, kind) in [("61", "a"), ("622d31", "b-1")] {
            assert!(receivers.contains(&format!("exact.android.ExactWidget_{slug}\"")));
            let class = format!("class ExactWidget_{slug} : ExactWidget(\"{kind}\", \"{slug}\")");
            assert!(files["Declared.kt"].contains(&class));
            assert!(files.contains_key(&format!("assets/widgets/{slug}.plan")));
        }
        assert!(files["Declared.kt"]
            .contains(r#"Triple("exact.android.ExactWidget_61", "a", "next"),"#));
    }
    let small = &files["res/xml/exact_widget_61.xml"];
    assert!(small.contains(r#"android:targetCellWidth="2" android:targetCellHeight="2""#));
    assert!(small.contains(r#"android:widgetCategory="home_screen""#));
    let medium = &files["res/xml-v36/exact_widget_622d31.xml"];
    assert!(medium.contains(r#"android:targetCellWidth="4" android:targetCellHeight="2""#));
    assert!(medium.contains(r#"android:widgetCategory="home_screen|not_keyguard""#));
    let title = r#"<string name="exact_widget_61_title">Bob\'s \&quot;&lt;a>\&quot;</string>"#;
    assert!(files["res/values/exact_widgets.xml"].contains(title));
}

#[test]
fn an_app_without_a_home_screen_widget_stages_nothing() {
    assert!(staged(&[widget("a", r#""accessoryRectangular""#)]).is_empty());
    let (app, plan) = app("");
    let out = app.path().join("out");
    let staged = stage_widgets(app.path(), &plan, &out).unwrap();
    assert_eq!(staged, Staged::default());
    assert!(!out.exists());
}

/// The app has only a text, so the painters come from the widget alone.
#[test]
fn a_widget_selects_the_painters_that_it_needs() {
    let painters = |view: &str| {
        let (app, plan) = app(&format!(
            r#", "widgets": [{}]"#,
            widget("a", r#""systemSmall""#)
        ));
        let at = SOURCE.rfind("    text title").unwrap();
        let source = format!("{}    {view}\n", &SOURCE[..at]);
        fs::write(app.path().join("app.contract"), source).unwrap();
        let staged = stage_widgets(app.path(), &plan, &app.path().join("out")).unwrap();
        staged.painters
    };
    for (view, needed) in [
        ("text title", &[][..]),
        ("view border=\"1px solid red\"", &[]),
        ("view border=\"1px dashed red\"", &["has_border_patterns"]),
        (
            "view background-image=\"linear-gradient(red, blue)\"",
            &["has_gradients"],
        ),
        (
            "view background-image=\"radial-gradient(red, blue)\"",
            &["has_gradients", "has_background_layers"],
        ),
        ("progress value=1 max=2", &["has_progress"]),
        (
            "image \"symbol:sf/train\" width=20 height=20",
            &["has_symbols"],
        ),
    ] {
        assert_eq!(painters(view), needed, "{view}");
    }
}

/// A build that leaves the widgets out warns only an app that has one.
#[test]
fn only_an_entry_for_a_home_screen_counts_as_a_widget() {
    let small = widget("a", r#""systemSmall""#);
    let lock = widget("a", r#""accessoryRectangular""#).replace("Preview", "systemSmall");
    for (widgets, has) in [(&*small, true), (&lock, false), ("", false)] {
        let (app, _) = app(&format!(r#", "widgets": [{widgets}]"#));
        assert_eq!(has_widgets(app.path()), Ok(has), "{widgets}");
    }
}

#[test]
fn a_kotlin_literal_keeps_its_dollar_and_its_nul() {
    assert_eq!(literal("a$b\0c"), r#""a\$b\u0000c""#);
}

/// `WidgetPaintTest.kt` draws with these layouts. `EXACT_UPDATE=1` writes them again.
#[test]
fn the_pixel_comparison_has_the_layouts_of_the_build() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../hybrid/tests/material/widget/res/layout");
    for (name, xml) in layouts() {
        let file = folder.join(format!("exact_widget{name}.xml"));
        // The clocks differ in their faces alone.
        if name.starts_with("_clock") && name != "_clock_sans_serif_400" {
            continue;
        }
        if std::env::var_os("EXACT_UPDATE").is_some() {
            fs::write(&file, &xml).unwrap();
        }
        assert_eq!(fs::read_to_string(&file).unwrap_or_default(), xml, "{name}");
    }
}
