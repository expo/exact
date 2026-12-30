//! Which element hears the pointer where boxes overlap or lie apart. Chromium gives the same logs
//! for the same mouse.
use super::*;

const AROUND: &str = r#"component App:
  state log = ""
  action hear(what: string, e: PointerEvent):
    log = `${log}${what} ${e.target} ${e.offsetX < 0 ? "before" : "in"}; `
  action ask:
    preventDefault()
    log = `${log}menu; `
  action over(on: bool):
    log = `${log}${on ? "over" : "out"}; `
  view:
    column id="page" width=400 height=400 pointerdown=hear("press"):
      text "Page"
      text `Log ${log}.`
      button "Open" commandfor="card" command="show-modal" width=100 height=30
      dialog id="card" aria-label="Card" pointerdown=hear("down") pointerup=hear("up") contextmenu=ask hover=over:
        text "Inside" width=200 height=40
        button "Close" commandfor="card" command="close"
"#;

async fn use_around() {
    let hand = Hand::opened("Page").await;
    let open = labelled(hand.0.upcast_ref(), "Open").unwrap();
    assert!(open.parent().unwrap().activate());
    // The backdrop, the edge of the card and its content are one element.
    hand.shows("Inside").await;
    let words = labelled(hand.0.upcast_ref(), "Inside").unwrap();
    // GTK shows the dialog before it lays it out.
    while words.width() == 0 {
        glib::timeout_future(std::time::Duration::from_millis(20)).await;
    }
    let inside = native::aim::bounds(&words).unwrap();
    let [x, y] = [inside.x(), inside.y() + 5.];
    at(&hand, 0., [5., 5.], &["click", "1"]).await;
    at(&hand, 0., [x - 6., y], &["click", "1"]).await;
    at(&hand, 0., [x + 5., y], &["click", "1"]).await;
    at(&hand, 0., [5., 5.], &["click", "3"]).await;
    let edges = "down card before; up card before; ".repeat(2);
    let mut log = format!("over; {edges}down card in; up card in; menu; ");
    logs(&hand, &log).await;
    // A button in the dialog keeps its press.
    hand.click("1", "Close").await;
    log += "down card in; up card in; out; ";
    logs(&hand, &log).await;
    // The page has its pointer back.
    hand.click("1", "Page").await;
    logs(&hand, &format!("{log}press page in; ")).await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_dialog_hears_its_backdrop_and_its_edge_in_a_real_window() {
    let name =
        "contacts::tests::areas::seeded_a_dialog_hears_its_backdrop_and_its_edge_in_a_real_window";
    in_window(name, contract::compile(AROUND).unwrap(), use_around());
}

const APART: &str = r#"component App:
  state log = ""
  action over(id: string, on: bool):
    log = `${log}${id}:${on ? "in" : "out"}; `
  action move(e: PointerEvent):
    log = `${log}${round(e.movementX)},${round(e.movementY)}; `
  action clear:
    log = ""
  view:
    column width=400 height=400:
      box width=200 height=60 hover=over("around"):
        box width=200 height=60 hover=over("box"):
          text "Box"
          box position="fixed" left=200 top=0 width=60 height=60:
            text "Near"
          box position="fixed" left=200 top=200 width=60 height=60:
            text "Far"
      box width=200 height=60 pointermove=move:
        text "Trail"
        box position="fixed" left=200 top=60 width=60 height=60
      button "Clear" press=clear width=100 height=30
      text `Log ${log}.`
"#;

async fn use_hovers() {
    let hand = Hand::opened("Box").await;
    let mut log = String::new();
    for (place, crossed) in [
        ([180., 20.], "around:in; box:in; "),
        ([210., 25.], ""),
        ([190., 20.], ""),
        ([350., 300.], "box:out; around:out; "),
        ([230., 230.], "around:in; box:in; "),
        ([210., 25.], ""),
        ([350., 300.], "box:out; around:out; "),
    ] {
        at(&hand, 0., place, &[]).await;
        log += crossed;
        logs(&hand, &log).await;
    }
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_box_counts_the_pointer_over_its_fixed_children_in_a_real_window() {
    let name =
        "contacts::tests::areas::seeded_a_box_counts_the_pointer_over_its_fixed_children_in_a_real_window";
    in_window(name, contract::compile(APART).unwrap(), use_hovers());
}

async fn use_trail() {
    const TRAIL: f32 = 60.;
    let hand = Hand::opened("Box").await;
    at(&hand, TRAIL, [180., 20.], &[]).await;
    logs(&hand, "0,0; ").await;
    cleared(&hand).await;
    at(&hand, TRAIL, [180., 20.], &[]).await;
    let mut log = "0,0; ".to_owned();
    logs(&hand, &log).await;
    for (place, moved) in [
        ([210., 25.], "30,5; "),
        ([215., 25.], "5,0; "),
        ([150., 20.], "-65,-5; "),
    ] {
        at(&hand, TRAIL, place, &[]).await;
        log += moved;
        logs(&hand, &log).await;
    }
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_move_to_a_fixed_child_has_its_length_in_a_real_window() {
    let name =
        "contacts::tests::areas::seeded_a_move_to_a_fixed_child_has_its_length_in_a_real_window";
    in_window(name, contract::compile(APART).unwrap(), use_trail());
}

const EMPTY: &str = r#"component App:
  state log = ""
  action over(on: bool):
    log = `${log}${on ? "in" : "out"}; `
  view:
    column width=400 height=400:
      text "Page"
      box width=0 height=0 overflow="hidden" hover=over:
        box position="fixed" left=200 top=0 width=60 height=60:
          text "Out"
      text `Log ${log}.`
"#;

async fn use_empty() {
    let hand = Hand::opened("Page").await;
    for (place, log) in [([230., 30.], "in; "), ([350., 300.], "in; out; ")] {
        at(&hand, 0., place, &[]).await;
        logs(&hand, log).await;
    }
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_an_empty_box_counts_the_pointer_over_its_fixed_child_in_a_real_window() {
    let name =
        "contacts::tests::areas::seeded_an_empty_box_counts_the_pointer_over_its_fixed_child_in_a_real_window";
    in_window(name, contract::compile(EMPTY).unwrap(), use_empty());
}

const BETWEEN: &str = r#"component App:
  state log = ""
  action down(id: string):
    log = `${log}${id}; `
  view:
    column width=400 height=300:
      box position="relative" width=400 height=60:
        box position="absolute" left=100 top=0 width=100 height=60 pointerdown=down("below"):
          text "Below"
        box position="relative" width=80 height=60 transform="translateX(10px)" pointerdown=down("moved"):
          text "Moved"
          box position="absolute" left=250 top=0 width=50 height=60:
            text "Out"
      text `Log ${log}.`
"#;

async fn use_between() {
    let hand = Hand::opened("Moved").await;
    for word in ["Moved", "Out", "Below"] {
        hand.click("1", word).await;
    }
    logs(&hand, "moved; moved; below; ").await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_moved_box_leaves_the_way_to_its_child_free_in_a_real_window() {
    let name =
        "contacts::tests::areas::seeded_a_moved_box_leaves_the_way_to_its_child_free_in_a_real_window";
    in_window(name, contract::compile(BETWEEN).unwrap(), use_between());
}

const WORDS: &str = r#"component App:
  state log = ""
  action hear(what: string):
    log = `${log}${what}; `
  action move(e: PointerEvent):
    if e.buttons == 1:
      log = `${log}move; `
  view:
    column width=400 height=300:
      text "Alone in its element" pointerdown=hear("down") pointerup=hear("up") pointercancel=hear("cancel")
      box pointerdown=hear("down") pointerup=hear("up") pointercancel=hear("cancel"):
        text "Within a box"
      box pointerdown=hear("down") pointermove=move pointerup=hear("up") pointercancel=hear("cancel"):
        text "Dragged with it"
      text `Log ${log}.`
"#;

async fn use_words() {
    let hand = Hand::opened("Within a box").await;
    let mut log = String::new();
    for (words, heard, selects) in [
        ("Alone in its element", "down; up; ", true),
        ("Within a box", "down; up; ", true),
        ("Dragged with it", "down; move; up; ", false),
    ] {
        let label = labelled(hand.0.upcast_ref(), words).unwrap();
        let corner = native::aim::bounds(&label).unwrap();
        let place = |across| [corner.x() + across, corner.y() + 8.];
        at(&hand, 0., place(5.), &["mousedown", "1"]).await;
        at(&hand, 0., place(60.), &["mouseup", "1"]).await;
        log += heard;
        logs(&hand, &log).await;
        // An element that hears a drag takes it from the text.
        let label = label.downcast::<Label>().unwrap();
        assert_eq!(label.selection_bounds().is_some(), selects, "{words}");
    }
    // A drag from a selected word stays with the element too.
    hand.click("1", "Dragged with it").await;
    log += "down; up; ";
    let label = labelled(hand.0.upcast_ref(), "Dragged with it").unwrap();
    label.downcast_ref::<Label>().unwrap().select_region(0, -1);
    let corner = native::aim::bounds(&label).unwrap();
    let [x, y] = [corner.x(), corner.y() + 8.];
    at(&hand, 0., [x + 5., y], &["mousedown", "1"]).await;
    for (across, heard) in [(40., "down; move; "), (60., "move; ")] {
        at(&hand, 0., [x + across, y], &[]).await;
        log += heard;
        logs(&hand, &log).await;
    }
    hand.run(&["mouseup", "1"]).await;
    log += "up; ";
    logs(&hand, &log).await;
    // So does a finger on the text.
    let words = labelled(hand.0.upcast_ref(), "Within a box").unwrap();
    let corner = native::aim::bounds(&words).unwrap();
    swipes(&hand, [corner.x() + 5., corner.y() + 8.]).await;
    logs(&hand, &format!("{log}down; up; ")).await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_text_that_is_selected_ends_no_press_in_a_real_window() {
    let name =
        "contacts::tests::areas::seeded_text_that_is_selected_ends_no_press_in_a_real_window";
    in_window(name, contract::compile(WORDS).unwrap(), use_words());
}

/// The rows with a `gesture` hear no `pointerdown`, because a new frame ends a swipe.
const TAKEN: &str = r#"component App:
  state log = ""
  action hear(what: string):
    log = `${log}${what}; `
  action act:
    log = `${log}swiped; `
  view:
    column width=400 height=400:
      scroll width=300 height=60:
        column width=300 height=600:
          text "illillillillill" pointerup=hear("up") pointercancel=hear("cancel")
      scroll width=300 height=60:
        column width=300 height=600:
          box pointerup=hear("up") pointercancel=hear("cancel"):
            text "lilillilillili"
      column width=300 height=40 gesture="swipe(both, knee=40, commit=110)" swipeleft=act swiperight=act:
        text "liilliilliilliill" pointerup=hear("up") pointercancel=hear("cancel")
      column width=300 height=40 gesture="swipe(both, knee=40, commit=110)" swipeleft=act swiperight=act:
        box pointerup=hear("up") pointercancel=hear("cancel"):
          text "iilliilliilliilli"
      text `Log ${log}.`
"#;

/// The letters are so narrow that the text selects one before the scroller or the swipe takes the
/// drag. From GTK 4.22 that keeps both from it.
async fn use_taken() {
    let hand = Hand::opened("illillillillill").await;
    let mut log = String::new();
    for (words, scrolls) in [
        ("illillillillill", true),
        ("lilillilillili", true),
        ("liilliilliilliill", false),
        ("iilliilliilliilli", false),
    ] {
        let label = labelled(hand.0.upcast_ref(), words).unwrap();
        let corner = native::aim::bounds(&label).unwrap();
        let label = label.downcast::<Label>().unwrap();
        let [x, y] = [corner.x() + 5., corner.y() + 8.];
        if scrolls {
            let ways = [[4., -6.], [4., -12.], [4., -20.], [4., -45.]];
            drags(&hand, [x, y], &ways).await;
        } else {
            at(&hand, 0., [x, y], &["mousedown", "1"]).await;
            // The swipe takes a longer step at once.
            for way in [1., 2., 3., 4.] {
                at(&hand, 0., [x + way, y], &[]).await;
                glib::timeout_future(std::time::Duration::from_millis(50)).await;
            }
            at(&hand, 0., [x + 60., y], &[]).await;
            at(&hand, 0., [x + 80., y], &["mouseup", "1"]).await;
        }
        let (_, end) = label.selection_bounds().expect(words);
        let taken = match scrolls {
            true => scrolled(&hand, [x, y]) > 0.,
            false => end < words.len() as i32,
        };
        assert!(taken || gtk4::minor_version() >= 22, "{words}");
        log += if taken { "cancel; " } else { "up; " };
        logs(&hand, &log).await;
    }
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_text_ends_the_press_that_another_takes_in_a_real_window() {
    let name =
        "contacts::tests::areas::seeded_text_ends_the_press_that_another_takes_in_a_real_window";
    let plan = contract::compile(TAKEN).unwrap();
    // A `gesture` needs a presenter with motion.
    in_app(name, plan, use_taken(), |app, plan| {
        start::show::<true, ()>(app, plan, LaunchUrl::default(), false, |_| Ok(()))
    });
}
