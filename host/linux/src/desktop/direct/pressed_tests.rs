//! A box with a `press` in a window that the host draws.
use super::*;

#[test]
fn a_box_with_a_press_is_a_control_that_holds_its_own() {
    let mut window = Window::open(
        r#"component App:
  state n = 0
  action press:
    n = n + 1
  action inner:
    n = n + 100
  view:
    column width=300 height=200:
      row role="switch" aria-checked=(n == 1) press=press width=300 height=40:
        text "Wi-Fi" width=100
        button "Details" press=inner width=100 height=40
      text `${n} presses`
"#,
        1,
    );
    let shows = |window: &Window, words: &str| {
        let mut controls = window.host.frame.controls.iter();
        controls.any(|c| c.title == words)
    };
    window.click(10., 10.);
    assert!(shows(&window, "1 presses"));
    window.click(150., 20.);
    assert!(shows(&window, "101 presses"));
    for name in ["Wi-Fi Details", "Details"] {
        window.key("Tab");
        assert_eq!(window.host.focused, window.find(name));
    }
}

#[test]
fn seeded_space_does_not_press_a_box_that_is_a_link() {
    let mut window = Window::open(
        r#"component App:
  state log = "Pressed"
  action press(name: string):
    log = `${log} ${name}`
  view:
    column width=300 height=200:
      row role="link" press=press("link") height=30:
        text "Album"
      row role="button" press=press("button") height=30:
        text "Play"
      text log
"#,
        1,
    );
    for name in ["Album", "Play"] {
        window.key("Tab");
        assert_eq!(window.host.focused, window.find(name));
        window.key("space");
    }
    window.next();
    let mut controls = window.host.frame.controls.iter();
    assert!(controls.any(|c| c.title == "Pressed button"));
}
