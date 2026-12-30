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
        self.apply(&c, serial);
    }

    fn apply(&mut self, c: &Control, serial: u64) {
        self.native.apply(c, serial, &mut Default::default());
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
    tinted(pixels, 1)
}

/// Pixels with much more of one channel than of the others, in the order blue, green and red.
fn tinted(pixels: &[u8], channel: usize) -> usize {
    let more = |p: &&[u8]| {
        let mut others = (0..3).filter(|c| *c != channel);
        others.all(|c| p[channel] > p[c].saturating_add(24))
    };
    pixels.chunks_exact(4).filter(more).count()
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

/// The slant and the weight change the letters.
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
    field.apply(&c, 0);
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

/// How many pixels of a picture have each colour.
fn count(pixels: &[u8], colour: u32) -> usize {
    let [_, r, g, b] = colour.to_be_bytes();
    let near = |p: &&[u8]| [b, g, r].iter().zip(*p).all(|(a, b)| a.abs_diff(*b) < 8);
    pixels.chunks_exact(4).filter(near).count()
}

/// Each colour, background and line reaches the pixels of both editors, in the scheme of the window.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_decorations_paint_backgrounds_lines_and_schemes() {
    for kind in ["textarea", "input"] {
        let field = |style: &str| {
            let source =
                app(&format!("{kind} decorations=marks"), "").replace("color=\"#15803d\"", style);
            Field::new(&source, "a // note")
        };
        let bare = field(r##"color="#ff0000""##);
        let red = tinted(&bare.pixels(), 2);
        bare.window.close();
        // A line is as long as the comment, so it adds more pixels than its letters vary by. It
        // can lie between two rows of pixels, which then share its colour.
        for lines in ["underline", "line-through", "underline line-through"] {
            let lined = field(&format!(
                r##"color="#ff0000" text-decoration-line="{lines}""##
            ));
            let drawn = tinted(&lined.pixels(), 2);
            assert!(drawn > red + 20, "{kind} {lines}: {drawn} after {red}");
            lined.window.close();
        }
        let mut pair = field(
            r##"color="light-dark(#ff0000, #00ff00)" background-color="light-dark(#ffff00, #0000ff)""##,
        );
        let mut c = answer(&pair.source, "a // note");
        for (dark, ink, back) in [
            (false, 0xff0000, 0xffff00),
            (true, 0x00ff00, 0x0000ff),
            (false, 0xff0000, 0xffff00),
        ] {
            c.palette.dark = dark;
            pair.apply(&c, 0);
            let pixels = pair.pixels();
            assert!(count(&pixels, back) > 200, "{kind} dark={dark}");
            for other in [0xff0000, 0xffff00, 0x00ff00, 0x0000ff] {
                if other != ink && other != back {
                    assert_eq!(count(&pixels, other), 0, "{kind} dark={dark} {other:06x}");
                }
            }
        }
        pair.window.close();
    }
}

/// A frame that changes nothing in a field leaves its composition and its attributes alone, and the
/// field paints once when the app writes another text.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_decorations_paint_only_what_changes() {
    for (kind, text) in [("textarea", TEXT), ("input", "a // note")] {
        let mut field = Field::new(&app(&format!("{kind} decorations=marks"), ""), text);
        field
            .editor
            .emit_by_name::<()>("preedit-changed", &[&"\u{306b}"]);
        field.show(text, 0);
        field.editor.emit_by_name::<()>("preedit-changed", &[&""]);
        settle_composition();
        let refreshes = |field: &Field| {
            let actions = field.heard.try_iter();
            actions
                .filter(|a| matches!(a, Action::RefreshField(_)))
                .count()
        };
        assert_eq!(refreshes(&field), 0, "{kind}");
        if let Some(entry) = field.native.widget.downcast_ref::<gtk4::Entry>().cloned() {
            let paints = Rc::new(Cell::new(0));
            let seen = paints.clone();
            entry.connect_attributes_notify(move |_| seen.set(seen.get() + 1));
            field.select(0, 3);
            field.show("wider // note", 0);
            assert_eq!(paints.get(), 1);
            assert_eq!(field.comment().0, "// note");
        }
        field.window.close();
    }
}

/// A letter typed beside an equal one belongs to the range that the caret is in.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_a_repeated_letter_stays_where_it_was_typed() {
    for kind in ["textarea", "input"] {
        let source = app(&format!("{kind} decorations=marks"), "");
        let mut field = Field::new(&source, "a // note");
        let end = field.text().len() as i32;
        for (at, typed, comment) in [
            (end - 1, "e", "// notee"),
            (end, "e", "// note"),
            (2, "/", "/// note"),
            (3, "/", "/// note"),
        ] {
            field.select(at, at);
            field.commit(typed);
            assert_eq!(field.comment().0, comment, "{kind} at {at}");
            field.undo();
            assert_eq!(field.text(), "a // note");
            assert_eq!(field.comment().0, "// note", "{kind} at {at}, after Undo");
        }
        // The first of two equal letters is outside the range, and only it goes.
        let mut c = answer(&source, "a // note");
        c.title = "x/// note".into();
        let ranges = (c.meta.preferences.as_mut().unwrap().decorations.as_mut()).unwrap();
        ranges[0].range = [2, 9];
        field.apply(&c, u64::MAX);
        assert_eq!(field.comment().0, "// note");
        field.select(1, 2);
        field.editor.emit_by_name::<()>("backspace", &[]);
        assert_eq!(
            (&*field.text(), &*field.comment().0),
            ("x// note", "// note")
        );
        field.window.close();
    }
}

/// Copied text is the plain source, and a paste into another field brings no paint.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_decorations_stay_out_of_the_clipboard() {
    for kind in ["textarea", "input"] {
        let decorated = app(&format!("{kind} decorations=marks"), "");
        let source = Field::new(&decorated, "a // note");
        let plain = Field::new(&app(kind, ""), "a // note");
        let copied = [&plain, &source].map(|field| {
            field.window.present();
            semantics::wait_for_focus(&field.window);
            field.editor.grab_focus();
            field.select(2, 9);
            field.editor.emit_by_name::<()>("copy-clipboard", &[]);
            let board = field.editor.clipboard();
            let text = glib::MainContext::default().block_on(board.read_text_future());
            (board.formats().to_string(), text.unwrap().unwrap())
        });
        assert_eq!(copied[1].1, "// note", "{kind}");
        assert_eq!(copied[0], copied[1], "{kind}");
        // The clipboard holds what the decorated field copied.
        for (field, comment) in [(&plain, ""), (&source, "// note")] {
            field.window.present();
            semantics::wait_for_focus(&field.window);
            field.editor.grab_focus();
            field.select(0, 0);
            field.editor.emit_by_name::<()>("paste-clipboard", &[]);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let wake = glib::timeout_add_local_once(Duration::from_secs(5), || {});
            while field.text() != "// notea // note" {
                assert!(std::time::Instant::now() < deadline, "{kind}: no paste");
                glib::MainContext::default().iteration(true);
            }
            wake.remove();
            assert_eq!(field.comment().0, comment, "{kind}");
        }
        assert_eq!(greens(&plain.pixels()), 0, "{kind}");
        source.window.close();
        plain.window.close();
    }
}
