//! `maxlength` in the native editors, in UTF-16 units (LLP 1172.015).
use super::*;
use gtk4::{Text, TextView};

/// A `kind` of field with the text `value` and room for five units.
fn limited(kind: &str, value: &str) -> Host {
    let source = format!(
        r#"component Draft
  state value = "{value}"
  action edit(next: string)
    value = next
  view
    {kind} value=value input=edit maxlength=5 aria-label="Draft" testId="draft" height=80
"#
    );
    Host::boot(contract::compile(&source).unwrap(), "/", (), (), (260, 160)).unwrap()
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_maxlength_cuts_what_a_person_inserts() {
    for kind in ["input", "textarea"] {
        let mut frames = replies(limited(kind, "ab"), [Action::End]);
        let is_field = |c: &&mut Control| c.kind == Kind::Field;
        let c = frames[0].controls.iter_mut().find(is_field).unwrap();
        let (tx, rx) = mpsc::channel();
        let (mut native, widget) = mounted_field(c, tx);
        let window = Window::builder().child(&native.widget).build();
        window.present();
        widget.grab_focus();
        wait_for_editor_frame(&window);
        let edits = || {
            rx.try_iter()
                .filter_map(|a| match a {
                    Action::Edit(_, n, text) => Some((n, text)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let read = || match widget.downcast_ref::<Text>() {
            Some(text) => text.text(),
            None => {
                let b = widget.downcast_ref::<TextView>().unwrap().buffer();
                let (a, z) = b.bounds();
                b.text(&a, &z, true)
            }
        };
        // The input method's commit is also how GTK types a key.
        let commit = |text: &str| {
            scroll::input_context(&widget)
                .unwrap()
                .emit_by_name::<()>("commit", &[&text]);
        };
        // A paste or a drop inserts without the input method.
        let insert = |text: &str| match widget.downcast_ref::<Text>() {
            Some(field) => {
                let mut at = field.position();
                field.insert_text(text, &mut at);
                field.set_position(at);
            }
            None => widget
                .downcast_ref::<TextView>()
                .unwrap()
                .buffer()
                .insert_at_cursor(text),
        };
        let act = |name: &str| widget.activate_action(name, None).unwrap();
        let caret = |at: i32| match widget.downcast_ref::<Text>() {
            Some(field) => field.set_position(at),
            None => {
                let b = widget.downcast_ref::<TextView>().unwrap().buffer();
                b.place_cursor(&b.iter_at_offset(at));
            }
        };
        caret(2);
        insert("cd🙂");
        assert_eq!(read(), "abcd", "{kind}: half an emoji has no room");
        commit("é界");
        assert_eq!(read(), "abcdé", "{kind}");
        commit("x");
        assert_eq!(read(), "abcdé", "{kind}: a full field takes no key");
        assert_eq!(edits(), [(1, "abcd".into()), (2, "abcdé".into())], "{kind}");
        while read() != "ab" {
            act("text.undo");
        }
        edits();

        // The app's own text may be longer. It can only become shorter.
        c.title = "🙂long text".into();
        native.apply(c, 99, &mut Default::default());
        assert_eq!(read(), "🙂long text", "{kind}");
        assert!(edits().is_empty(), "{kind}");
        caret(10);
        act("misc.backspace");
        commit("z");
        assert_eq!(read(), "🙂long tex", "{kind}");

        // Without a limit the same insertion is whole.
        c.meta.preferences.as_mut().unwrap().max_length = None;
        native.apply(c, 0, &mut Default::default());
        commit("z");
        assert_eq!(read(), "🙂long texz", "{kind}");
        window.close();
    }
}
