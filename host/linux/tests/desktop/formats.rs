//! `format` on a mounted Markdown field (LLP 1231.000 D22).
use super::*;

#[path = "../../../../markdown/tests/commands/cases.rs"]
mod cases;

const ID: &str = "draft";

/// An app with one field, whose text comes from `source` as a string literal.
fn app(kind: &str, source: &str, command: &str) -> Host {
    let text = serde_json::to_string(source).unwrap();
    let source = format!(
        r#"component Draft:
  state body = {text}
  action edit(next: string):
    body = next
  action apply:
    {command}
  view:
    column:
      button "Apply" press=apply retainFocus=true testId="apply"
      {kind} id="{ID}" aria-label="Draft" value=body input=edit height=80
"#
    );
    let plan = contract::compile(&source).unwrap();
    let mut host = Host::boot_product(plan, "/", (), (), (260, 260), api::desktop_links()).unwrap();
    host.take_native_aim();
    host
}

/// The field, and what the button of the app asks of it.
fn pressed(kind: &str, source: &str, command: &str) -> (Shown, Vec<(u32, Aimed)>) {
    let host = app(kind, source, command);
    let button = target(&host, "apply");
    let first = [Action::Presented(1), Action::Press(button)];
    let mut frames = replies(host, first.into_iter().chain([Action::End]));
    let frame = frames.iter_mut().find(|f| !f.aim.is_empty()).unwrap();
    let aim = std::mem::take(&mut frame.aim);
    let shown = Shown::new(std::mem::take(&mut frame.controls));
    semantics::wait_for_focus(&shown.window);
    (shown, aim)
}

fn format(name: &str, value: &str) -> Aimed {
    Aimed::Edit(EditorCommand::Format(Box::new([name.into(), value.into()])))
}

/// The text without its marks, and the ends that they name.
fn read(marked: &str) -> (String, (i32, i32)) {
    let mut ends = marked.char_indices().filter(|(_, c)| *c == '|');
    let at = |byte: usize, marks| marked[..byte].chars().count() as i32 - marks;
    let start = at(ends.next().unwrap().0, 0);
    let end = ends.next().map_or(start, |(byte, _)| at(byte, 1));
    (marked.replace('|', ""), (start, end))
}

impl Shown {
    fn buffer(&self) -> gtk4::TextBuffer {
        let view = self.editor.downcast_ref::<gtk4::TextView>();
        view.unwrap().buffer()
    }

    fn text(&self) -> String {
        let b = self.buffer();
        b.text(&b.start_iter(), &b.end_iter(), true).into()
    }

    fn select(&self, (anchor, cursor): (i32, i32)) {
        let b = self.buffer();
        b.select_range(&b.iter_at_offset(cursor), &b.iter_at_offset(anchor));
    }

    fn format(&self, name: &str, value: &str) {
        self.run(vec![(self.field.node, format(name, value))], 0);
    }

    /// The texts that the app hears from the field.
    fn inputs(&self) -> Vec<String> {
        let text = |action| match action {
            Action::Edit(_, _, text) => Some(text),
            _ => None,
        };
        self.heard.try_iter().filter_map(text).collect()
    }
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_format_edits_the_selection_as_one_step() {
    let kind = r#"textarea markup="markdown""#;
    for [before, name, value, after] in cases::CASES {
        let ((source, start), (result, end)) = (read(before), read(after));
        let command = format!(r#"format("{ID}", "{name}", "{value}")"#);
        let (shown, aim) = pressed(kind, &source, &command);
        let label = format!("{name}: {before:?}");
        shown.select(start);
        shown.run(aim, 0);
        // On X11 a late loss of the primary selection would collapse the range.
        shown.sync();
        assert_eq!(shown.text(), result, "{label}");
        assert_eq!(selection(&shown.editor), end, "{label}");
        assert!(shown.editor.is_focus(), "{label}");
        let changes = source != result;
        let one = |text: &String| changes.then(|| text.clone());
        assert_eq!(shown.inputs(), Vec::from_iter(one(&result)), "{label}");
        let buffer = shown.buffer();
        assert_eq!(buffer.can_undo(), changes, "{label}");
        // Undo and Redo return to the selection from anywhere else.
        for (step, text, ends) in [
            ("text.undo", &source, start),
            ("text.redo", &result, end),
            ("text.undo", &source, start),
        ] {
            if !changes {
                break;
            }
            shown.select((0, 0));
            shown.editor.activate_action(step, None).unwrap();
            shown.sync();
            assert_eq!(shown.text(), *text, "{step}, {label}");
            assert_eq!(selection(&shown.editor), ends, "{step}, {label}");
            assert_eq!(shown.inputs(), Vec::from_iter(one(text)), "{step}, {label}");
        }
        assert!(!buffer.can_undo(), "{label}");
        shown.window.close();
    }
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_format_waits_for_a_composition_and_reads_later_typing() {
    let kind = r#"textarea markup="markdown""#;
    let (shown, aim) = pressed(kind, "a ", &format!(r#"format("{ID}", "bold")"#));
    let compose = |text: &str| shown.editor.emit_by_name::<()>("preedit-changed", &[&text]);
    shown.select((2, 2));
    compose("\u{6728}");
    shown.run(aim, 0);
    settle_composition();
    assert_eq!(shown.text(), "a ");
    compose("");
    shown
        .editor
        .emit_by_name::<()>("insert-at-cursor", &[&"\u{6728}"]);
    settle_composition();
    assert_eq!(shown.text(), "a \u{6728}****");
    assert_eq!(selection(&shown.editor), (5, 5));
    assert_eq!(shown.inputs(), ["a \u{6728}", "a \u{6728}****"]);
    // The app has acknowledged neither input. The command still sees both.
    shown.select((3, 2));
    shown.format("italic", "");
    assert_eq!(shown.text(), "a *\u{6728}*****");
    assert_eq!(selection(&shown.editor), (4, 3), "the caret stays in front");
    shown.window.close();
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_format_moves_a_block_of_the_focused_field() {
    let kind = r#"textarea markup="markdown""#;
    let command = format!(r#"format("{ID}", "moveBlockDown")"#);
    let (shown, aim) = pressed(kind, "top\n\nend", &command);
    let away = gtk4::prelude::GtkWindowExt::set_focus;
    shown.select((1, 1));
    away(&shown.window, None::<&Widget>);
    shown.format("moveBlockDown", "");
    assert_eq!(shown.text(), "top\n\nend");
    shown.editor.grab_focus();
    shown.run(aim, 0);
    assert_eq!(shown.text(), "end\n\ntop");
    assert_eq!(selection(&shown.editor), (6, 6));
    shown.window.close();
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_format_leaves_other_fields_alone() {
    let bold = format!(r#"format("{ID}", "bold")"#);
    for kind in [
        "textarea",
        r#"textarea markup="markdown" readonly=true"#,
        // Two markers need four characters.
        r#"textarea markup="markdown" maxlength=9"#,
    ] {
        let (shown, aim) = pressed(kind, "a word", &bold);
        shown.select((2, 6));
        shown.run(aim, 0);
        assert_eq!(shown.text(), "a word", "{kind}");
        assert!(shown.inputs().is_empty(), "{kind}");
        shown.window.close();
    }
    let kind = r#"textarea markup="markdown""#;
    let host = app(kind, "a word", r#"format("missing", "bold")"#);
    let button = target(&host, "apply");
    let actions = [Action::Presented(1), Action::Press(button), Action::End];
    assert!(replies(host, actions).iter().all(|f| f.aim.is_empty()));
}
