#![cfg(all(windows, feature = "decorations"))]

#[path = "../../tests/field/window.rs"]
mod desktop;
#[path = "../../tests/field/readback.rs"]
mod readback;

use exact_windows_editor::{
    tsf::{Line, Store},
    Decoration, Document, Field, SourceStyle,
};
use windows::{
    core::Result,
    Win32::{
        Foundation::*,
        Graphics::{DirectWrite::*, Gdi::*},
    },
};

#[test]
#[ignore = "requires a private Windows desktop"]
fn comment_runs_follow_typing_and_undo() -> Result<()> {
    let window = desktop::window()?;
    let hwnd = window.0;
    desktop::show(hwnd)?;
    let text = "let x = 1;\n// note";
    let field = Field {
        session: 1,
        generation: 1,
        node: 1,
    };
    let store = Store::multiline(hwnd, Document::new(field, 1, text).unwrap());
    store.enable_history();
    let line = Line::new()?;
    let area = RECT {
        left: 4,
        top: 4,
        right: 204,
        bottom: 84,
    };
    let pixels = || -> Result<_> {
        line.paint(&store, area, 96)?;
        readback::pixels_across(hwnd, area, 200)
    };
    let plain = pixels()?;
    let mut comment = Decoration {
        range: 11..18,
        rgba: 0x15803dff,
        italic: true,
        source: Some(SourceStyle::default()),
        ..Default::default()
    };
    assert!(store.decorate(text, vec![comment.clone()])?);
    let original = pixels()?;
    assert!(plain != original);
    let rect = store.span_rects(14..15)?[0];
    assert_eq!(
        store.span_at(POINT {
            x: rect.left + 1,
            y: rect.top + 2
        })?,
        14
    );
    for at in [11, 14, 18] {
        store.select_span(at..at)?;
        store.insert("x")?;
        assert_eq!(store.selection(), at + 1..at + 1);
        assert!(pixels()? != original);
        assert!(store.undo()?);
        assert_eq!(store.value()?, text);
        assert_eq!(store.selection(), at..at);
        assert!(!store.decorate(text, vec![comment.clone()])?);
        assert!(pixels()? == original);
    }
    let mut marked = Document::new(field, 2, text).unwrap();
    marked.decorate(text, vec![comment.clone()]).unwrap();
    marked.mark(Some(10..13)).unwrap();
    marked.select(10..13).unwrap();
    let composing = Store::multiline(hwnd, marked);
    composing.insert("東京")?;
    let converted = "let x = 1;東京 note";
    assert!(composing.is_composing());
    assert_eq!(composing.value()?, converted);
    assert!(!composing.decorate(converted, Vec::new())?);
    line.paint(&composing, area, 96)?;
    assert_eq!(
        composing.span_text(10..12, -1)?,
        "東京".encode_utf16().collect::<Vec<_>>()
    );
    assert!(composing.is_composing());

    let mut last = original;
    for change in 0..5 {
        let style = comment.source.as_mut().unwrap();
        match change {
            0 => comment.italic = false,
            1 => style.weight = Some(700),
            2 => style.underline = true,
            3 => comment.strike = true,
            _ => style.background = 0xffee22ff,
        }
        assert!(store.decorate(text, vec![comment.clone()])?);
        let next = pixels()?;
        assert!(next != last, "change {change} did not change the pixels");
        last = next;
    }
    assert!(last.contains(&0x22eeff));

    let input = Store::new(hwnd, Document::new(field, 2, "// note").unwrap());
    comment.range = 0..7;
    comment.italic = true;
    assert!(input.decorate("// note", vec![comment.clone()])?);
    line.paint(&input, area, 96)?;
    let single = readback::pixels_across(hwnd, area, 200)?;
    assert!(single.contains(&0x22eeff));
    comment.italic = false;
    comment.source.as_mut().unwrap().weight = None;
    assert!(!input.decorate("// note", vec![comment])?);
    assert!(input.decorate("// note", vec![])?);
    line.paint(&input, area, 96)?;
    assert!(!readback::pixels_across(hwnd, area, 200)?.contains(&0x22eeff));
    Ok(())
}
