//! The player on the session's clock (LLP 1055.003).
use super::*;

#[test]
fn a_page_whose_boxes_only_rest_has_no_player() {
    let played = |style: &str| {
        let window = Window::open(&boxed(style).replace("    motion(\"box\", then=count)\n", ""));
        // The player holds the clock.
        Rc::strong_count(&window.now) == 2
    };
    assert!(played(r#"scale=2 transition="scale 1s""#));
    assert!(!played(r#"-exact-exit-animation="none""#));
    assert!(!played(r#"transform="skewX(5deg)" scale=(on ? 2 : 1)"#));
    assert!(!played(r#"scale=2 transition="none" animation="none""#));
}

#[test]
fn keyframes_start_at_a_time_of_the_session() {
    const NOTE: &str =
        r##"width=40 height=20 position="absolute" left=100 background-color="#ff0000""##;
    let page = format!(
        r##"keyframes pass:
  from translate="0px 0px"
  to translate="200px 0px"
component App:
  state shown = false
  state paused = false
  action show:
    shown = true
  action hold:
    paused = !paused
  view:
    column width=400 height=400 background-color="white":
      box {NOTE} top=50 -exact-animation-start-time=60000 animation=(paused ? "pass 2s linear both paused" : "pass 2s linear both")
      box {NOTE} top=200 -exact-animation-start-time=(shown ? 60250 : 60000) animation="pass 2s linear both"
      if shown:
        box {NOTE} top=100 -exact-animation-start-time=60000 animation="pass 2s linear both"
        box {NOTE} top=150 -exact-animation-start-time=60000 animation=(paused ? "pass 2s linear both" : "pass 2s linear both paused")
      button press=show testId="show" position="absolute" top=300 left=0 width=40 height=20:
        text "x"
      button press=hold testId="hold" position="absolute" top=300 left=50 width=40 height=20:
        text "x"
"##
    );
    let mut window = Window::open(&page);
    let at = |window: &Window| {
        let left = |y| window.row(y, |c| c == RED).map(|[left, _]| left);
        [60, 110, 160, 210].map(left)
    };
    window.now.set(58_000.);
    window.wait(FRAME);
    assert_eq!(at(&window), [Some(100), None, None, Some(100)]);
    // It sleeps until the start.
    assert_eq!(window.due(), Some(2000. - FRAME));
    // Turning animations off finishes a note even before its start.
    window.display.reduce_motion(true, false).unwrap();
    window.wait(FRAME);
    assert_eq!(at(&window)[0], Some(300));
    window.display.reduce_motion(false, false).unwrap();
    window.wait(2500. - 2. * FRAME);
    assert_eq!(at(&window), [Some(150), None, None, Some(150)]);
    // Nothing draws a frame until the press, which comes 250 ms later.
    window.now.set(window.now.get() + 250.);
    window.click("show");
    assert_eq!(at(&window), [Some(175), Some(175), Some(175), Some(150)]);
    window.wait(250.);
    assert_eq!(at(&window), [Some(200), Some(200), Some(175), Some(175)]);
    // The first pauses where it is, and the last meets the clock again.
    window.click("hold");
    assert_eq!(at(&window), [Some(200), Some(200), Some(200), Some(175)]);
    // Animations go off and return. The paused note is back in its place.
    window.display.reduce_motion(true, false).unwrap();
    window.wait(FRAME);
    assert_eq!(at(&window), [Some(300); 4]);
    window.display.reduce_motion(false, false).unwrap();
    window.wait(500. - FRAME);
    assert_eq!(at(&window), [Some(200), Some(250), Some(250), Some(225)]);
    window.click("hold");
    assert_eq!(at(&window), [Some(250), Some(250), Some(250), Some(225)]);
    // A minimized window shows the end, and on its return the place that the clock gives.
    window.display.reduce_motion(false, true).unwrap();
    window.wait(FRAME);
    assert_eq!(at(&window)[1], Some(300));
    window.display.reduce_motion(false, false).unwrap();
    window.wait(250. - FRAME);
    assert_eq!(at(&window), [Some(275), Some(275), Some(250), Some(250)]);
    window.wait(1000.);
    assert_eq!((at(&window)[1], window.due()), (Some(300), None));
}
