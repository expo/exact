//! What a GTK window draws for a press and for the keyboard's focus.
use super::hover::Page;
use super::*;
use gtk4::StateFlags;

const PAGE: &str = r##"component App:
  state more = false
  action turn:
    more = true
  view:
    column width=400 height=300 background-color="#ffffff":
      button testId="first" aria-label="First" press=turn appearance="none" padding=0 width=100 height=40 background-color="#0000ff":
        :hover:
          background-color="#ffff00"
        :focus-visible:
          background-color="#00ffff"
          #icon:
            background-color="#00ff00"
        :active:
          background-color="#ff0000"
          #icon:
            background-color="#ff00ff"
        view#icon testId="icon" width=20 height=20 background-color="#000000"
      button testId="second" press=turn appearance="none" padding=0 width=100 height=40 background-color="#0000ff":
        :focus-visible:
          background-color="#00ffff"
        text "Second"
      if more:
        button testId="late" press=turn appearance="none" padding=0 width=100 height=40 background-color="#0000ff":
          :active:
            background-color="#ff0000"
          text "Late"
      else:
        button testId="early" press=turn appearance="none" padding=0 width=100 height=40 background-color="#0000ff":
          :active:
            background-color="#ff0000"
          text "Early"
      input testId="field" aria-label="Field" width=100 height=40 border="none" background-color="#0000ff":
        :focus-visible:
          background-color="#00ffff"
      view testId="bare" width=100 height=40 background-color="#eeeeee":
        :hover:
          background-color="#dddddd"
"##;

const BLACK: u32 = 0xff000000;
const BLUE: u32 = 0xff0000ff;
const RED: u32 = 0xffff0000;
const YELLOW: u32 = 0xffffff00;
const CYAN: u32 = 0xff00ffff;
const GREEN: u32 = 0xff00ff00;
const MAGENTA: u32 = 0xffff00ff;

/// The fill of the first button and of its icon, and the fill of the second button.
fn shown(page: &Page) -> [u32; 3] {
    page.settle();
    let at = |id, x, y| page.pixel(id, x, y);
    [
        at("first", 80., 5.),
        at("icon", 10., 10.),
        at("second", 5., 5.),
    ]
}

#[gtk4::test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn a_press_shows_on_the_button_and_on_the_child_it_names() {
    let page = Page::pressing(PAGE, &["first", "icon", "second", "bare"], None);
    page.focus();
    let rest = [BLUE, BLACK, BLUE];
    page.point("bare", &[]);
    assert_eq!(shown(&page), rest);
    let hovered = [YELLOW, BLACK, BLUE];
    page.point("first", &[]);
    assert_eq!(shown(&page), hovered);
    page.point("first", &["mousedown", "1"]);
    assert_eq!(shown(&page), [RED, MAGENTA, BLUE]);
    page.point("first", &["mouseup", "1"]);
    assert_eq!(shown(&page), hovered);
    // A release outside the button cancels the press.
    page.point("first", &["mousedown", "1"]);
    page.point("bare", &["mouseup", "1"]);
    assert_eq!(shown(&page), rest);
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn a_new_button_starts_unpressed() {
    let mut page = Page::pressing(PAGE, &["early"], Some("early"));
    let press = |page: &Page, id| {
        page.widget(id).set_state_flags(StateFlags::ACTIVE, false);
        page.settle();
        assert_eq!(page.pixel(id, 5., 5.), RED);
    };
    press(&page, "early");
    page.turn_to("late", "Late");
    assert_eq!(page.pixel("late", 5., 5.), BLUE);
    press(&page, "late");
}

#[gtk4::test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn the_focus_shows_after_a_key_and_not_after_a_click() {
    let page = Page::pressing(PAGE, &["first", "icon", "second", "field", "bare"], None);
    page.focus();
    let rest = [BLUE, BLACK, BLUE];
    page.point("first", &["click", "1"]);
    page.point("bare", &[]);
    assert!(page.widget("first").has_focus(), "a click gives the focus");
    assert_eq!(shown(&page), rest);

    page.key("Tab");
    assert!(page.widget("second").has_focus());
    assert_eq!(shown(&page), [BLUE, BLACK, CYAN]);
    page.key("shift+Tab");
    assert_eq!(shown(&page), [CYAN, GREEN, BLUE]);
    // A pointer that comes and goes leaves the focus as it was.
    page.point("first", &[]);
    page.point("bare", &[]);
    assert_eq!(shown(&page), [CYAN, GREEN, BLUE]);

    page.point("second", &["click", "1"]);
    page.point("bare", &[]);
    assert!(page.widget("second").has_focus());
    assert_eq!(shown(&page), rest);

    // A field shows its focus however it came.
    assert_eq!(page.pixel("field", 50., 5.), BLUE);
    page.point("field", &["click", "1"]);
    page.point("bare", &[]);
    assert_eq!(page.pixel("field", 50., 5.), CYAN);
}
