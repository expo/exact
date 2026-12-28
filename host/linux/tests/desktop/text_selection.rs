//! What is selected in the paragraphs of a window: how the app hears it, and how it clears it.
use super::*;
use exact_linux_api::{describe, encode, Provider};

#[cfg(feature = "commands")]
const READER: &str = r#"component Reader:
  state heard = "nothing yet"
  action remember(e: Selection):
    heard = `${e.text}|${e.start}-${e.end}|${e.rects.length}`
  action clear:
    removeAllRanges()
  view:
    column width=300 height=200:
      text "Say 😀 to the reader." user-select="text" selectionchange=remember testId="body"
      text "Another paragraph." user-select="text" selectionchange=remember
      text "A quiet paragraph." user-select="text"
      button "Clear" press=clear testId="clear"
      text heard testId="heard"
"#;

#[test]
fn seeded_a_selection_requires_a_presenter_that_reports_it() {
    let root = tempfile::tempdir().unwrap();
    let app = |action: &str, attributes: &str| {
        let source = format!(
            "component App:\n  state held = \"\"\n  action act:\n    {action}\n  view:\n    column:\n      button \"Act\" press=act\n      text \"Words\" user-select=\"text\" {attributes}\n"
        );
        let plan = contract::compile(&source).unwrap();
        let app = describe(root.path(), &plan, false).unwrap();
        let bytes = encode(&app, &plan).unwrap();
        let marked = bytes.windows(10).any(|w| w == b"-selection");
        (app.provider(&plan), marked)
    };
    let set = "held = \"yes\"";
    assert_eq!(app(set, ""), (Provider::Plain, false));
    let commands = (Provider::Commands, true);
    assert_eq!(app(set, "selectionchange=act"), commands);
    assert_eq!(app("removeAllRanges()", ""), commands);
}

#[cfg(feature = "commands")]
#[test]
fn seeded_a_paragraph_reports_its_selection_and_an_action_clears_it() {
    let plan = contract::compile(READER).unwrap();
    let policy = commands::Policy::read(&plan);
    let mut links = exact_core_link::dynamic_window(exact_core_plan::StyleColumn::Neutral, true);
    links.native = Some(&exact_core_plan::native_tables::NativeTables::GTK);
    let host: Host = Host::boot_product(plan, "/", (), (), (320, 200), links).unwrap();
    let [body, clear] = ["body", "clear"].map(|id| target(&host, id));
    let replaced = Target {
        generation: body.generation + 1,
        ..body
    };
    let select = |target, text: &str, start, lines: &[[f32; 4]]| {
        let selection = exact_engine_api::TextSelection {
            text: text.into(),
            start,
            lines: lines.to_vec(),
        };
        Action::Select(target, Box::new(selection))
    };
    let line = [4., 0., 20., 16.];
    let frames = replies_with::<true>(
        host,
        [
            Action::Presented(1),
            select(body, "😀 to", 4, &[line, line]),
            Action::Presented(2),
            select(replaced, "gone", 0, &[line]),
            Action::Press(clear),
            Action::Presented(3),
            select(body, "", 0, &[]),
            Action::Presented(4),
            Action::End,
        ],
        Options {
            commands: Some(policy),
            ..Default::default()
        },
    );
    let heard = |frame: &Frame| {
        let mut controls = frame.controls.iter();
        let text = controls.find(|c| c.meta.test_id.as_deref() == Some("heard"));
        text.unwrap().title.clone()
    };
    let hears = |id| {
        let mut controls = frames[0].controls.iter();
        let c = controls.find(|c| c.target == id).unwrap();
        c.meta.hears_selection
    };
    assert!(hears(body) && !hears(clear));
    let shown: Vec<_> = frames.iter().map(|f| (heard(f), f.unselect)).collect();
    let after = |text: &str, unselect| (text.to_owned(), unselect);
    assert_eq!(
        shown,
        [
            after("nothing yet", false),
            after("😀 to|4-9|2", false),
            after("😀 to|4-9|2", true),
            after("|0-0|0", false),
        ]
    );
}

/// The app hears a selection that it did not ask about, and its own update leaves the selection.
#[cfg(all(feature = "commands", feature = "context-menus"))]
#[test]
#[ignore = "requires a GTK display"]
fn seeded_the_window_reports_a_selection_and_clears_it() {
    use layers::tests::{in_window, labelled};
    use std::time::Duration;
    let use_reader = async {
        let window = loop {
            glib::timeout_future(Duration::from_millis(20)).await;
            let window = Window::list_toplevels().pop().and_downcast::<Window>();
            // Only an active window can own the primary selection.
            if let Some(window) = window.filter(|w| w.is_active()) {
                break window;
            }
        };
        let find = |text: &str| labelled(window.upcast_ref(), text);
        let label = |text: &str| find(text).and_downcast::<gtk4::Label>().unwrap();
        let shows = async |text: &str| {
            for _ in 0..250 {
                if find(text).is_some() {
                    return;
                }
                glib::timeout_future(Duration::from_millis(20)).await;
            }
            panic!("the window does not show {text}");
        };
        let clear = || find("Clear").unwrap().parent().unwrap().activate();
        shows("nothing yet").await;
        let body = label("Say 😀 to the reader.");
        body.select_region(4, 8);
        shows("😀 to|4-9|1").await;
        glib::timeout_future(Duration::from_millis(200)).await;
        assert_eq!(body.selection_bounds(), Some((4, 8)));
        assert!(clear());
        shows("|0-0|0").await;
        assert_eq!(body.selection_bounds(), None);
        // A selection that moves up ends with its words, not with the paragraph it left.
        label("Another paragraph.").select_region(0, 7);
        shows("Another|0-7|1").await;
        body.select_region(0, 3);
        shows("Say|0-3|1").await;
        glib::timeout_future(Duration::from_millis(200)).await;
        assert!(find("Say|0-3|1").is_some());
        // A paragraph that reports nothing is cleared too.
        let other = label("A quiet paragraph.");
        other.select_region(0, 7);
        assert!(clear());
        for _ in 0..250 {
            if other.selection_bounds().is_none() {
                return window.close();
            }
            glib::timeout_future(Duration::from_millis(20)).await;
        }
        panic!("the quiet paragraph stays selected");
    };
    in_window(
        "worker::tests::text_selection::seeded_the_window_reports_a_selection_and_clears_it",
        contract::compile(READER).unwrap(),
        use_reader,
    );
}
