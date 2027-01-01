//! What the page hears around a field: the focus that enters and leaves, and keys before the field.
use super::*;
use exact_linux::keymap::Value::{self as Key, Character, Name};
use exact_windows::field::Offered;
use std::sync::mpsc;

impl Window {
    /// Offer a key of the focused field, as the window does before its editor takes it.
    fn offer(&mut self, key: Key, held: Held) -> Offered {
        let (tell, told) = mpsc::channel();
        let field = self.active().face.field;
        let message =
            (self.display.targets()).field_offer(field, key, held, false, move |offered| {
                tell.send(offered).unwrap();
            });
        self.deliver(message);
        assert!(told.try_recv().is_err(), "the answer waits for the frame");
        self.display.answer_key();
        let offered = told.recv().unwrap();
        assert!(told.try_recv().is_err(), "one key has one answer");
        offered
    }

    /// The key that the editor left after the page heard it.
    fn left(&mut self, name: &'static str, held: Held) {
        let field = self.active().face.field;
        let message = self.display.targets().field_left(field, name, held, false);
        self.deliver(message);
    }

    fn log(&mut self) -> String {
        self.send(Input::Expose);
        let log = self.display.host.text("log").unwrap_or_default();
        log.trim().to_owned()
    }
}

#[test]
fn a_group_hears_the_focus_enter_move_inside_and_leave() {
    let mut window = Window::open(
        r#"component App:
  state log = ""
  action on(what: string, e: FocusEvent):
    log = `${log}${what}:${e.target}/${e.relatedTarget ?? "-"} `
  view:
    column width=300 focusin=on("page+") focusout=on("page-"):
      column focusin=on("+") focusout=on("-"):
        input id="a" testId="a" focus=on("focus") blur=on("blur") aria-label="A" width=200 height=32
        input id="b" testId="b" aria-label="B" width=200 height=32
      input id="c" testId="c" aria-label="C" width=200 height=32
      text log testId="log"
"#,
    );
    let mut before = String::new();
    let mut heard = |window: &mut Window| {
        let log = window.log();
        let new = log[before.len()..].trim().to_owned();
        before = log;
        new
    };
    window.click("a");
    assert_eq!(heard(&mut window), "focus:a/- +:a/- page+:a/-");
    window.click("b");
    assert_eq!(
        heard(&mut window),
        "blur:a/b -:a/b page-:a/b +:b/a page+:b/a"
    );
    window.click("c");
    assert_eq!(heard(&mut window), "-:b/c page-:b/c page+:c/b");
    // The page keeps its focus while another window has the keyboard, and hears both changes.
    window.display.follow_keyboard(false);
    assert_eq!(heard(&mut window), "page-:c/-");
    window.display.follow_keyboard(true);
    assert_eq!(heard(&mut window), "page+:c/-");
}

/// A group whose `keycapture` keeps some keys from its field.
const CAPTURE: &str = r#"component App:
  state log = ""
  state name = ""
  action capture(k: string, e: KeyboardEvent):
    log = `${log}capture:${k} `
    if k == "x" || k == "Enter":
      preventDefault()
  action down(k: string):
    log = `${log}down:${k} `
  action move(k: string):
    if k == "m":
      focus("other")
  action save:
    log = `${log}saved `
  action type(v: string):
    name = v
  view:
    column width=300:
      column keycapture=capture keydown=down:
        input value=name input=type testId="name" aria-label="Name" width=200 height=32
        input type="password" testId="secret" aria-label="Secret" width=200 height=32
      column keycapture=move:
        input id="mover" testId="mover" aria-label="Mover" width=200 height=32
      input id="other" testId="other" aria-label="Other" width=200 height=32
      button "Save" aria-keyshortcuts="Control+S" press=save
      text log testId="log"
"#;

#[test]
fn a_captured_key_does_not_reach_the_field() {
    let mut window = Window::open(CAPTURE);
    window.click("name");
    assert!(window.active().captures);
    let bare = Held::default();
    // The page hears each key once, outside in and then outward, and keeps the ones it prevents.
    assert_eq!(window.offer(Character('a'), bare), Offered::Heard);
    assert_eq!(window.offer(Character('x'), bare), Offered::Taken);
    assert_eq!(window.offer(Name("Enter"), bare), Offered::Taken);
    assert_eq!(
        window.log(),
        "capture:a down:a capture:x down:x capture:Enter down:Enter"
    );
}

#[test]
fn a_key_that_the_field_leaves_is_not_heard_again() {
    let mut window = Window::open(CAPTURE);
    window.click("name");
    let bare = Held::default();
    assert_eq!(window.offer(Name("Tab"), bare), Offered::Heard);
    window.left("Tab", bare);
    assert_eq!(window.log(), "capture:Tab down:Tab");
    // It still does what it does by itself.
    let secret = window.node("secret");
    assert_eq!(window.display.host.focus(), Some(secret));
}

#[test]
fn a_shortcut_keeps_its_key_from_a_capture() {
    let mut window = Window::open(CAPTURE);
    window.click("name");
    let held = Held {
        control: true,
        ..Held::default()
    };
    assert_eq!(window.offer(Character('s'), held), Offered::Unheard);
    let field = window.active().face.field;
    let message = (window.display.targets()).field_key(field, "s", held, false);
    window.deliver(message);
    assert_eq!(window.log(), "saved");
}

#[test]
fn a_key_whose_action_moves_the_focus_goes_to_no_field() {
    let mut window = Window::open(CAPTURE);
    window.click("mover");
    assert_eq!(
        window.offer(Character('m'), Held::default()),
        Offered::Taken
    );
    let other = window.node("other");
    assert_eq!(window.display.host.focus(), Some(other));
}

#[test]
fn only_a_field_inside_a_capture_waits_for_the_page() {
    let mut window = Window::open(CAPTURE);
    for (field, captures) in [("name", true), ("secret", false), ("other", false)] {
        window.click(field);
        assert_eq!(window.active().captures, captures, "{field}");
    }
}

#[test]
fn a_key_that_never_arrives_goes_back_to_the_field() {
    let mut window = Window::open(CAPTURE);
    window.click("name");
    let (tell, told) = mpsc::channel();
    let field = window.active().face.field;
    drop(window.display.targets().field_offer(
        field,
        Character('a'),
        Held::default(),
        false,
        move |offered| tell.send(offered).unwrap(),
    ));
    assert_eq!(told.recv().unwrap(), Offered::Unheard);
}

#[test]
fn a_size_that_its_own_listener_changes_comes_to_rest() {
    let mut window = Window::open(
        r#"component App:
  state log = ""
  state wide = false
  state grown = 40
  action sized(w: number, h: number):
    log = `${log}${w}x${h} `
  action grow(w: number, h: number):
    grown = 60
  action widen:
    wide = true
  view:
    column width=300:
      view width=(wide ? 200 : 100) height=20 padding=5 box-sizing="border-box" resize=sized
      view width=grown height=20 resize=grow testId="grown"
      button "Widen" press=widen testId="widen"
      text log testId="log"
      text `${grown}` testId="size"
"#,
    );
    // The content box is told when it first shows and then once for each new size.
    assert_eq!(window.log(), "90x10");
    assert_eq!(window.display.host.text("size").unwrap(), "60");
    assert!(!window.display.host.stale());
    let widen = window.node("widen");
    window.display.host.press(widen).unwrap();
    assert_eq!(window.log(), "90x10 190x10");
    assert_eq!(window.log(), "90x10 190x10");
}

#[test]
fn a_capture_outside_a_field_keeps_a_key_from_a_button() {
    let mut window = Window::open(
        r#"component App:
  state log = ""
  action capture(k: string, e: KeyboardEvent):
    log = `${log}${k} `
    if k == "Enter":
      preventDefault()
  action save:
    log = `${log}saved `
  view:
    column keycapture=capture:
      button "Save" testId="save" press=save
      text log testId="log"
"#,
    );
    window.key("Escape");
    let save = window.node("save");
    window.display.host.set_focus(Some(save));
    window.key("Enter");
    window.key(" ");
    assert_eq!(window.log(), "Escape Enter   saved");
}
