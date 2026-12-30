//! `scrollIntoView` with the key of a row in a real window (LLP 1070.000).
use super::*;
use crate::desktop::layers::{
    bounds,
    tests::{in_window, labelled, Hand},
};

/// The rows are taller than their estimate, and every third one more so.
const PAGE: &str = r#"component App
  state shown = false
  state heard = 0
  action moved(x: number, y: number)
    heard = heard + 1
  action start
    scrollIntoView("entries", "entry-30", block="start")
  action offset
    scrollIntoView("entries", "entry-20", block="end", offset=17)
  action center
    scrollIntoView("entries", "entry-45", block="center")
  action end
    scrollIntoView("entries", "entry-12", block="end")
  action near
    scrollIntoView("entries", "entry-13", block="nearest")
  action last
    scrollIntoView("entries", "entry-60", block="start")
  action enter
    scrollIntoView("entries", "entry-33", block="center")
    focus("field-33")
  action past
    scrollIntoView("entries", "entry-30", block="start")
    scrollBy("entries", 0, 25)
  action open
    shown = true
    scrollIntoView("late", "late-40", block="start")
    focus("late-field")
  view
    column width=300
      row
        button "Start" press=start
        button "Offset" press=offset
        button "Center" press=center
        button "End" press=end
        button "Near" press=near
      row
        button "Last" press=last
        button "Enter" press=enter
        button "Past" press=past
        button "Open" press=open
        text `Heard ${heard}`
      list id="entries" virtualized=true listStyle="none" height=240 estimated-item-height=30 HEARS
        for n in range(60).map(i => i + 1) key=`entry-${n}`
          row height=(n % 3 == 0 ? 70 : 40)
            text `Entry ${n}`
            if n == 33
              input value="Field" id="field-33" aria-label="Field" width=100
      if shown
        list id="late" virtualized=true listStyle="none" height=120 estimated-item-height=40 scroll-padding-top=15
          for n in range(60).map(i => i + 1) key=`late-${n}`
            row height=40
              text `Late ${n}`
              if n == 40
                input value="Late field" id="late-field" aria-label="Late field" width=100
"#;

/// Wait until a row rests at a distance below the top edge of its list.
pub(in crate::desktop) async fn rests(hand: &Hand, port: &ScrolledWindow, row: &str, place: i32) {
    let at = || {
        let label = labelled(port.upcast_ref(), row)?;
        Some(bounds(&label, &hand.0)?[1] - bounds(port.upcast_ref(), &hand.0)?[1])
    };
    let mut still = 0;
    for _ in 0..150 {
        glib::timeout_future(std::time::Duration::from_millis(20)).await;
        still = if at() == Some(place) { still + 1 } else { 0 };
        if still == 5 {
            return;
        }
    }
    let offset = port.vadjustment().value();
    panic!(
        "{row} is at {:?}, not {place}, with the list at {offset}",
        at()
    );
}

pub(in crate::desktop) fn press(hand: &Hand, text: &str) {
    let label = labelled(hand.0.upcast_ref(), text).unwrap();
    let button = label.ancestor(gtk4::Button::static_type()).unwrap();
    button.downcast::<gtk4::Button>().unwrap().emit_clicked();
}

/// The scroller around the element that says `text`.
pub(in crate::desktop) fn port_of(hand: &Hand, text: &str) -> ScrolledWindow {
    let row = labelled(hand.0.upcast_ref(), text).unwrap();
    let port = row.ancestor(ScrolledWindow::static_type()).unwrap();
    port.downcast::<ScrolledWindow>().unwrap()
}

async fn scroll_to_keys(hears: bool) {
    let hand = Hand::opened("Entry 1").await;
    let press = |text: &str| press(&hand, text);
    let port = |text: &str| port_of(&hand, text);
    let list = port("Entry 1");
    press("Start");
    rests(&hand, &list, "Entry 30", 0).await;
    assert!(list.vadjustment().value() > 0.);
    if hears {
        hand.shows("Heard 1").await;
    }
    press("Offset");
    rests(&hand, &list, "Entry 20", -17).await;
    press("Center");
    rests(&hand, &list, "Entry 45", (240 - 70) / 2).await;
    press("End");
    rests(&hand, &list, "Entry 12", 240 - 70).await;
    press("Near");
    rests(&hand, &list, "Entry 13", 240 - 40).await;
    // A row in view stays where a short scroll put it, which the engine may not have heard of.
    let axis = list.vadjustment();
    axis.set_value(axis.value() + 20.);
    press("Near");
    rests(&hand, &list, "Entry 13", 240 - 40 - 20).await;
    press("Start");
    rests(&hand, &list, "Entry 30", 0).await;
    axis.set_value(0.);
    rests(&hand, &list, "Entry 1", 0).await;
    press("Start");
    rests(&hand, &list, "Entry 30", 0).await;
    // The content ends before the last row reaches the top.
    press("Last");
    rests(&hand, &list, "Entry 60", 240 - 70).await;
    press("Enter");
    rests(&hand, &list, "Entry 33", (240 - 70) / 2).await;
    hand.focused("Field").await;
    // A later command of the same action moves on from the row.
    press("Past");
    rests(&hand, &list, "Entry 30", -25).await;
    // The turn that shows a list can also place it, and focus a field in the row.
    press("Open");
    hand.shows("Late 40").await;
    rests(&hand, &port("Late 40"), "Late 40", 15).await;
    hand.focused("Late field").await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_keyed_reveal_places_the_row() {
    in_window(
        "scroll::keyed_tests::seeded_a_keyed_reveal_places_the_row",
        contract::compile(&PAGE.replace("HEARS", "")).unwrap(),
        scroll_to_keys(false),
    );
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_keyed_reveal_tells_a_scroll_action_once() {
    in_window(
        "scroll::keyed_tests::seeded_a_keyed_reveal_tells_a_scroll_action_once",
        contract::compile(&PAGE.replace("HEARS", "scroll=moved")).unwrap(),
        scroll_to_keys(true),
    );
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_window_opens_at_a_row_with_the_focus() {
    let page = r#"component App
  task place key="once"
    change(start)
  action start
    scrollIntoView("entries", "entry-30", block="start")
    scrollBy("entries", 0, -25)
    focus("field")
  view
    column width=300
      text "Top"
      list id="entries" virtualized=true listStyle="none" height=240 estimated-item-height=30
        for n in range(60).map(i => i + 1) key=`entry-${n}`
          row height=(n % 3 == 0 ? 70 : 40)
            text `Entry ${n}`
            if n == 30
              input value="Field" id="field" aria-label="Field" width=100
"#;
    in_window(
        "scroll::keyed_tests::seeded_a_window_opens_at_a_row_with_the_focus",
        contract::compile(page).unwrap(),
        async {
            let hand = Hand::opened("Top").await;
            hand.shows("Entry 30").await;
            let port = port_of(&hand, "Entry 30");
            rests(&hand, &port, "Entry 30", 25).await;
            hand.focused("Field").await;
            hand.0.close();
        },
    );
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_an_element_reveal_follows_its_options() {
    let page = r#"component App
  action start
    scrollIntoView("target")
  action end
    scrollIntoView("target", block="end", inline="end")
  action center
    scrollIntoView("target", block="center", inline="center")
  action glide
    scrollIntoView("target", block="start", behavior="smooth")
  action turn
    scrollIntoView("target", block="end", behavior="smooth")
  view
    column width=300
      row
        button "Start" press=start
        button "End" press=end
        button "Center" press=center
        button "Glide" press=glide
        button "Turn" press=turn
      scroll height=200 width=300
        column width=900
          column height=600
          text "Target" id="target" height=40 width=100 margin-left=400
          column height=600
"#;
    in_window(
        "scroll::keyed_tests::seeded_an_element_reveal_follows_its_options",
        contract::compile(page).unwrap(),
        async {
            let hand = Hand::opened("Target").await;
            let port = port_of(&hand, "Target");
            let (down, across) = (port.vadjustment(), port.hadjustment());
            press(&hand, "Start");
            rests(&hand, &port, "Target", 0).await;
            assert_eq!(across.value(), 200., "the nearest edge");
            press(&hand, "End");
            rests(&hand, &port, "Target", 160).await;
            assert_eq!(across.value(), 200.);
            press(&hand, "Center");
            rests(&hand, &port, "Target", 80).await;
            assert_eq!(across.value(), 300.);
            let steps = Rc::new(Cell::new(0));
            let seen = steps.clone();
            down.connect_value_changed(move |_| seen.set(seen.get() + 1));
            down.set_value(0.);
            steps.set(0);
            press(&hand, "Glide");
            rests(&hand, &port, "Target", 0).await;
            assert!(steps.get() > 2, "{} steps", steps.get());
            // A second glide takes over from the first one on the way.
            down.set_value(0.);
            steps.set(0);
            press(&hand, "Glide");
            while steps.get() < 3 {
                glib::timeout_future(std::time::Duration::from_millis(5)).await;
            }
            press(&hand, "Turn");
            rests(&hand, &port, "Target", 160).await;
            // Without system animations a smooth reveal is one move.
            port.settings().set_gtk_enable_animations(false);
            down.set_value(0.);
            steps.set(0);
            press(&hand, "Glide");
            rests(&hand, &port, "Target", 0).await;
            assert_eq!(steps.get(), 1);
            hand.0.close();
        },
    );
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_reveal_in_a_right_to_left_scroller_starts_at_the_right() {
    let page = r#"component App
  action start
    scrollIntoView("target", inline="start")
  action end
    scrollIntoView("target", inline="end")
  action near
    scrollIntoView("target")
  view
    column width=300
      row
        button "Start" press=start
        button "End" press=end
        button "Near" press=near
      scroll height=100 width=200
        column width=1200
          scroll height=60 width=300 margin-left=250 direction="rtl"
            column width=900
              text "Target" id="target" height=40 width=100 margin-right=250
"#;
    in_window(
        "scroll::keyed_tests::seeded_a_reveal_in_a_right_to_left_scroller_starts_at_the_right",
        contract::compile(page).unwrap(),
        async {
            let hand = Hand::opened("Target").await;
            let inner = port_of(&hand, "Target");
            let outer = inner.parent().unwrap();
            let outer = outer.ancestor(ScrolledWindow::static_type());
            let outer = outer.and_downcast::<ScrolledWindow>().unwrap();
            let across = [inner.hadjustment(), outer.hadjustment()];
            let place = || [across[0].value(), across[1].value()];
            // The target is 550 from the left of 900, and the inner scroller 250 from the left.
            assert_eq!(place(), [600., 0.], "opens at the right end");
            for (command, rests) in [
                ("Near", [550., 150.]),
                ("Start", [350., 450.]),
                ("Near", [350., 450.]),
                ("End", [550., 150.]),
            ] {
                press(&hand, command);
                for _ in 0..50 {
                    glib::timeout_future(std::time::Duration::from_millis(20)).await;
                    if place() == rests {
                        break;
                    }
                }
                assert_eq!(place(), rests, "{command}");
            }
            hand.0.close();
        },
    );
}
