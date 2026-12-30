//! `elementsFromPoint` in a real window (LLP 1172.002 E7).
use super::super::layers::tests::{in_app, in_window, labelled, Hand};
use super::*;

const PAGE: &str = r#"component App:
  state seen = "Saw nothing"
  action look(id: string):
    let at = frame(id)
    seen = `Saw ${elementsFromPoint(at.x + 5, at.y + 5).join(" ")}`
  view:
    column id="page" width="100%" position="relative":
      view id="mark" position="absolute" right=0 top=0 width=80 height=40
      scroll id="feed" width=200 height=100:
        column id="first" height=80 flex-shrink=0
        column id="second" height=500 flex-shrink=0:
          text "Down"
          view id="pin" position="fixed" right=0 top=0 width=80 height=40
      scroll id="rail" width=200 height=40 overflow="auto":
        row width=1000 height=20 flex-shrink=0:
          column id="left" width=200 height=20 flex-shrink=0
          column id="right" width=800 height=20 flex-shrink=0:
            text "Across"
      view id="pile" position="relative" width=200 height=20:
        view id="high" z-index=2 position="absolute" top=0 left=0 width=50 height=20
        view id="low" position="absolute" top=0 left=0 width=50 height=20
      view id="frame" position="relative" overflow="hidden" width=100 height=40 border-width=10 border-style="solid":
        view id="wide" position="absolute" top=-10 left=-10 width=80 height=40
      button "Look pile" press=look("pile")
      button "Look frame" press=look("frame")
      button "Look feed" press=look("feed")
      button "Look rail" press=look("rail")
      button "Look mark" press=look("mark")
      text seen
"#;

async fn look_under_points() {
    let hand = Hand::opened("Look feed").await;
    // No event tells that the engine has heard of a movement, so ask until it has.
    let looks = async |id: &str, answer: &str| {
        for _ in 0..100 {
            let label = labelled(hand.0.upcast_ref(), &format!("Look {id}")).unwrap();
            let button = label.ancestor(gtk4::Button::static_type()).unwrap();
            button.downcast::<gtk4::Button>().unwrap().emit_clicked();
            glib::timeout_future(std::time::Duration::from_millis(20)).await;
            if labelled(hand.0.upcast_ref(), &format!("Saw {answer}")).is_some() {
                return;
            }
        }
        panic!("{id} never came to {answer}");
    };
    let port = |text: &str| {
        let inside = labelled(hand.0.upcast_ref(), text).unwrap();
        let port = inside.ancestor(ScrolledWindow::static_type()).unwrap();
        port.downcast::<ScrolledWindow>().unwrap()
    };
    looks("feed", "first feed page").await;
    looks("rail", "left rail page").await;
    looks("mark", "pin mark page").await;
    looks("pile", "high low pile page").await;
    // The border of a box does not show what the box clips.
    looks("frame", "frame page").await;
    port("Down").vadjustment().set_value(200.);
    port("Across").hadjustment().set_value(300.);
    looks("feed", "second feed page").await;
    looks("rail", "right rail page").await;
    looks("mark", "pin mark page").await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn a_point_finds_what_a_scroller_shows_there_and_a_fixed_box() {
    in_window(
        "scroll::point_tests::a_point_finds_what_a_scroller_shows_there_and_a_fixed_box",
        contract::compile(PAGE).unwrap(),
        look_under_points(),
    );
}

const TALL: &str = r#"component App:
  state seen = "Saw nothing"
  action look(e: MouseEvent):
    seen = `Saw ${elementsFromPoint(e.clientX, e.clientY).join(" ")}`
  action find(id: string):
    let at = frame(id)
    seen = `Found ${elementsFromPoint(at.x + 5, at.y + 5).join(" ")}`
  action ask:
    showModal("ask")
  view:
    column id="page" width="100%":
      text seen
      for n in range(30) key=n:
        button id=`row-${n}` press=look width=200 height=60:
          text `Row ${n}`
        if n == 20:
          button "Ask" press=ask
      view id="pin" position="fixed" right=0 bottom=0 width=80 height=40:
        button "Pin" press=look width=60 height=40
      dialog id="ask" aria-label="Ask" width=300 height=200:
        button "First" id="first" press=look height=40
        button "Second" id="second" press=find("second") height=40
"#;

async fn look_under_a_scrolled_page() {
    let hand = Hand::opened("Row 0").await;
    let row = labelled(hand.0.upcast_ref(), "Row 0").unwrap();
    let page = row.ancestor(ScrolledWindow::static_type()).unwrap();
    let page = page.downcast::<ScrolledWindow>().unwrap().vadjustment();
    hand.click("1", "Row 1").await;
    hand.shows("Saw row-1 page").await;
    page.set_value(180.);
    glib::timeout_future(std::time::Duration::from_millis(100)).await;
    assert_eq!(page.value(), 180.);
    // Row 4 is now where Row 1 was.
    hand.click("1", "Row 4").await;
    hand.shows("Saw row-4 page").await;
    hand.click("1", "Pin").await;
    hand.shows("Saw pin page").await;
    page.set_value(1000.);
    glib::timeout_future(std::time::Duration::from_millis(100)).await;
    hand.click("1", "Ask").await;
    hand.shows("Second").await;
    glib::timeout_future(std::time::Duration::from_millis(400)).await;
    hand.click("1", "Second").await;
    hand.shows("Found second ask").await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn a_point_finds_what_the_pointer_is_over_when_the_page_has_scrolled() {
    in_window(
        "scroll::point_tests::a_point_finds_what_the_pointer_is_over_when_the_page_has_scrolled",
        contract::compile(TALL).unwrap(),
        look_under_a_scrolled_page(),
    );
}

const OVER: &str = r#"component App:
  state seen = "Saw nothing"
  action look(id: string, e: MouseEvent):
    let at = frame(id)
    let inside = e.clientX >= at.x && e.clientX < at.x + at.width && e.clientY >= at.y && e.clientY < at.y + at.height
    seen = `Saw ${elementsFromPoint(e.clientX, e.clientY).join(" ")} ${inside ? "in" : "out"}`
  action ask:
    showModal("ask")
  view:
    column id="page" width="100%":
      text seen
      button "Low" id="low" press=look("low") width=80 height=40 margin-left=150 translate="100px 25%"
      button "Turned" id="turned" press=look("turned") width=120 height=40 margin-left=100 rotate="90deg" margin-top=60 margin-bottom=60
      button "Menu" popovertarget="menu" width=100 height=40
      button "Ask" press=ask width=100 height=40
      column id="menu" popover="auto" role="menu" position="absolute" width=160:
        button "Copy" id="copy" role="menuitem" press=look("copy") height=40
        button "Save" id="save" role="menuitem" press=look("save") height=40
      for n in range(20) key=n:
        button id=`row-${n}` press=look(`row-${n}`) width=200 height=60:
          text `Row ${n}`
      dialog id="ask" aria-label="Ask" width=300 height=200:
        button "First" id="first" press=look("first") height=40
        button "Second" id="second" press=look("second") height=40 margin-top=40
"#;

/// Scroll, and wait until the window has laid out what moved.
async fn scroll(axis: &gtk4::Adjustment, to: f64) {
    axis.set_value(to);
    glib::timeout_future(std::time::Duration::from_millis(100)).await;
    assert_eq!(axis.value(), to);
}

async fn look_at_what_is_over_the_page() {
    let hand = Hand::opened("Low").await;
    let row = labelled(hand.0.upcast_ref(), "Low").unwrap();
    let page = row.ancestor(ScrolledWindow::static_type()).unwrap();
    let page = page.downcast::<ScrolledWindow>().unwrap().vadjustment();
    // GTK draws and hits each of them where its transform puts it.
    hand.click("1", "Low").await;
    hand.shows("Saw low page in").await;
    hand.click("1", "Turned").await;
    hand.shows("Saw turned page in").await;
    // A row is under the end of the menu.
    for (id, found) in [("Copy", "copy menu page"), ("Save", "save menu row-0 page")] {
        hand.click("1", "Menu").await;
        hand.shows(id).await;
        hand.click("1", id).await;
        hand.shows(&format!("Saw {found} in")).await;
        hand.key("Escape").await;
    }
    scroll(&page, 180.).await;
    hand.click("1", "Row 1").await;
    hand.shows("Saw row-1 page in").await;
    hand.0.close();
}

async fn look_in_a_dialog() {
    let hand = Hand::opened("Low").await;
    hand.click("1", "Ask").await;
    for id in ["First", "Second"] {
        hand.shows(id).await;
        hand.click("1", id).await;
        let id = id.to_lowercase();
        hand.shows(&format!("Saw {id} ask in")).await;
    }
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn a_point_and_a_frame_agree_with_the_window_in_a_dialog() {
    in_window(
        "scroll::point_tests::a_point_and_a_frame_agree_with_the_window_in_a_dialog",
        contract::compile(OVER).unwrap(),
        look_in_a_dialog(),
    );
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn a_point_and_a_frame_agree_with_the_window_in_menus_and_moved_boxes() {
    in_app(
        "scroll::point_tests::a_point_and_a_frame_agree_with_the_window_in_menus_and_moved_boxes",
        contract::compile(OVER).unwrap(),
        look_at_what_is_over_the_page(),
        |app, plan| start::show::<true, ()>(app, plan, LaunchUrl::default(), false, |_| Ok(())),
    );
}

const QUIET: &str = r#"component App:
  state seen = "Saw nothing"
  action measure:
    seen = `At ${round(frame("deep").y)}`
  view:
    column width="100%":
      scroll width=200 height=300 flex-shrink=0:
        column height=180 flex-shrink=0
        button "Deep" id="deep" press=measure width=100 height=40 flex-shrink=0
        column height=400 flex-shrink=0
      text seen
      text "End" margin-top=2000
"#;

async fn measure_after_quiet_scrolls() {
    let hand = Hand::opened("Deep").await;
    let [port, page] = ["Deep", "Saw nothing"].map(|text| {
        let inside = labelled(hand.0.upcast_ref(), text).unwrap();
        let port = inside.ancestor(ScrolledWindow::static_type()).unwrap();
        port.downcast::<ScrolledWindow>().unwrap().vadjustment()
    });
    hand.click("1", "Deep").await;
    hand.shows("At 180").await;
    scroll(&port, 30.).await;
    hand.click("1", "Deep").await;
    hand.shows("At 150").await;
    scroll(&page, 100.).await;
    hand.click("1", "Deep").await;
    hand.shows("At 50").await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn a_frame_follows_scrolls_that_no_handler_hears() {
    in_window(
        "scroll::point_tests::a_frame_follows_scrolls_that_no_handler_hears",
        contract::compile(QUIET).unwrap(),
        measure_after_quiet_scrolls(),
    );
}
