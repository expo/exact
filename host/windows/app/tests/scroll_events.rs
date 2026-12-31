//! `scroll`, `scrollend` and `scrollsnapchange` in the window that paints itself (LLP 1271.005).
#![cfg(feature = "standard")]
mod support;
use exact_windows::{Display, Held, Input};
use exact_windows_app::Standard;
use std::time::{Duration, Instant};
use support::*;

/// A display whose clock for the end of a movement only the test moves.
struct Page {
    display: Display<Standard>,
    now: Instant,
}

impl Page {
    fn open(source: &str) -> Self {
        let mut page = Self {
            display: open(source),
            now: Instant::now(),
        };
        page.display.host.rest_clock(page.now);
        show(&mut page.display);
        page
    }

    fn wait(&mut self, ms: u64) {
        self.now += Duration::from_millis(ms);
        self.display.host.rest_clock(self.now);
        send(&mut self.display, Input::Tick);
    }

    fn send(&mut self, input: Input) {
        send(&mut self.display, input);
    }

    fn click(&mut self, name: &str) {
        click(&mut self.display, name);
    }

    fn wheel(&mut self, name: &str, by: f32) {
        let [x, y, w, h] = bounds(&self.display, name);
        self.send(Input::Wheel(x + w / 2, y + h / 2, by));
    }

    fn log(&self) -> String {
        let log = self.display.host.text("log").unwrap_or_default();
        log.trim().to_owned()
    }

    /// What the app heard since the last call, at once and after the scroller rested.
    fn heard(&mut self) -> (String, String) {
        let before = self.log();
        self.wait(119);
        assert_eq!(self.log(), before, "nothing ends within 120 ms");
        self.wait(1);
        let after = self.log();
        let (_, end) = after.split_at(before.len());
        let end = end.trim().to_owned();
        self.wait(1000);
        assert_eq!(self.log(), after, "a rest is told once");
        assert_eq!(self.display.host.rest_due(), None);
        self.click("clear");
        (before, end)
    }
}

fn pair(moves: &str, end: &str) -> (String, String) {
    (moves.into(), end.into())
}

const FEED: &str = r#"component App:
  state log = ""
  state rows = 10
  action moved(x: number, y: number):
    log = `${log}${x},${y} `
  action ended:
    log = `${log}end `
  action by(y: number):
    scrollBy("feed", 0, y)
  action twice:
    scrollBy("feed", 0, 30)
    scrollBy("feed", 0, 30)
  action clear:
    log = ""
  action fewer:
    rows = 5
  view:
    column width=400:
      row height=40:
        button "Clear" press=clear testId="clear"
        button "By" press=by(70) testId="by"
        button "Up" press=by(-90000) testId="up"
        button "Twice" press=twice testId="twice"
        button "Fewer" press=fewer testId="fewer"
      scroll id="feed" testId="feed" aria-label="Feed" tabindex=0 height=200 width=200 HEARS:
        for n in range(rows) key=n:
          column height=60 width=200 flex-shrink=0
      text log testId="log"
"#;

fn feed(hears: &str) -> Page {
    Page::open(&FEED.replace("HEARS", hears))
}

/// The bar of the feed is 12 wide. Its thumb is 200 * 200 / 600 long and leaves 133 to travel.
#[test]
fn every_way_to_scroll_tells_the_offsets_and_one_end() {
    let mut page = feed("scroll=moved scrollend=ended");
    assert_eq!(page.heard(), pair("", ""));
    // Two turns of the wheel, 100 ms apart, are one movement.
    page.wheel("feed", 48.);
    page.wait(100);
    page.wheel("feed", 48.);
    assert_eq!(page.heard(), pair("0,48 0,96", "end"));
    page.click("by");
    assert_eq!(page.heard(), pair("0,166", "end"));
    page.click("twice");
    let (moves, end) = page.heard();
    assert!(moves.ends_with("0,226"), "{moves}");
    assert_eq!(end, "end");
    page.click("up");
    assert_eq!(page.heard(), pair("0,0", "end"));
    // Keys.
    let feed = page.display.host.find("feed");
    page.display.host.set_focus(feed);
    page.send(Input::Stroke("End", Held::default(), false));
    assert_eq!(page.heard(), pair("0,400", "end"));
    // Nothing moves past the end.
    page.send(Input::Stroke("End", Held::default(), false));
    page.wheel("feed", 48.);
    page.click("by");
    assert_eq!(page.heard(), pair("", ""));
    page.click("up");
    page.heard();
    // The bar moves the feed for as long as it is held.
    let [x, y, w, _] = bounds(&page.display, "feed");
    page.send(Input::MouseDown(x + w - 6, y + 10, Held::default()));
    let to = |down| {
        Input::MouseMove(
            x + w - 6,
            y + 10 + down,
            Held::default(),
            exact_windows::Button::Down,
        )
    };
    page.send(to(133));
    page.wait(1000);
    assert_eq!(page.log(), "0,400");
    page.send(to(0));
    page.wait(1000);
    assert_eq!(page.log(), "0,400 0,0");
    page.send(to(133));
    page.send(Input::MouseUp(x + w - 6, y + 143, Held::default()));
    assert_eq!(page.heard(), pair("0,400 0,0 0,400", "end"));
}

#[test]
fn an_end_needs_no_scroll_action_and_a_scroll_action_no_end() {
    let mut page = feed("scrollend=ended");
    page.wheel("feed", 48.);
    page.wheel("feed", 48.);
    assert_eq!(page.heard(), pair("", "end"));
    let mut page = feed("scroll=moved");
    page.wheel("feed", 48.);
    assert_eq!(page.display.host.rest_due(), None);
    assert_eq!(page.heard(), pair("0,48", ""));
}

#[test]
fn a_shorter_page_tells_the_offset_that_it_leaves() {
    let mut page = feed("scroll=moved scrollend=ended");
    page.click("by");
    page.click("by");
    page.click("by");
    assert_eq!(page.heard(), pair("0,70 0,140 0,210", "end"));
    // Layout moved it, which is no movement with an end.
    page.click("fewer");
    assert_eq!(page.heard(), pair("0,100", ""));
}

/// The frames that a turn of the wheel and the time after it draw.
fn frames(hears: &str) -> usize {
    let mut page = feed(hears);
    let mut shown = 0;
    let [x, y, ..] = bounds(&page.display, "feed");
    for (input, wait) in [(Input::Wheel(x + 9, y + 9, 48.), 0), (Input::Tick, 500)] {
        page.now += Duration::from_millis(wait);
        page.display.host.rest_clock(page.now);
        let message = page.display.targets().capture(input);
        let show = |frame, _| {
            shown += 1;
            Ok(frame)
        };
        page.display.deliver(message, show).unwrap();
    }
    if hears.is_empty() {
        assert_eq!(page.display.host.rest_due(), None);
    }
    shown
}

#[test]
fn an_app_that_hears_nothing_draws_and_wakes_no_more() {
    assert_eq!(frames(""), 1);
    assert!(frames("scroll=moved scrollend=ended") > 1);
}

#[test]
fn a_virtualized_list_tells_where_it_opens_and_each_move() {
    let list = |options: &str| {
        Page::open(&format!(
            r#"component App:
  state log = ""
  state last = 1000
  action moved(x: number, y: number, e: ScrollEvent):
    log = `${{log}}${{y}}:${{e.firstVisibleKey ?? "-"}} `
  action ended:
    log = `${{log}}end `
  action add:
    last = last + 1
  action clear:
    log = ""
  view:
    column width=400:
      row height=40:
        button "Clear" press=clear testId="clear"
        button "Add" press=add testId="add"
      list id="rows" testId="rows" virtualized=true listStyle="none" estimated-item-height=20 height=200 width=200 scroll=moved scrollend=ended {options}:
        for n in range(last) key=n:
          column height=20
      text log testId="log"
"#
        ))
    };
    let mut page = list("");
    assert_eq!(page.heard(), pair("", ""));
    page.wheel("rows", 48.);
    page.wheel("rows", 4800.);
    assert_eq!(page.heard(), pair("48:2 4848:242", "end"));
    let mut page = list(r#"scroll-start="end" scrollFollowEnd=true"#);
    assert_eq!(page.heard(), pair("19800:990", ""));
    page.click("add");
    assert_eq!(page.heard(), pair("19820:991", ""));
}

fn shelf(axis: &str, direction: &str) -> Page {
    let (row, x, y) = match axis {
        "x" => ("row", "scroll", "hidden"),
        _ => ("column", "hidden", "scroll"),
    };
    Page::open(&format!(
        r#"component App:
  state log = ""
  state books = ["Dune", "Emma", "Ulysses", "Walden"]
  action settled(e: SnapEvent):
    log = `${{log}}${{e.snapTargetBlock?.id ?? "-"}}/${{e.snapTargetInline?.id ?? "-"}}:${{e.snapTargetInline?.key ?? "-"}} `
  action ended:
    log = `${{log}}end `
  action by(d: number):
    scrollBy("shelf", d, d)
  action front:
    books = ["Aeneid"].concat(books)
  action drop:
    books = books.filter((b) => b != "Dune")
  action clear:
    log = ""
  view:
    column width=400:
      row height=40:
        button "Clear" press=clear testId="clear"
        button "On" press=by(100) testId="on"
        button "Back" press=by(-100) testId="back"
        button "Front" press=front testId="front"
        button "Drop" press=drop testId="drop"
      scroll id="shelf" testId="shelf" direction="{direction}" display="flex" flex-direction="{row}" width=200 height=200 overflow-x="{x}" overflow-y="{y}" scroll-snap-type="{axis} mandatory" scrollsnapchange=settled scrollend=ended:
        for name in books key=name:
          column id=name width=200 height=200 flex-shrink=0 scroll-snap-align="start"
      text log testId="log"
"#
    ))
}

#[test]
fn a_shelf_names_the_card_that_it_rests_on_before_the_end() {
    let mut page = shelf("x", "ltr");
    assert_eq!(page.heard(), pair("", ""));
    page.click("on");
    assert_eq!(page.heard(), pair("", "-/Emma:Emma end"));
    // Back where it was, it rests on the same card.
    page.click("on");
    page.click("back");
    assert_eq!(page.heard(), pair("", "end"));
    // Of a movement over several cards only the last is told.
    page.click("on");
    page.click("on");
    assert_eq!(page.heard(), pair("", "-/Walden:Walden end"));

    let mut page = shelf("y", "ltr");
    page.wheel("shelf", 48.);
    assert_eq!(page.heard(), pair("", "Emma/-:- end"));
    page.wheel("shelf", -48.);
    assert_eq!(page.heard(), pair("", "Dune/-:- end"));

    // The first card is at the right.
    let mut page = shelf("x", "rtl");
    page.click("back");
    assert_eq!(page.heard(), pair("", "-/Emma:Emma end"));
}

#[test]
fn a_change_of_the_cards_alone_is_told_when_the_next_scroll_ends() {
    let mut page = shelf("x", "ltr");
    page.click("drop");
    assert_eq!(page.heard(), pair("", ""));
    page.click("on");
    page.click("back");
    assert_eq!(page.heard(), pair("", "-/Emma:Emma end"));
    // A card in front of the one shown takes its place, and the scroll goes back to that one.
    page.click("front");
    assert_eq!(page.heard(), pair("", ""));
    page.click("on");
    assert_eq!(page.heard(), pair("", "end"));
}

#[test]
fn a_scroller_that_leaves_before_it_rests_tells_nothing() {
    for (heard, log) in [
        ("scrollend=gone", ""),
        ("scrollsnapchange=gone scrollend=ended", "gone"),
    ] {
        let mut page = Page::open(&format!(
            r#"component App:
  state log = ""
  state on = true
  action gone:
    log = `${{log}}gone `
    on = false
  action ended:
    log = `${{log}}end `
  action hide:
    on = false
  view:
    column width=400:
      button "Hide" press=hide testId="hide"
      if on:
        scroll testId="shelf" height=100 width=200 scroll-snap-type="y mandatory" {heard}:
          for n in range(5) key=n:
            column width=200 height=100 flex-shrink=0 scroll-snap-align="start"
      text log testId="log"
"#
        ));
        page.wheel("shelf", 48.);
        if log.is_empty() {
            page.click("hide");
        }
        page.wait(120);
        page.wait(1000);
        assert_eq!(page.log(), log, "{heard}");
        assert_eq!(page.display.host.rest_due(), None);
    }
}
