//! The space that an app writes around the text of the native editors.
use super::*;

#[gtk4::test]
#[ignore = "requires a GTK display"]
#[allow(deprecated)]
fn seeded_entry_padding_replaces_the_theme_margin() {
    let plan = contract::compile(
        r#"component Names:
  view:
    column:
      input value="North" aria-label="Plain" width=200
      input value="North" aria-label="Zero" width=200 padding=0
      input value="North" aria-label="Wide" width=200 padding="4px 24px 8px 30px"
"#,
    )
    .unwrap();
    let host: Host = Host::boot(plan, "/", (), (), (300, 260)).unwrap();
    let frames = replies(host, [Action::End]);
    let named = |name: &str| frames[0].controls.iter().find(|c| c.name == name).unwrap();
    let (mut native, _text) = mounted_field(named("Plain"), mpsc::channel().0);
    let entry = native.widget.clone();
    let padding = || {
        let p = entry.style_context().padding();
        [p.top(), p.right(), p.bottom(), p.left()]
    };
    let least = || entry.measure(gtk4::Orientation::Vertical, -1).0;
    let (theme, height) = (padding(), least());
    assert_ne!(theme, [0; 4]);
    for (name, expected) in [("Zero", [0; 4]), ("Wide", [4, 24, 8, 30]), ("Plain", theme)] {
        let c = named(name);
        native.apply(c, 0, &mut Default::default());
        assert_eq!(padding(), expected, "{name}");
        if name == "Zero" {
            assert!(least() < height, "the theme's least height goes too");
        }
    }
    assert_eq!(least(), height);
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_textarea_padding_moves_the_text_without_an_edit() {
    let plan = contract::compile(
        r#"component Note:
  state wide = false
  action toggle:
    wide = !wide
  view:
    column:
      button "Change" press=toggle testId="change"
      textarea value="North pier" aria-label="Body" height=100
        padding-top=(wide ? 12 : 0) padding-right=(wide ? 24 : 0)
        padding-bottom=(wide ? 8 : 0) padding-left=(wide ? 30 : 0)
        border-left-style="solid" border-left-width=(wide ? 6 : 0)
      textarea aria-label="Plain" height=100
"#,
    )
    .unwrap();
    let host: Host = Host::boot(plan, "/", (), (), (300, 260)).unwrap();
    let button = target(&host, "change");
    let frames = replies(
        host,
        [Action::Presented(1), Action::Press(button), Action::End],
    );
    let named = |i: usize, name: &str| frames[i].controls.iter().find(|c| c.name == name).unwrap();
    let field = |i| named(i, "Body");
    let (tx, rx) = mpsc::channel();
    let (mut native, editor) = mounted_field(field(0), tx);
    let view = editor.downcast::<gtk4::TextView>().unwrap();
    let buffer = view.buffer();
    let text = || buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
    buffer.begin_user_action();
    buffer.insert(&mut buffer.end_iter(), "s");
    buffer.end_user_action();
    assert!(rx.try_iter().any(|a| matches!(a, Action::Edit(..))));
    buffer.select_range(&buffer.iter_at_offset(2), &buffer.iter_at_offset(6));
    let margins = || {
        [
            view.top_margin(),
            view.right_margin(),
            view.bottom_margin(),
            view.left_margin(),
        ]
    };
    assert_eq!(margins(), [0; 4]);
    native.apply(field(1), 0, &mut Default::default());
    assert_eq!(margins(), [12, 24, 8, 36]);
    native.apply(field(0), 0, &mut Default::default());
    assert_eq!(margins(), [0; 4]);
    let (a, b) = buffer.selection_bounds().unwrap();
    assert_eq!((a.offset(), b.offset()), (2, 6));
    assert!(rx.try_iter().all(|a| !matches!(a, Action::Edit(..))));
    assert_eq!(text(), "North piers");
    buffer.undo();
    assert_eq!(text(), "North pier");
    native.apply(named(0, "Plain"), 0, &mut Default::default());
    assert_eq!(margins(), [6, 8, 0, 8]);
}
