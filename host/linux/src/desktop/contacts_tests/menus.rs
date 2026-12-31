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
    glib::timeout_future(std::time::Duration::from_millis(1000)).await;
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
    cleared(&hand).await;
    // A key asks at the middle of what shows of the button.
    assert!(button("Deep").grab_focus());
    port.vadjustment().set_value(120.);
    hand.eventually(|_| native::aim::bounds(&button("Deep")).is_some_and(|b| b.y() == 154.))
        .await;
    hand.key("Menu").await;
    logs(&hand, "page deep 50,184 50,184 -1 0 0 mouse false false; ").await;
    cleared(&hand).await;
    at(&hand, 0., [310., 320.], &["click", "3"]).await;
    let fixed = "page fixed 310,320 310,320 2 2 0 mouse false false; ";
    logs(&hand, fixed).await;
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

// GTK holds for half a second, so a menu would come before these gestures.
const HELD: &str = r#"component App:
  state log = ""
  action ask(what: string, e: PointerEvent):
    log = `${log}${what} ${e.pointerType}; `
  action hold(what: string):
    log = `${log}hold ${what}; `
  action pan(vx: number, vy: number):
    log = log
  action clear:
    log = ""
  view:
    column width=400 height=600 contextmenu=ask("page"):
      column width=200 height=60 gesture="long-press(duration=0.7); pan; sequence(0, 1)" longpress=hold("row") panrelease=pan:
        text "Row"
      column width=200 height=60 gesture="long-press(duration=0.7); pan; sequence(0, 1)" longpress=hold("both") panrelease=pan contextmenu=ask("both"):
        text "Both"
      column width=200 height=60 gesture="long-press(duration=0.7); pan; sequence(0, 1)" longpress=hold("outer") panrelease=pan:
        box width=100 height=40 contextmenu=ask("inner")
      column width=200 height=60 gesture="long-press(duration=0.7); pan; sequence(0, 1)" longpress=hold("card") panrelease=pan:
        text "Card"
        box position="fixed" top=300 left=300 width=60 height=60:
          text "Fixed"
      column position="fixed" top=400 left=200 width=100 height=60 gesture="long-press(duration=0.7); pan; sequence(0, 1)" longpress=hold("away") panrelease=pan:
        text "Away"
      button "Clear" press=clear width=100 height=30
      text `Log ${log}.`
"#;

async fn hold_where_a_gesture_does() {
    let hand = Hand::opened("Row").await;
    for (place, said) in [
        ([150., 30.], "hold row; "),
        ([150., 90.], "hold both; "),
        ([50., 140.], "hold outer; "),
        // GTK gives the card no finger that is on its fixed box.
        ([330., 350.], "page touch; "),
        ([280., 430.], "hold away; "),
    ] {
        holds(&hand, place).await;
        logs(&hand, said).await;
        cleared(&hand).await;
    }
    // A right click does not wait, so it still asks.
    at(&hand, 0., [50., 140.], &["click", "3"]).await;
    logs(&hand, "inner mouse; ").await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_context_menu_says_nothing_where_a_gesture_holds() {
    let name = "contacts::tests::menus::seeded_a_context_menu_says_nothing_where_a_gesture_holds";
    let plan = contract::compile(HELD).unwrap();
    in_app(name, plan, hold_where_a_gesture_does(), |app, plan| {
        start::show::<true, ()>(app, plan, LaunchUrl::default(), false, |_| Ok(()))
    });
}

const CARD: &str = r#"component App:
  state log = ""
  action ask(e: PointerEvent):
    log = `${e.target} ${round(e.offsetX)},${round(e.offsetY)} ${e.button}`
  view:
    column width=400 height=600:
      button "Open" commandfor="card" command="show-modal"
      dialog id="card" aria-label="Card" width=200 height=100 padding=0 border-width=0 contextmenu=ask:
        text `Log ${log}.`
"#;

async fn ask_a_dialog() {
    let hand = Hand::opened("Open").await;
    hand.click_in("1", &labelled(hand.0.upcast_ref(), "Open").unwrap(), 0.5)
        .await;
    hand.shows("Log .").await;
    hand.key("Menu").await;
    hand.shows("Log card 100,50 -1.").await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_context_menu_says_the_middle_of_a_dialog_with_the_focus() {
    let name =
        "contacts::tests::menus::seeded_a_context_menu_says_the_middle_of_a_dialog_with_the_focus";
    in_window(name, contract::compile(CARD).unwrap(), ask_a_dialog());
}

// The action reads no `target`, so only GTK knows where the scroller is.
const PINNED: &str = r#"component App:
  state log = ""
  action ask(e: PointerEvent):
    log = `${log}${round(e.offsetX)},${round(e.offsetY)}; `
  action clear:
    log = ""
  view:
    column width=400 height=600:
      scroll width=200 height=60:
        column height=300:
          button "Deep" width=100 height=40 margin-top=100
          column width=100 height=60 contextmenu=ask:
            box position="fixed" top=300 left=300 width=60 height=60 contextPopover="actions":
              row width=30 height=30 contextPopover="actions"
            box position="fixed" top=300 left=200 width=60 height=60
      button "Clear" press=clear width=100 height=30
      text `Log ${log}.`
      column id="actions" popover="auto" role="menu" position="absolute":
        button "Save" role="menuitem"
"#;

async fn ask_pinned_boxes() {
    let hand = Hand::opened("Deep").await;
    let deep = labelled(hand.0.upcast_ref(), "Deep").unwrap();
    let port = deep.ancestor(ScrolledWindow::static_type()).unwrap();
    let port = port.downcast::<ScrolledWindow>().unwrap();
    port.vadjustment().set_value(120.);
    hand.eventually(|_| native::aim::bounds(&deep).is_some_and(|b| b.y() < 0.))
        .await;
    // The element with the action starts at 140 in the scroller.
    for (place, said, named) in [
        ([350., 350.], "350,330; ", true),
        ([310., 320.], "310,300; ", true),
        ([250., 350.], "250,330; ", false),
    ] {
        at(&hand, 0., place, &["click", "3"]).await;
        logs(&hand, said).await;
        if named {
            hand.focused("Save").await;
            hand.key("Escape").await;
        }
        cleared(&hand).await;
    }
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_context_menu_says_the_place_in_the_element_around_a_fixed_box() {
    let name =
        "contacts::tests::menus::seeded_a_context_menu_says_the_place_in_the_element_around_a_fixed_box";
    in_window(name, contract::compile(PINNED).unwrap(), ask_pinned_boxes());
}
