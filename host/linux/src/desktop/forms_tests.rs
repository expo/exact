use super::*;
use crate::desktop::layers::tests::{in_window, labelled, Hand};
use std::time::Duration;

const PAGE: &str = r#"component App:
  state rtl = true
  state level = 25
  state loud = true
  state size = "s"
  action turn:
    rtl = !rtl
  action slide(v: number):
    level = v
  action hear(v: bool):
    loud = v
  action pick(v: string):
    size = v
  view:
    column width=400 padding=20 gap=20:
      button "Turn" press=turn width=100
      column width=300 gap=20 align-items="center" direction=(rtl ? "rtl" : "ltr"):
        input type="range" min=0 max=100 step=25 value=level input=slide aria-label="Level" width=300 height=30
        progress value=0.25 aria-label="Load" width=300 height=20
        input type="checkbox" role="switch" checked=loud change=hear aria-label="Loud"
        select value=size change=pick aria-label="Size" width=120:
          option "Small" value="s"
          option "A size wider than its button" value="l"
      text `Level ${level} ${loud} ${size}`
"#;

/// The first part of `widget` with this name in GTK's style sheets.
fn part(widget: &Widget, name: &str) -> Option<Widget> {
    if widget.css_name() == name {
        return Some(widget.clone());
    }
    std::iter::successors(widget.first_child(), |w| w.next_sibling()).find_map(|w| part(&w, name))
}

/// The room to the left and to the right of `inner` in `outer`.
fn room(inner: &Widget, outer: &Widget) -> [f32; 2] {
    let b = inner.compute_bounds(outer).unwrap();
    [b.x(), outer.width() as f32 - b.x() - b.width()]
}

/// The left and right edge of `widget` in the window, also from the surface of a list.
fn edges(widget: &Widget) -> [f32; 2] {
    let native = widget.native().unwrap();
    let surface = native.surface().unwrap();
    let popup = surface.downcast_ref::<gdk::Popup>();
    let from = popup.map_or(0, |p| p.position_x()) as f32 + native.surface_transform().0 as f32;
    let b = widget.compute_bounds(&native).unwrap();
    [from + b.x(), from + b.x() + b.width()]
}

async fn until(what: &str, ready: impl Fn() -> bool) {
    for _ in 0..250 {
        if ready() {
            return;
        }
        glib::timeout_future(Duration::from_millis(20)).await;
    }
    panic!("{what}");
}

async fn use_turned_controls() {
    let hand = Hand::opened("Level 25 true s").await;
    let root: &Widget = hand.0.upcast_ref();
    let find = |name: &str| part(root, name).unwrap_or_else(|| panic!("no {name}"));
    let (scale, bar, switch, select) = (
        find("scale"),
        find("progressbar"),
        find("switch"),
        find("dropdown"),
    );
    let list = part(&select, "popover").unwrap();
    // Whether a part lies in the right half of its control.
    let right = |name: &str, control: &Widget| {
        let [before, after] = room(&part(control, name).unwrap(), control);
        before > after
    };
    let words = || labelled(&part(&select, "button").unwrap(), "Small").unwrap();
    for rtl in [true, false, true] {
        until("the controls turn", || {
            right("slider", &scale) == rtl
                && right("progress", &bar) == rtl
                && right("slider", &switch) != rtl
                && right("arrow", &select) != rtl
        })
        .await;
        assert_eq!(words().direction() == gtk4::TextDirection::Rtl, rtl);

        // The far end of the track from where the scale starts.
        let far = |part: f32| if rtl { 1. - part } else { part };
        hand.click_in("1", &scale, far(0.75)).await;
        hand.shows("Level 75 true s").await;
        hand.key(if rtl { "Left" } else { "Right" }).await;
        hand.shows("Level 100 true s").await;
        hand.click_in("1", &scale, far(0.25)).await;
        hand.shows("Level 25 true s").await;

        hand.click_in("1", &switch, 0.5).await;
        hand.shows("Level 25 false s").await;
        until("the knob moves", || right("slider", &switch) == rtl).await;
        hand.click_in("1", &switch, 0.5).await;
        hand.shows("Level 25 true s").await;

        hand.click_in("1", &select, 0.5).await;
        until("the list opens", || list.is_mapped()).await;
        let content = part(&list, "contents").unwrap();
        let name = "A size wider than its button";
        let row = labelled(&list, name).unwrap();
        assert_eq!(row.direction() == gtk4::TextDirection::Rtl, rtl);
        assert!(content.width() > select.width());
        let [open, shown] = [edges(&content), edges(&select)];
        let near = |a: f32, b: f32| (a - b).abs() <= 2.;
        assert_eq!(near(open[0], shown[0]), !rtl, "{open:?} {shown:?}");
        assert_eq!(near(open[1], shown[1]), rtl, "{open:?} {shown:?}");
        hand.key("Escape").await;
        until("the list closes", || !list.is_mapped()).await;
        hand.click("1", "Turn").await;
    }
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn controls_turn_with_the_page_in_a_real_window() {
    in_window(
        "forms::tests::controls_turn_with_the_page_in_a_real_window",
        contract::compile(PAGE).unwrap(),
        use_turned_controls(),
    );
}
