//! `position="fixed"` in a real window.
use super::*;
use crate::desktop::layers::{
    bounds,
    tests::{in_window, labelled, Hand},
};
use std::time::Duration;

const PAGE: &str = r##"component App
  state picked = -1
  action pick(n: number)
    picked = n
  view
    column width="100%"
      scroll width="100%" height=200
        column width="100%"
          for n in range(40) key=n
            button press=pick(n) width="100%" height=60
              text `Row ${n}`
          view position="fixed" right=20 bottom=10 width=80 height=40 background-color="#aa0000"
            button "Add" press=pick(100) width=60 height=40
      text (picked == 100 ? "Added" : `Picked ${picked}`)
      view width="100%" height=900 background-color="#eeeeee"
"##;

fn axes(window: &Window) -> [Adjustment; 2] {
    let add = labelled(window.upcast_ref(), "Row 0").unwrap();
    let port = |w: &Widget| {
        w.ancestor(ScrolledWindow::static_type())
            .and_downcast::<ScrolledWindow>()
            .unwrap()
    };
    let list = port(&add);
    let page = port(&list.parent().unwrap());
    [list, page].map(|port| port.vadjustment())
}

async fn use_a_fixed_button() {
    let hand = Hand::opened("Row 0").await;
    let settle = || glib::timeout_future(Duration::from_millis(300));
    let place = || bounds(&labelled(hand.0.upcast_ref(), "Add").unwrap(), &hand.0).unwrap();
    settle().await;
    let start = place();
    let [list, page] = axes(&hand.0);
    // The page is as tall as its content, which a box fixed below it cannot extend.
    let extent = page.upper();
    list.set_value(600.);
    settle().await;
    assert_eq!(place(), start);
    hand.click("1", "Add").await;
    hand.shows("Added").await;
    assert_eq!(place(), start);
    hand.click("1", "Row 11").await;
    hand.shows("Picked 11").await;
    page.set_value(60.);
    settle().await;
    assert_eq!(place(), start);
    // A revision that arrives while the page is scrolled keeps it there.
    hand.click("1", "Add").await;
    hand.shows("Added").await;
    settle().await;
    assert_eq!((place(), page.upper()), (start, extent));
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_fixed_button_stays_while_its_list_and_its_page_scroll() {
    in_window(
        "scroll::fixed_tests::seeded_a_fixed_button_stays_while_its_list_and_its_page_scroll",
        contract::compile(PAGE).unwrap(),
        use_a_fixed_button(),
    );
}
