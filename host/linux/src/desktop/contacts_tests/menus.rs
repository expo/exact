//! What a `contextmenu` action hears of a right click, a held finger and a key. Chromium gives the
//! same records for a mouse and a key.
use super::*;

const MENUS: &str = r#"component App:
  state log = ""
  action ask(what: string, e: PointerEvent):
    log = `${log}${what} ${e.target} ${round(e.offsetX)},${round(e.offsetY)} ${round(e.clientX)},${round(e.clientY)} ${e.button} ${e.buttons} ${e.pressure} ${e.pointerType} ${e.isPrimary} ${e.shiftKey}; `
  action lost(e: PointerEvent):
    log = `${log}lost; `
  action press:
    log = `${log}press; `
  action clear:
    log = ""
  view:
    column id="page" width=400 height=600 contextmenu=ask("page"):
      column id="card" margin-left=20 margin-top=10 width=200 height=120 border-width=2 border-style="solid" border-color="black" contextmenu=ask("card") pointercancel=lost:
        button "Go" id="go" width=100 height=40 press=press
        button "Off" id="off" width=100 height=40 press=press disabled=true
      row id="named" width=200 height=40 contextPopover="actions":
        text "Named"
      scroll width=200 height=60:
        column height=300:
          button "Deep" id="deep" width=100 height=40 margin-top=100 press=press
      input value="note" aria-label="Note" width=200 height=40
      button "Clear" press=clear width=100 height=30
      text `Log ${log}.`
      box id="fixed" position="fixed" top=300 left=300 width=60 height=60
      column id="actions" popover="auto" role="menu" position="absolute":
        button "Save" role="menuitem"
"#;

async fn holds(hand: &Hand, place: [f32; 2]) {
    touch(hand, gdk::EventType::TouchBegin, FINGER, place).await;
    glib::timeout_future(std::time::Duration::from_millis(900)).await;
    touch(hand, gdk::EventType::TouchEnd, FINGER, place).await;
}

async fn ask_for_menus() {
    let hand = Hand::opened("Go").await;
    let button = |text: &str| {
        labelled(hand.0.upcast_ref(), text)
            .unwrap()
            .parent()
            .unwrap()
    };
    // The position counts from the padding edge of the element with the action.
    let right = ["keydown", "shift", "click", "3", "keyup", "shift"];
    at(&hand, 0., [40., 30.], &right).await;
    let mut log = "card go 18,18 40,30 2 2 0 mouse false true; ".to_owned();
    logs(&hand, &log).await;
    at(&hand, 0., [40., 70.], &["click", "3"]).await;
    log += "card off 18,58 40,70 2 2 0 mouse false false; ";
    logs(&hand, &log).await;
    cleared(&hand).await;
    // A key asks at the middle of the button with the focus. 76 is the F10 key.
    for key in ["Menu", "shift+76"] {
        assert!(button("Go").grab_focus());
        hand.key(key).await;
        logs(&hand, "card go 50,20 72,32 -1 0 0 mouse false false; ").await;
        cleared(&hand).await;
    }
    // A held finger takes the press from the button and from the pointer handlers.
    holds(&hand, [40., 30.]).await;
    logs(
        &hand,
        "lost; card go 18,18 40,30 -1 0 0 touch false false; ",
    )
    .await;
    cleared(&hand).await;
    drags(&hand, [40., 30.], &[[0., 0.]]).await;
    logs(&hand, "press; ").await;
    cleared(&hand).await;
    // The row names the menu, and the page has the action.
    at(&hand, 0., [40., 150.], &["click", "3"]).await;
    let named = "page named 40,150 40,150 2 2 0 mouse false false; ";
    logs(&hand, named).await;
    hand.focused("Save").await;
    hand.key("Escape").await;
    cleared(&hand).await;
    holds(&hand, [40., 150.]).await;
    logs(&hand, "page named 40,150 40,150 -1 0 0 touch false false; ").await;
    hand.focused("Save").await;
    hand.key("Escape").await;
    cleared(&hand).await;
    // Another place that GTK scrolls to, and a box that it draws away from the page.
    let deep = button("Deep");
    let port = deep.ancestor(ScrolledWindow::static_type()).unwrap();
    let port = port.downcast::<ScrolledWindow>().unwrap();
    port.vadjustment().set_value(90.);
    hand.eventually(|_| native::aim::bounds(&deep).is_some_and(|b| b.y() == 184.))
        .await;
    at(&hand, 0., [40., 190.], &["click", "3"]).await;
    let deep = "page deep 40,190 40,190 2 2 0 mouse false false; ";
    logs(&hand, deep).await;
    at(&hand, 0., [310., 320.], &["click", "3"]).await;
    let fixed = "page fixed 310,320 310,320 2 2 0 mouse false false; ";
    logs(&hand, &format!("{deep}{fixed}")).await;
    cleared(&hand).await;
    // A field keeps its own menu.
    let note = labelled(hand.0.upcast_ref(), "note").unwrap();
    hand.click_in("3", &note, 0.5).await;
    hand.shows("Paste").await;
    hand.key("Escape").await;
    logs(&hand, "").await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_context_menu_says_how_it_was_asked_in_a_real_window() {
    let name =
        "contacts::tests::menus::seeded_a_context_menu_says_how_it_was_asked_in_a_real_window";
    in_window(name, contract::compile(MENUS).unwrap(), ask_for_menus());
}
