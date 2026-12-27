//! A dialog in a real window, over the page that it blocks.
use super::*;

/// A window whose page scrolls under the dialog, as in an app.
fn window() -> WindowState {
    let mut state = super::semantics::button_window(mpsc::channel().0);
    let root = state
        .fixed
        .parent()
        .and_downcast::<gtk4::Overlay>()
        .unwrap();
    root.set_child(Some(&state.body));
    state.body.set_child(Some(&state.fixed));
    state.window.set_default_size(400, 300);
    state
}

const MODAL_ROUTE: &str = r##"routes nav:
  home "/":
    edit "/edit" modal
component App:
  state locked = false
  action open:
    showModal("card")
  action edit:
    locked = true
    nav = push(nav, "/edit")
  view:
    column inert=locked id="page" testId="page" background-color="#eeeeee":
      button "Open" press=open testId="open"
      dialog id="card" aria-label="Card" width=200:
        column id="box" testId="box" background-color="#ffffff":
          for entry in stack(nav) key=entry.id:
            column navigationKey=`${entry.id}`:
              button "Edit" press=edit testId=entry.name
"##;

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_a_modal_route_in_a_dialog_works_over_an_inert_page() {
    let mut host = super::motion::boot(MODAL_ROUTE);
    host.frame().unwrap();
    host.press(host.find("open").unwrap()).unwrap();
    host.frame().unwrap();
    host.press(host.find("home").unwrap()).unwrap();
    let [page, open, frame, home, edit] =
        ["page", "open", "box", "home", "edit"].map(|id| host.find(id).unwrap());
    let mut state = window();
    for frame in replies_with::<true>(host, [Action::End], Options::default()) {
        state.present(frame).unwrap();
    }
    state.window.present();
    composition::wait_for_editor_frame(&state.window);
    let widget = |node| {
        let mut all = state.widgets.iter();
        let found = all.find(|(t, _)| t.node == node);
        found.map(|(_, n)| n.widget.clone())
    };
    let card = state.card.popup();
    let edit = widget(edit).unwrap();
    assert!(edit.is_ancestor(card), "the dialog holds its content");
    assert!(widget(frame).unwrap().is_ancestor(card));
    assert!(edit.is_sensitive() && edit.is_mapped());
    assert!(!widget(open).unwrap().is_sensitive());
    assert!(!widget(page).unwrap().is_sensitive());
    assert!(widget(home).is_none_or(|w| !w.is_sensitive()));
    state.window.destroy();
}
