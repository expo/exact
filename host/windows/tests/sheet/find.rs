use super::*;
use exact_windows_editor::Document;

fn key(app: &mut Display<Table>, key: &'static str, shift: bool) {
    let held = Held {
        control: key == "f",
        shift,
        ..Held::default()
    };
    app.dispatch(Input::Stroke(key, held, false), |f, _| Ok(f))
        .unwrap();
}

fn search(app: &mut Display<Table>, text: &str) {
    key(app, "f", false);
    let (find, frame) = app.input_face_at(1).expect("independent Find input");
    assert_eq!(app.host.focus(), Some(find.field.node));
    let mut query = Document::new(find.field, frame, "").unwrap();
    let edit = query.replace(0..0, text).unwrap().unwrap();
    app.deliver(app.targets().edit(edit), |f, _| Ok(f)).unwrap();
    assert_eq!(app.host.text("address").as_deref(), Some("A1"));
    assert_eq!(app.host.unanswered(), 0);
    app.deliver(app.targets().submit(find.field, frame, 1), |f, _| Ok(f))
        .unwrap();
}

fn at(app: &Display<Table>, cell: &str, count: &str) {
    assert_eq!(app.host.text("address").as_deref(), Some(cell));
    assert_eq!(app.host.text("matches").as_deref(), Some(count));
    let shown = app.host.presented().unwrap();
    let node = app.host.find(cell).unwrap();
    let rect = shown.controls.iter().find(|c| c.node == node).unwrap();
    assert_eq!(rect.rect.intersect(rect.clip), rect.rect);
    assert_eq!(app.host.focus(), app.host.find("selection"));
}

#[test]
fn seeded_find_reveals_both_axes_wraps_and_returns_to_the_draft() {
    let mut rows = vec![vec![""; 12]; 512];
    rows[510][11] = "Joanna";
    rows[511][1] = "ANN";
    rows[511][5] = "Annette";
    let text = rows
        .iter()
        .map(|r| r.join("\t"))
        .collect::<Vec<_>>()
        .join("\n");
    let (mut app, wake) = open_with_wake(&text);
    let (draft, frame) = app.input_face().unwrap();
    let mut doc = Document::new(draft.field, frame, "").unwrap();
    let edit = doc.replace(0..0, "Keep 🦊").unwrap().unwrap();
    app.deliver(app.targets().edit(edit), |f, _| Ok(f)).unwrap();
    search(&mut app, "aNn");
    at(&app, "L511", "1 of 3");
    key(&mut app, "F3", true);
    at(&app, "F512", "3 of 3");
    click(&mut app, "next-match");
    at(&app, "L511", "1 of 3");
    key(&mut app, "F3", false);
    at(&app, "B512", "2 of 3");
    click(&mut app, "previous-match");
    at(&app, "L511", "1 of 3");
    assert!(app.host.find("apply").is_none());
    key(&mut app, "Escape", false);
    assert_eq!(app.host.text("address").as_deref(), Some("A1"));
    assert_eq!(app.host.field_text(draft.field.node), "Keep 🦊");
    click(&mut app, "apply");
    settle(&mut app, &wake);
    assert_eq!(app.host.text("value-A1").as_deref(), Some("Keep 🦊"));
    assert_eq!(app.host.text("address").as_deref(), Some("A1"));
    assert!(app.dispatch(Input::Close, |f, _| Ok(f)).unwrap());
    assert!(app.host.find("keep").is_some());
}

#[test]
fn seeded_miss_keeps_focus_and_does_not_dirty_the_sheet() {
    let mut app = open("Tea\tCoffee");
    search(&mut app, "juice");
    assert_eq!(app.host.text("matches").as_deref(), Some("No matches"));
    assert_eq!(app.host.focus(), app.host.find("find"));
    assert_eq!(app.host.text("address").as_deref(), Some("A1"));
    assert!(!app.dispatch(Input::Close, |f, _| Ok(f)).unwrap());
}

#[test]
fn seeded_search_refreshes_after_recalculation_and_formula_view_changes() {
    let (mut app, wake) = open_with_wake("2\t=A1*3");
    search(&mut app, "6");
    at(&app, "B1", "1 of 1");
    key(&mut app, "Escape", false);
    key(&mut app, "F5", false);
    assert_eq!(app.host.text("matches").as_deref(), Some("Formulas"));
    key(&mut app, "F3", false);
    assert_eq!(app.host.text("matches").as_deref(), Some("No matches"));
    click(&mut app, "toggle");
    click(&mut app, "next-match");
    at(&app, "B1", "1 of 1");
    click(&mut app, "return-cell");
    let (face, frame) = app.input_face().unwrap();
    let mut draft = Document::new(face.field, frame, "").unwrap();
    let edit = draft.replace(0..0, "4").unwrap().unwrap();
    app.deliver(app.targets().edit(edit), |f, _| Ok(f)).unwrap();
    click(&mut app, "apply");
    assert_eq!(app.host.text("matches").as_deref(), Some("Values"));
    settle(&mut app, &wake);
    key(&mut app, "F3", false);
    assert_eq!(app.host.text("matches").as_deref(), Some("No matches"));
    click(&mut app, "undo");
    settle(&mut app, &wake);
    click(&mut app, "next-match");
    at(&app, "B1", "1 of 1");
    key(&mut app, "ArrowLeft", false);
    assert_eq!(app.host.text("address").as_deref(), Some("A1"));
    assert_eq!(app.host.text("matches").as_deref(), Some("1 match"));
}
