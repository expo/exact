//! A wheel and a touchpad over scrollers inside a page that scrolls, in a real window.
use super::keyed_tests::{port_of, press};
use super::*;
use crate::desktop::layers::tests::{in_window, xdotool, Hand};
use gtk4::EventControllerScroll;
use std::time::Duration;

/// Longer than the pause that ends the turns of a wheel.
const REST: Duration = Duration::from_millis(700);

const PAGE: &str = r#"component App
  view
    scroll width=390 height=400
      scroll height=150 flex-shrink=0
        column
          for n in range(20) key=n
            text `Note ${n}` height=30
      scroll height=100 flex-shrink=0 display="flex" flex-direction="row" overflow-x="scroll" overflow-y="hidden"
        for n in range(10) key=n
          view width=150 height="100%" flex-shrink=0
            text `Card ${n}`
      column height=3000 flex-shrink=0
        text "Tail"
"#;

struct Nested {
    hand: Hand,
    page: Adjustment,
    notes: ScrolledWindow,
    strip: ScrolledWindow,
}

impl Nested {
    async fn opened() -> Self {
        let hand = Hand::opened("Note 0").await;
        let [notes, strip] = ["Note 0", "Card 0"].map(|text| port_of(&hand, text));
        let page = notes.parent().unwrap();
        let page = page.ancestor(ScrolledWindow::static_type()).unwrap();
        let page = page.downcast::<ScrolledWindow>().unwrap().vadjustment();
        hand.eventually(|_| page.upper() > page.page_size() + 1000.)
            .await;
        Self {
            hand,
            page,
            notes,
            strip,
        }
    }

    /// Turn a wheel button over a scroller, and wait until nothing moves.
    async fn turn(&self, over: &ScrolledWindow, button: &str, times: &str) {
        let wheel = ["click", "--repeat", times, "--delay", "8", button];
        self.hand.over(over.upcast_ref(), 0.5, &wheel).await;
        glib::timeout_future(Duration::from_millis(150)).await;
    }

    fn end_of_notes(&self) -> f64 {
        let axis = self.notes.vadjustment();
        let end = axis.upper() - axis.page_size();
        assert!(end > 100.);
        end
    }
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_wheel_at_the_end_of_a_scroller_moves_the_page() {
    in_window(
        "scroll::wheel_tests::seeded_a_wheel_at_the_end_of_a_scroller_moves_the_page",
        contract::compile(PAGE).unwrap(),
        async {
            let all = Nested::opened().await;
            let (page, notes) = (&all.page, all.notes.vadjustment());
            // Turns without a pause stay with the notes, also past their end.
            all.turn(&all.notes, "5", "40").await;
            assert_eq!([notes.value(), page.value()], [all.end_of_notes(), 0.]);
            glib::timeout_future(REST).await;
            all.turn(&all.notes, "5", "1").await;
            let first = page.value();
            assert!(first > 0.);
            // The page now has the turns, also back over notes that could move that way.
            xdotool(&["click", "4"]).await;
            glib::timeout_future(Duration::from_millis(150)).await;
            assert_eq!([notes.value(), page.value()], [all.end_of_notes(), 0.]);
            glib::timeout_future(REST).await;
            all.turn(&all.notes, "4", "1").await;
            assert!(notes.value() < all.end_of_notes());
            assert_eq!(page.value(), 0.);
            all.hand.0.close();
        },
    );
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_contained_scroller_keeps_the_wheel() {
    let source = PAGE
        .replace("\n      ", "\n        ")
        .replace(
            "  view\n    scroll width=390 height=400\n",
            r#"  state edge = "auto"
  action contain
    edge = "contain"
  view
    column
      button "Contain" press=contain
      text edge
      scroll width=390 height=400
"#,
        )
        .replace("height=150", "height=150 overscroll-behavior-y=edge");
    in_window(
        "scroll::wheel_tests::seeded_a_contained_scroller_keeps_the_wheel",
        contract::compile(&source).unwrap(),
        async {
            let all = Nested::opened().await;
            let notes = all.notes.vadjustment();
            press(&all.hand, "Contain");
            all.hand.shows("contain").await;
            notes.set_value(all.end_of_notes());
            all.turn(&all.notes, "5", "3").await;
            assert_eq!([notes.value(), all.page.value()], [all.end_of_notes(), 0.]);
            // The strip beside it contains nothing.
            all.turn(&all.strip, "5", "3").await;
            assert!(all.page.value() > 0.);
            all.hand.0.close();
        },
    );
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_sideways_strip_takes_only_sideways_turns() {
    in_window(
        "scroll::wheel_tests::seeded_a_sideways_strip_takes_only_sideways_turns",
        contract::compile(PAGE).unwrap(),
        async {
            let all = Nested::opened().await;
            let (page, strip) = (&all.page, all.strip.hadjustment());
            all.turn(&all.strip, "7", "2").await;
            let across = strip.value();
            assert!(across > 0.);
            assert_eq!(page.value(), 0.);
            glib::timeout_future(REST).await;
            all.turn(&all.strip, "5", "2").await;
            assert_eq!(strip.value(), across);
            let down = page.value();
            assert!(down > 0.);
            glib::timeout_future(REST).await;
            // The page has no way to go sideways.
            all.turn(&all.strip, "7", "60").await;
            glib::timeout_future(REST).await;
            all.turn(&all.strip, "7", "3").await;
            assert_eq!(strip.value(), strip.upper() - strip.page_size());
            assert_eq!(page.value(), down);
            all.hand.0.close();
        },
    );
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_moved_pointer_or_a_modifier_ends_the_turns_of_a_wheel() {
    // The strip stays under the pointer when the page moves by one turn.
    let source = PAGE.replace("height=100 ", "height=200 ");
    in_window(
        "scroll::wheel_tests::seeded_a_moved_pointer_or_a_modifier_ends_the_turns_of_a_wheel",
        contract::compile(&source).unwrap(),
        async {
            let all = Nested::opened().await;
            let (page, strip) = (&all.page, all.strip.hadjustment());
            all.notes.vadjustment().set_value(all.end_of_notes());
            for (by, moves) in [("3", false), ("20", true)] {
                // The notes take the turn back and those that follow. One command, so that no
                // pause ends the gesture.
                let end = ["click", "4", "click", "--repeat", "5", "5"];
                let on = ["mousemove_relative", by, "0", "click", "5"];
                let turns = [&end[..], &on].concat();
                all.hand.over(all.notes.upcast_ref(), 0.5, &turns).await;
                glib::timeout_future(REST).await;
                assert_eq!(page.value() > 0., moves, "{by} pixels");
            }
            // Shift turns the wheel sideways, which is the strip's way.
            let shifted = ["click", "5", "keydown", "shift", "click", "5"];
            let turns = [&shifted[..], &["keyup", "shift"]].concat();
            all.hand.over(all.strip.upcast_ref(), 0.5, &turns).await;
            glib::timeout_future(REST).await;
            assert!(strip.value() > 0.);
            all.hand.0.close();
        },
    );
}

#[test]
#[ignore = "requires an isolated X11 display"]
fn seeded_a_short_scroll_by_reaches_the_next_stop() {
    let source = r#"component App
  action next
    scrollBy("pages", 100, 0)
  action back
    scrollBy("pages", -100, 0)
  action nudge
    scrollBy("loose", 20, 0)
  view
    column width=390
      button "Next" press=next
      button "Back" press=back
      button "Nudge" press=nudge
      scroll id="pages" height=100 display="flex" flex-direction="row" overflow-x="scroll" overflow-y="hidden" scroll-snap-type="x mandatory"
        for n in range(5) key=n
          view width="100%" height="100%" flex-shrink=0 scroll-snap-align="start"
            text `Page ${n}`
      scroll id="loose" height=100 display="flex" flex-direction="row" overflow-x="scroll" overflow-y="hidden" scroll-snap-type="x"
        for n in range(5) key=n
          view width="100%" height="100%" flex-shrink=0 scroll-snap-align="start"
            text `Loose ${n}`
"#;
    in_window(
        "scroll::wheel_tests::seeded_a_short_scroll_by_reaches_the_next_stop",
        contract::compile(source).unwrap(),
        async {
            let hand = Hand::opened("Page 0").await;
            let [pages, loose] = ["Page 0", "Loose 0"].map(|t| port_of(&hand, t).hadjustment());
            hand.eventually(|_| pages.upper() == 5. * 390.).await;
            for (button, at) in [("Next", 390.), ("Next", 780.), ("Back", 390.)] {
                press(&hand, button);
                // A swipe settles after it has been still, and the page must outlast that.
                glib::timeout_future(3 * crate::snap::QUIET).await;
                assert_eq!(pages.value(), at, "{button}");
            }
            // Without `mandatory` a short step stays where it was asked to go.
            press(&hand, "Nudge");
            glib::timeout_future(3 * crate::snap::QUIET).await;
            assert_eq!(loose.value(), 20.);
            hand.0.close();
        },
    );
}

/// Hand one signal of a touchpad to the scrollers under it as GTK does, on the way in and then on
/// the way out, until one takes it. `ports` is innermost first.
fn deliver(ports: &[ScrolledWindow], signal: &str, by: Option<f64>) {
    let on = |port: &ScrolledWindow, phase| {
        let mut wheels = super::wheel::wheels(port);
        wheels.find(|wheel| wheel.propagation_phase() == phase)
    };
    let inward = ports.iter().rev().filter_map(|port| on(port, Capture));
    let outward = ports.iter().filter_map(|port| on(port, Bubble));
    use gtk4::PropagationPhase::{Bubble, Capture};
    for wheel in inward
        .chain(outward)
        .collect::<Vec<EventControllerScroll>>()
    {
        match by {
            Some(by) => {
                if wheel.emit_by_name::<bool>(signal, &[&0f64, &by]) {
                    return;
                }
            }
            None if signal == "decelerate" => {
                wheel.emit_by_name::<()>(signal, &[&0f64, &0f64]);
            }
            None => wheel.emit_by_name::<()>(signal, &[]),
        }
    }
}

/// X11 has no touchpad without a device, so this sends GTK's own signals of one.
#[test]
#[ignore = "requires an isolated X11 display"]
fn seeded_a_swipe_stays_with_the_scroller_where_it_began() {
    use super::wheel::{Router, Step};
    in_window(
        "scroll::wheel_tests::seeded_a_swipe_stays_with_the_scroller_where_it_began",
        contract::compile(PAGE).unwrap(),
        async {
            let all = Nested::opened().await;
            let (page, notes) = (&all.page, all.notes.vadjustment());
            let around = all.notes.parent().unwrap();
            let around = around.ancestor(ScrolledWindow::static_type()).unwrap();
            let ports = [all.notes.clone(), around.downcast().unwrap()];
            let mut router = Router::default();
            let mut time = 0;
            let mut swipe = |rests: bool, by: f64, steps: u32| {
                // Fingers that rest first begin a swipe in every scroller.
                if rests {
                    deliver(&ports, "scroll-begin", None);
                }
                for step in 0..steps {
                    // A pause does not end it while the fingers stay down.
                    time += 600;
                    router.step(
                        &ports,
                        Step {
                            across: false,
                            forward: by > 0.,
                            swipe: true,
                            at: (100., 50.),
                            time,
                            modifiers: gdk::ModifierType::empty(),
                        },
                    );
                    if step == 0 && !rests {
                        deliver(&ports, "scroll-begin", None);
                    }
                    deliver(&ports, "scroll", Some(by));
                }
                // The window hears of the end first. Then every scroller must, to begin the next.
                router.end();
                let mut wheels = ports.iter().flat_map(super::wheel::wheels);
                assert!(wheels.all(|w| w.propagation_phase() != gtk4::PropagationPhase::None));
                deliver(&ports, "scroll-end", None);
                deliver(&ports, "decelerate", None);
            };
            for rests in [false, true] {
                notes.set_value(all.end_of_notes() - 20.);
                page.set_value(0.);
                swipe(rests, 1., 6);
                glib::timeout_future(REST).await;
                assert_eq!([notes.value(), page.value()], [all.end_of_notes(), 0.]);
                swipe(rests, 1., 4);
                glib::timeout_future(REST).await;
                assert_eq!(notes.value(), all.end_of_notes());
                assert!(page.value() > 0., "the next swipe is the page's");
                swipe(rests, -1., 3);
                assert!(notes.value() < all.end_of_notes());
            }
            all.hand.0.close();
        },
    );
}
