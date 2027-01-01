//! What a press and a hover reach: a child outside its button, the look of an element under a fixed
//! child, a second finger, a frame during a gesture, and a dialog that ignores the pointer.
use super::*;

const OUTSIDE: &str = r#"component App:
  state log = ""
  action hear(id: string):
    log = `${log}${id}; `
  view:
    column width=400 height=400:
      box position="relative" width=400 height=60:
        box position="absolute" left=120 top=0 width=100 height=60 pointerdown=hear("below"):
          text "Below"
        button press=hear("plain") appearance="none" padding=0 position="relative" width=100 height=60:
          text "Plain"
          box position="absolute" left=250 top=0 width=60 height=60:
            text "Out"
      box position="relative" width=400 height=60:
        box position="absolute" left=120 top=0 width=100 height=60 pointerdown=hear("under"):
          text "Under"
        button press=hear("framed") position="relative" width=100 height=60:
          text "Framed"
          box position="absolute" left=250 top=0 width=60 height=60:
            text "Off"
      text `Log ${log}.`
"#;

async fn use_outside() {
    let hand = Hand::opened("Plain").await;
    let mut log = String::new();
    for (words, heard) in [
        ("Plain", "plain; "),
        ("Out", "plain; "),
        ("Below", "below; "),
        ("Framed", "framed; "),
        ("Off", "framed; "),
        ("Under", "under; "),
    ] {
        hand.click("1", words).await;
        log += heard;
        logs(&hand, &log).await;
    }
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_button_leaves_the_way_to_its_child_free_in_a_real_window() {
    let name =
        "contacts::tests::rest::seeded_a_button_leaves_the_way_to_its_child_free_in_a_real_window";
    in_window(name, contract::compile(OUTSIDE).unwrap(), use_outside());
}

const LOOKS: &str = r##"component App:
  state n = 0
  action count:
    n = n + 1
  view:
    column width=400 height=400:
      view width=200 height=60 color="#0000ff":
        :hover:
          color="#ff0000"
        text "Outer"
        view width=100 height=30 color="#0000ff":
          :hover:
            color="#00ff00"
          :active:
            background-color="#000000"
          text "Inner"
          box position="fixed" left=250 top=200 width=60 height=40 pointerdown=count:
            text "Away" color="#112233"
      text `Count ${n}`
"##;

async fn use_looks() {
    let [red, green, blue] = ["#ff0000", "#00ff00", "#0000ff"];
    let hand = Hand::opened("Inner").await;
    let inks = async |step: &str, want: [&str; 2]| {
        let ink = |words| {
            let ink = labelled(hand.0.upcast_ref(), words).unwrap().color();
            let part = |v: f32| (v * 255.).round() as u8;
            format!(
                "#{:02x}{:02x}{:02x}",
                part(ink.red()),
                part(ink.green()),
                part(ink.blue())
            )
        };
        for _ in 0..100 {
            if ["Outer", "Inner"].map(ink) == want {
                return;
            }
            glib::timeout_future(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(["Outer", "Inner"].map(ink), want, "{step}");
    };
    for (step, place, want) in [
        ("nowhere", [350., 350.], [blue, blue]),
        ("the child", [270., 210.], [red, green]),
        ("the outer", [150., 50.], [red, blue]),
        ("the child again", [270., 210.], [red, green]),
        ("the inner", [80., 35.], [red, green]),
        ("the child from the inner", [270., 210.], [red, green]),
        ("away", [350., 350.], [blue, blue]),
    ] {
        at(&hand, 0., place, &[]).await;
        inks(step, want).await;
    }
    at(&hand, 0., [270., 210.], &["mousedown", "1"]).await;
    hand.shows("Count 1").await;
    // GTK draws the `:active` look from this state.
    let held = |words| {
        let element = labelled(hand.0.upcast_ref(), words).unwrap().parent();
        element
            .unwrap()
            .state_flags()
            .contains(gtk4::StateFlags::ACTIVE)
    };
    assert_eq!(["Outer", "Inner"].map(held), [true; 2]);
    hand.run(&["mouseup", "1"]).await;
    hand.eventually(|_| ["Outer", "Inner"].map(held) == [false; 2])
        .await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_an_element_looks_hovered_over_its_fixed_child_in_a_real_window() {
    let name = "contacts::tests::rest::seeded_an_element_looks_hovered_over_its_fixed_child_in_a_real_window";
    in_window(name, contract::compile(LOOKS).unwrap(), use_looks());
}

const FINGERS: &str = r#"component App:
  state log = ""
  action hear(what: string):
    log = `${log}${what}; `
  view:
    column width=400 height=400:
      box width=200 height=60 pointerdown=hear("down") pointerup=hear("up") pointercancel=hear("cancel"):
        text "Words"
      box width=200 height=60 pointerdown=hear("down") pointerup=hear("up") pointercancel=hear("cancel")
      text `Log ${log}.`
"#;

async fn use_fingers() {
    use gdk::EventType::{TouchBegin, TouchCancel, TouchEnd, TouchUpdate};
    let hand = Hand::opened("Words").await;
    let mut log = String::new();
    for place in [[10., 10.], [10., 80.]] {
        let beside = [place[0] + 100., place[1]];
        touch(&hand, TouchBegin, FINGER, place).await;
        touch(&hand, TouchBegin, FINGER + 1, beside).await;
        touch(&hand, TouchUpdate, FINGER + 1, beside).await;
        touch(&hand, TouchCancel, FINGER + 1, beside).await;
        touch(&hand, TouchBegin, FINGER + 2, beside).await;
        touch(&hand, TouchEnd, FINGER + 2, beside).await;
        log += "down; ";
        logs(&hand, &log).await;
        touch(&hand, TouchEnd, FINGER, place).await;
        log += "up; ";
        logs(&hand, &log).await;
        // The first finger itself can be taken away.
        touch(&hand, TouchBegin, FINGER, place).await;
        touch(&hand, TouchCancel, FINGER, place).await;
        log += "down; cancel; ";
        logs(&hand, &log).await;
    }
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_lost_second_finger_ends_no_press_in_a_real_window() {
    let name = "contacts::tests::rest::seeded_a_lost_second_finger_ends_no_press_in_a_real_window";
    in_window(name, contract::compile(FINGERS).unwrap(), use_fingers());
}

const REPAINTED: &str = r##"component App:
  state log = ""
  state held = false
  state turns = 0
  action grip:
    held = true
    turns = turns + 1
  action free:
    held = false
  action act(what: string):
    log = `${log}${what}; `
  action place(x: number, y: number, scale: number, vx: number, vy: number, vscale: number):
    log = `${log}photo; `
  view:
    column width=400 height=400:
      column width=300 height=40 background-color=(held ? "#ff0000" : "#0000ff") gesture="swipe(both, knee=40, commit=110)" swipeleft=act("left") swiperight=act("right") pointerdown=grip pointerup=free pointercancel=free
      column width=300 height=40 gesture="swipe(both, knee=40, commit=110)" swipeleft=act("left") swiperight=act("right"):
        box width=300 height=40 background-color=(held ? "#ff0000" : "#0000ff") pointerdown=grip pointerup=free pointercancel=free
      column width=300 height=40 pointerdown=grip pointerup=free pointercancel=free:
        column width=300 height=40 background-color=(held ? "#ff0000" : "#0000ff") gesture="photo-transform; tap(taps=2); simultaneous(0, 1)" transformrelease=place dblclick=act("twice")
      text `Turns ${turns}`
      text `Log ${log}.`
"##;

async fn use_repainted() {
    let hand = Hand::opened("Turns 0").await;
    let mut log = String::new();
    for (turn, (top, heard)) in [(0., "right; "), (40., "right; "), (80., "photo; ")]
        .into_iter()
        .enumerate()
    {
        at(&hand, top, [100., 20.], &["mousedown", "1"]).await;
        hand.shows(&format!("Turns {}", turn + 1)).await;
        for x in [106., 112., 130., 160., 190.] {
            at(&hand, top, [x, 20.], &[]).await;
        }
        hand.run(&["mouseup", "1"]).await;
        log += heard;
        logs(&hand, &log).await;
    }
    // A frame between two taps keeps the pair.
    at(&hand, 80., [100., 20.], &["click", "1"]).await;
    hand.shows("Turns 4").await;
    hand.run(&["click", "1"]).await;
    logs(&hand, &format!("{log}twice; ")).await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_gesture_outlives_a_frame_of_its_press_in_a_real_window() {
    let name =
        "contacts::tests::rest::seeded_a_gesture_outlives_a_frame_of_its_press_in_a_real_window";
    let plan = contract::compile(REPAINTED).unwrap();
    in_app(name, plan, use_repainted(), |app, plan| {
        start::show::<true, ()>(app, plan, LaunchUrl::default(), false, |_| Ok(()))
    });
}

const EMPTY: &str = r#"component App:
  state log = ""
  action hear(what: string):
    log = `${log}${what}; `
  view:
    column width=400 height=400:
      text "Page"
      button "Open" commandfor="card" command="show-modal" width=100 height=30
      text `Log ${log}.`
      dialog id="card" aria-label="Card" pointer-events="none" pointerdown=hear("down") pointerup=hear("up"):
        box width=200 height=60
        button "Close" pointer-events="auto" commandfor="card" command="close" width=100 height=40
"#;

async fn use_empty() {
    let hand = Hand::opened("Page").await;
    let open = labelled(hand.0.upcast_ref(), "Open").unwrap();
    assert!(open.parent().unwrap().activate());
    hand.shows("Close").await;
    let close = labelled(hand.0.upcast_ref(), "Close").unwrap();
    let close = close.ancestor(Button::static_type()).unwrap();
    while close.width() == 0 {
        glib::timeout_future(std::time::Duration::from_millis(20)).await;
    }
    let corner = native::aim::bounds(&close).unwrap();
    // The box above the button, and the empty place beside it.
    for [x, y] in [[20., -30.], [150., 20.]] {
        at(&hand, 0., [corner.x() + x, corner.y() + y], &["click", "1"]).await;
    }
    hand.click("1", "Close").await;
    logs(&hand, "down; up; ").await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_dialog_that_ignores_the_pointer_hears_nothing_of_its_empty_content_in_a_real_window() {
    let name = "contacts::tests::rest::seeded_a_dialog_that_ignores_the_pointer_hears_nothing_of_its_empty_content_in_a_real_window";
    in_window(name, contract::compile(EMPTY).unwrap(), use_empty());
}

const TEXTS: &str = r#"component App:
  state log = ""
  action act(what: string):
    log = `${log}${what}; `
  view:
    column width=400 height=400:
      column width=300 height=40 gesture="swipe(both, knee=40, commit=110)" swipeleft=act("left") swiperight=act("right"):
        text "Words in a row"
      scroll width=300 height=60:
        column width=300 height=600:
          text "Words in a scroller"
      text `Log ${log}.`
"#;

async fn use_texts() {
    use gdk::EventType::{TouchBegin, TouchEnd, TouchUpdate};
    let hand = Hand::opened("Words in a row").await;
    let row = labelled(hand.0.upcast_ref(), "Words in a row").unwrap();
    let corner = native::aim::bounds(&row).unwrap();
    let row = row.downcast::<Label>().unwrap();
    let [x, y] = [corner.x() + 5., corner.y() + 8.];
    at(&hand, 0., [x, y], &["mousedown", "1"]).await;
    for way in [2., 4., 8., 14., 30., 60., 90.] {
        at(&hand, 0., [x + way, y], &[]).await;
    }
    hand.run(&["mouseup", "1"]).await;
    logs(&hand, "right; ").await;
    assert_eq!(row.selection_bounds(), None);
    // A click still reaches the text.
    at(&hand, 0., [x, y], &["click", "--repeat", "2", "1"]).await;
    hand.eventually(|_| row.selection_bounds() == Some((0, 5)))
        .await;
    at(&hand, 0., [x + 60., y], &["click", "1"]).await;
    hand.eventually(|_| row.selection_bounds().is_none()).await;

    let inner = labelled(hand.0.upcast_ref(), "Words in a scroller").unwrap();
    let scroller = inner.ancestor(gtk4::ScrolledWindow::static_type()).unwrap();
    let scroller = scroller.downcast::<gtk4::ScrolledWindow>().unwrap();
    let corner = native::aim::bounds(&inner).unwrap();
    let [x, y] = [corner.x() + 5., corner.y() + 8.];
    touch(&hand, TouchBegin, FINGER, [x, y]).await;
    for way in [2., 5., 12., 20., 45.] {
        touch(&hand, TouchUpdate, FINGER, [x + 4., y - way]).await;
    }
    touch(&hand, TouchEnd, FINGER, [x + 4., y - 45.]).await;
    hand.eventually(|_| scroller.vadjustment().value() > 0.)
        .await;
    logs(&hand, "right; ").await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_gesture_and_a_scroller_take_a_drag_that_begins_on_text_in_a_real_window() {
    let name = "contacts::tests::rest::seeded_a_gesture_and_a_scroller_take_a_drag_that_begins_on_text_in_a_real_window";
    let plan = contract::compile(TEXTS).unwrap();
    in_app(name, plan, use_texts(), |app, plan| {
        start::show::<true, ()>(app, plan, LaunchUrl::default(), false, |_| Ok(()))
    });
}
