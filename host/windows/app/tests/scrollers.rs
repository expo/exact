//! `scrollBy` and `scrollMetrics` on Windows (LLP 1172.002 E7).
#![cfg(feature = "standard")]
mod support;
use exact_windows::{Display, Input};
use exact_windows_app::Standard;
use support::*;

const PAGE: &str = r#"routes nav:
  home "/":
    next "/next"
component App:
  state seen = "Unread"
  state rows = 10
  action look(id: string):
    seen = (match scrollMetrics(id) { case some(m) => `${m.scrollLeft},${m.scrollTop} ${m.scrollWidth}x${m.scrollHeight} ${m.clientWidth}x${m.clientHeight}`, case none => "none" })
  action by(id: string, x: number, y: number):
    scrollBy(id, x, y)
  action page(y: number):
    scrollBy(0, y)
  action twice:
    scrollBy("feed", 0, 30)
    scrollBy("feed", 0, 30)
  action grow:
    rows = 20
  action deeper:
    nav = push(nav, "/next")
  view:
    main navigationKey=`${top(nav).id}` width="100%" height="100%":
      for e in stack(nav) key=e.id:
        column navigationKey=`${e.id}` position="absolute" inset=0:
          row:
            button "a" press=look("feed") testId=`look-feed-${e.name}`
            button "b" press=look("inner") testId="look-inner"
            button "c" press=look("rail") testId="look-rail"
            button "d" press=look("rows") testId="look-rows"
            button "e" press=look("title") testId="look-title"
          row:
            button "f" press=page(120) testId=`page-${e.name}`
            button "g" press=page(-90000) testId="page-up"
            button "h" press=by("feed", 0, 90000) testId="feed-end"
            button "i" press=twice testId="twice"
            button "j" press=by("rail", 60, 0) testId="rail-by"
            button "n" press=by("rail", 10, 0) testId="rail-nudge"
            button "o" press=by("near", 10, 0) testId="near-nudge"
            button "p" press=by("near", 75, 0) testId="near-by"
            button "q" press=look("near") testId="look-near"
            button "k" press=by("rows", 0, 1200) testId="rows-by"
            button "l" press=grow testId="grow"
            button "m" press=deeper testId="deeper"
          text seen id="title" testId=`seen-${e.name}`
          scroll document id="feed" height=100 width=200:
            scroll id="inner" height=50 width=200 flex-shrink=0:
              column height=400 width=200
            for n in range(rows) key=n:
              column height=50 width=200 flex-shrink=0
          scroll id="rail" height=20 width=100 overflow-x="auto" overflow-y="hidden" scroll-snap-type="x mandatory":
            row:
              for n in range(5) key=n:
                column width=100 height=20 flex-shrink=0 scroll-snap-align="start"
          scroll id="near" height=20 width=100 overflow-x="auto" overflow-y="hidden" scroll-snap-type="x proximity":
            row:
              for n in range(5) key=n:
                column width=100 height=20 flex-shrink=0 scroll-snap-align="start"
          list id="rows" virtualized=true estimated-item-height=20 height=100 width=200:
            for n in range(1000) key=n:
              column height=20
"#;

fn does(display: &mut Display<Standard>, steps: &[&str], shown: &str) {
    for step in steps {
        click(display, step);
    }
    let seen = display.host.text("seen-home").unwrap();
    assert_eq!(seen, shown, "{steps:?}");
}

#[test]
fn actions_move_a_scroller_and_read_where_it_is() {
    let mut display = open(PAGE);
    let look = "look-feed-home";
    does(&mut display, &[look], "0,0 200x550 200x100");
    does(&mut display, &["look-title"], "none");
    // The numbers count rows that arrived since anybody scrolled.
    does(&mut display, &["grow", look], "0,0 200x1050 200x100");
    does(&mut display, &["page-home", look], "0,120 200x1050 200x100");
    does(&mut display, &["twice", look], "0,180 200x1050 200x100");
    does(&mut display, &["feed-end", look], "0,950 200x1050 200x100");
    does(&mut display, &["page-up", look], "0,0 200x1050 200x100");
    does(&mut display, &["look-inner"], "0,0 200x400 200x50");
    // As in Chromium and Firefox, a move goes on to a stop ahead and never falls back.
    let rail = ["rail-by", "look-rail"];
    does(&mut display, &rail, "100,0 500x20 100x20");
    let rail = ["rail-nudge", "look-rail"];
    does(&mut display, &rail, "200,0 500x20 100x20");
    // Out of reach of a `proximity` stop it ends where it was asked to.
    let near = ["near-nudge", "look-near"];
    does(&mut display, &near, "10,0 500x20 100x20");
    let near = ["near-by", "look-near"];
    does(&mut display, &near, "100,0 500x20 100x20");
    let rows = ["rows-by", "look-rows"];
    does(&mut display, &rows, "0,1200 200x20000 200x100");
    // The wheel moves the same offset that an action reads.
    let [x, y, ..] = bounds(&display, "feed");
    send(&mut display, Input::Wheel(x + 100, y + 80, 48.));
    show(&mut display);
    does(&mut display, &[look], "0,48 200x1050 200x100");
}

#[test]
fn the_page_in_front_moves_and_the_one_below_stays() {
    let mut display = open(PAGE);
    for step in [
        "page-home",
        "deeper",
        "page-next",
        "page-next",
        "look-feed-next",
    ] {
        click(&mut display, step);
    }
    let seen = display.host.text("seen-next").unwrap();
    assert_eq!(seen, "0,240 200x550 200x100");
}
