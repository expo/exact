//! The ranges that an app paints in its native editors (LLP 1114.007).
use super::*;

const TEXT: &str = "let x = \u{1f600};\n// note";

/// The comment starts at `//` and ends with its line, as the app reads them from its own text.
fn app(field: &str, style: &str) -> String {
    format!(
        r##"decoration comment color="#15803d" {style}
component Example:
  state draft = ""
  derive slashes = draft.indexOf("//")
  derive start = slashes < 0 ? draft.length : slashes
  derive line = draft.slice(start).indexOf("\n")
  derive end = line < 0 ? draft.length : start + line
  derive marks = TextDecorations(value=draft, spans=[TextDecorationSpan(name="comment", start=start, end=end)])
  action edit(next: string):
    draft = next
  view:
    {field} value=draft input=edit font-family="monospace" height=80 width=240 testId="source" aria-label="Source"
"##
    )
}

/// The field that the app shows after it has heard `text`.
fn answer(source: &str, text: &str) -> Control {
    let plan = contract::compile(source).unwrap();
    let host = Host::boot_product(plan, "/", (), (), (260, 120), api::desktop_links()).unwrap();
    let field = target(&host, "source");
    let actions = [
        Action::Presented(1),
        Action::Edit(field, 1, text.into()),
        Action::End,
    ];
    let frame = replies(host, actions).pop().unwrap();
    let mut controls = frame.controls.into_iter();
    let c = controls.find(|c| c.target == field).unwrap();
    assert_eq!(c.title, text);
    c
}

struct Field {
    source: String,
    native: Native,
    editor: Widget,
    window: Window,
    heard: mpsc::Receiver<Action>,
}

impl Field {
    fn new(source: &str, text: &str) -> Self {
        let (tx, heard) = mpsc::channel();
        let (native, editor) = mounted_field(&answer(source, text), tx);
        let window = Window::builder().child(&native.widget).build();
        window.set_default_size(260, 120);
        window.present();
        semantics::wait_for_focus(&window);
        editor.grab_focus();
        let field = Self {
            source: source.into(),
            native,
            editor,
            window,
            heard,
        };
        // The focus selects the text of an entry.
        field.select(0, 0);
        field
    }

    fn area(&self) -> gtk4::TextView {
        self.editor.clone().downcast().unwrap()
    }

    fn text(&self) -> String {
        match self.editor.downcast_ref::<gtk4::Text>() {
            Some(text) => text.text().into(),
            None => {
                let b = self.area().buffer();
                b.text(&b.start_iter(), &b.end_iter(), true).into()
            }
        }
    }

    fn caret(&self) -> i32 {
        match self.editor.downcast_ref::<gtk4::Text>() {
            Some(text) => text.position(),
            None => self.area().buffer().cursor_position(),
        }
    }

    fn select(&self, from: i32, to: i32) {
        match self.editor.downcast_ref::<gtk4::Text>() {
            Some(text) => text.select_region(from, to),
            None => {
                let b = self.area().buffer();
                b.select_range(&b.iter_at_offset(to), &b.iter_at_offset(from));
            }
        }
    }

    /// Type as the input method does.
    fn commit(&self, text: &str) {
        let context = scroll::input_context(&self.editor).unwrap();
        context.emit_by_name::<()>("commit", &[&text]);
    }

    fn undo(&self) {
        self.editor.activate_action("text.undo", None).unwrap();
    }

    /// The edits that the app hears. It answers the last with the ranges for it.
    fn reply(&mut self) -> Vec<String> {
        settle_composition();
        let edits = self.heard.try_iter().filter_map(|action| match action {
            Action::Edit(_, serial, text) => Some((serial, text)),
            _ => None,
        });
        let edits: Vec<_> = edits.collect();
        let (serial, text) = edits.last().unwrap();
        self.show(text, *serial);
        edits.into_iter().map(|(_, text)| text).collect()
    }

    fn show(&mut self, text: &str, serial: u64) {
        let c = answer(&self.source, text);
        self.native.apply(&c, serial, &mut Default::default());
    }

    /// The characters with the colour of the comment, and whether all of them are italic.
    fn comment(&self) -> (String, bool) {
        let green = gtk4::gdk::RGBA::parse("#15803d").unwrap();
        let mut italic = true;
        let text = self.text();
        if let Some(field) = self.native.widget.downcast_ref::<gtk4::Entry>() {
            let attrs = field.attributes().unwrap_or_default().attributes();
            let mut inks = attrs
                .iter()
                .filter(|a| a.type_() == pango::AttrType::Foreground);
            let ink = inks.next();
            assert!(inks.next().is_none());
            let range = ink.map_or(0..0, |a| a.start_index() as usize..a.end_index() as usize);
            return (text[range].into(), false);
        }
        let buffer = self.area().buffer();
        let inked = text.chars().enumerate().filter(|(at, _)| {
            let tags = buffer.iter_at_offset(*at as i32).tags();
            let ink = tags.iter().find(|tag| tag.foreground_rgba() == Some(green));
            italic &= ink.is_none_or(|tag| tag.style() == pango::Style::Italic);
            ink.is_some()
        });
        let inked = inked.map(|(_, c)| c).collect();
        (inked, italic)
    }

    fn pixels(&self) -> Vec<u8> {
        // The caret blinks.
        let css = gtk4::CssProvider::new();
        css.load_from_string("* { caret-color: transparent; }");
        let priority = gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION;
        #[allow(deprecated)]
        self.editor.style_context().add_provider(&css, priority);
        picture(&self.window, &self.editor)
    }
}

/// Pixels with much more green than red and blue.
fn greens(pixels: &[u8]) -> usize {
    let green = |p: &&[u8]| p[1] > p[0].saturating_add(24) && p[1] > p[2].saturating_add(24);
    pixels.chunks_exact(4).filter(green).count()
}

const ITALIC: &str = r#"font-style="italic""#;

/// Type at both ends of the comment and inside it, and undo each edit. A field without decorations
/// gets the same keys.
fn check_edits(kind: &str, style: &str, text: &str, italic: bool) {
    let source = app(&format!("{kind} decorations=marks"), style);
    let start = text.chars().position(|c| c == '/').unwrap() as i32;
    let end = text.chars().count() as i32;
    let mut field = Field::new(&source, text);
    let mut plain = Field::new(&app(kind, style), text);
    let first = field.pixels();
    assert!(greens(&first) > 20, "{kind}");
    assert_eq!(greens(&plain.pixels()), 0, "{kind}");
    assert_eq!(field.comment(), ("// note".into(), italic));
    for (at, held, comment) in [
        (start, "!// note", "// note"),
        (start + 4, "// n!ote", "// n!ote"),
        (end, "// note", "// note!"),
    ] {
        for field in [&mut field, &mut plain] {
            field.window.present();
            semantics::wait_for_focus(&field.window);
            field.editor.grab_focus();
            field.select(at, at);
            field.commit("!");
        }
        assert_eq!(field.comment().0, held, "{kind} at {at}, before the answer");
        let edits = field.reply();
        assert_eq!(edits, plain.reply());
        assert_eq!(edits.len(), 1);
        let typed = &edits[0];
        assert_eq!(field.comment(), (comment.into(), italic), "{kind} at {at}");
        assert_eq!(field.caret(), plain.caret());
        let fresh = Field::new(&source, typed);
        let drawn = field.pixels();
        assert!(drawn != first, "{kind} at {at}");
        assert!(drawn == fresh.pixels(), "{kind} at {at}: other pixels");
        fresh.window.close();

        for field in [&field, &plain] {
            field.undo();
        }
        assert_eq!(
            (field.reply(), plain.reply()),
            (vec![text.into()], vec![text.into()])
        );
        assert_eq!(field.caret(), plain.caret(), "{kind} at {at}, after Undo");
        assert_eq!(field.comment(), ("// note".into(), italic));
        assert!(field.pixels() == first, "{kind} at {at}, after Undo");
    }
    field.window.close();
    plain.window.close();
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_decorations_follow_edits_in_an_area() {
    check_edits("textarea", ITALIC, TEXT, true);
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_decorations_follow_edits_in_an_entry() {
    check_edits("input", "", "\u{1f600} // note", false);
}

/// The slant and the weight change the letters, and a scheme changes the colour alone.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_decorations_change_the_letters_of_an_area() {
    let kind = "textarea decorations=marks";
    let styles = ["", ITALIC, "font-weight=700"];
    let drawn = styles.map(|style| {
        let field = Field::new(&app(kind, style), TEXT);
        let pixels = field.pixels();
        field.window.close();
        assert!(greens(&pixels) > 20, "{style}");
        pixels
    });
    assert!(drawn[0] != drawn[1] && drawn[0] != drawn[2] && drawn[1] != drawn[2]);
    // The app takes its ranges away.
    let mut field = Field::new(&app(kind, ITALIC), TEXT);
    let mut c = answer(&field.source, TEXT);
    c.meta.preferences.as_mut().unwrap().decorations = None;
    field.native.apply(&c, 0, &mut Default::default());
    assert_eq!(field.comment().0, "");
    assert_eq!(greens(&field.pixels()), 0);
    assert!(!field.area().buffer().can_undo());
    field.window.close();
}

/// Compose over the start of the comment and undo it. Answers the edits that the app heard and the
/// caret. The app shows other ranges meanwhile, which the editor takes only after the composition.
fn compose(source: &str, text: &str, comment: (&str, bool)) -> (Vec<String>, i32) {
    let start = text.chars().position(|c| c == '/').unwrap() as i32;
    let mut field = Field::new(source, text);
    let marked = |field: &Field, text: &str| {
        let editor = &field.editor;
        editor.emit_by_name::<()>("preedit-changed", &[&text]);
    };
    let shows = |field: &Field, text: &str| {
        let (inked, italic) = field.comment();
        assert_eq!((field.text().as_str(), (&*inked, italic)), (text, comment));
    };
    field.select(start - 1, start + 2);
    marked(&field, "\u{306b}\u{307b}");
    field.show("// other", 0);
    shows(&field, text);
    marked(&field, "\u{65e5}\u{672c}");
    marked(&field, "");
    field.commit("\u{65e5}\u{672c} //");
    let mut edits = field.reply();
    let head: String = text.chars().take(start as usize - 1).collect();
    shows(&field, &format!("{head}\u{65e5}\u{672c} // note"));
    while field.text() != text {
        field.undo();
        edits.extend(field.reply());
    }
    shows(&field, text);
    let caret = field.caret();
    field.window.close();
    (edits, caret)
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_a_composition_across_the_start_of_a_range_stays_whole() {
    for (kind, style, text, italic) in [
        ("textarea", ITALIC, TEXT, true),
        ("input", "", "\u{1f600} // note", false),
    ] {
        let source = app(&format!("{kind} decorations=marks"), style);
        let decorated = compose(&source, text, ("// note", italic));
        let plain = compose(&app(kind, style), text, ("", kind == "textarea"));
        assert_eq!(decorated, plain, "{kind}");
    }
}
