//! A box with a `press` and a widget role: what it is for the keys, the pointer and a screen reader.
use super::{
    semantics::{self, button_window},
    *,
};

/// The roles, with what each says of its state.
const ROLES: [(&str, &str); 11] = [
    ("button", "aria-expanded=on"),
    ("link", ""),
    ("checkbox", "aria-checked=on"),
    ("switch", "aria-checked=on"),
    ("radio", "aria-checked=on"),
    ("tab", "aria-selected=on"),
    ("option", "aria-selected=on"),
    ("treeitem", "aria-selected=on"),
    ("menuitem", ""),
    ("menuitemcheckbox", "aria-checked=on"),
    ("menuitemradio", "aria-checked=on"),
];

/// One box of each role, all of which count, and a box that holds a button and one that is off.
fn page() -> String {
    let mut page = String::from(
        r#"component App:
  state n = 0
  state on = false
  action press:
    n = n + 1
    on = !on
  action inner:
    n = n + 100
  view:
    column width=240:
"#,
    );
    for (i, (role, state)) in ROLES.into_iter().enumerate() {
        let element = ["row", "column"][i % 2];
        page += &format!("      {element} role=\"{role}\" testId=\"{role}\" {state} height=20 press=press:\n        text \"The {role}\"\n");
    }
    page + r#"      row role="option" testId="holder" aria-label="Holder" height=20 press=press:
        button "Inner" testId="inner" width=60 height=20 press=inner
      row role="button" testId="off" aria-label="Off" height=20 disabled=true press=press:
        text "Off"
      text `${n}` testId="count"
"#
}

fn open() -> Host<(), impl Http> {
    let plan = contract::compile(&page()).unwrap();
    exact_linux_api::describe(tempfile::tempdir().unwrap().path(), &plan, false).unwrap();
    Host::boot(plan, "/", (), (), (240, 400)).unwrap()
}

fn control(frame: &Frame, at: Target) -> &Control {
    let found = frame.controls.iter().find(|c| c.target == at);
    found.unwrap_or_else(|| panic!("no control for {at:?}"))
}

#[test]
fn each_role_reaches_the_page_with_its_name_and_runs_its_press() {
    let host = open();
    let targets = ROLES.map(|(role, _)| target(&host, role));
    let (off, count) = (target(&host, "off"), target(&host, "count"));
    let mut actions = vec![Action::Presented(1), Action::Press(off)];
    for (step, at) in (2..).zip(targets) {
        actions.extend([Action::Press(at), Action::Presented(step)]);
    }
    let frames = replies(host, actions.into_iter().chain([Action::End]));
    // The box that is off sent no frame.
    assert_eq!(frames.len(), ROLES.len() + 1);
    for (n, frame) in frames.iter().enumerate() {
        assert_eq!(control(frame, count).title, n.to_string());
        for ((role, _), at) in ROLES.into_iter().zip(targets) {
            let c = control(frame, at);
            assert_eq!((c.role.name(), c.enabled), (role, true));
            assert_eq!(c.name, format!("The {role}"));
        }
        assert!(!control(frame, off).enabled);
    }
}

fn says_state(widget: &Widget, state: gtk4::AccessibleState, on: bool) -> bool {
    use glib::translate::IntoGlib;
    // GTK's variadic check takes an int for each of these states and returns an owned mismatch.
    let mismatch: Option<glib::GString> = unsafe {
        glib::translate::from_glib_full(gtk4::ffi::gtk_test_accessible_check_state(
            widget.upcast_ref::<gtk4::Accessible>().as_ptr(),
            state.into_glib(),
            i32::from(on),
        ))
    };
    mismatch.is_none()
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn a_screen_reader_finds_and_presses_a_box_of_each_role() {
    use gtk4::{AccessibleRole as Ar, AccessibleState as As};
    let host = open();
    let targets = ROLES.map(|(role, _)| target(&host, role));
    let [holder, inner, off] = ["holder", "inner", "off"].map(|id| target(&host, id));
    let turn = [Action::Presented(1), Action::Press(targets[0])];
    let frames = replies(
        host,
        turn.into_iter().chain([Action::Presented(2), Action::End]),
    );
    let roles = [
        (Ar::Button, Some(As::Expanded)),
        (Ar::Link, None),
        (Ar::Checkbox, Some(As::Checked)),
        (Ar::Switch, Some(As::Checked)),
        (Ar::Radio, Some(As::Checked)),
        (Ar::Tab, Some(As::Selected)),
        (Ar::Option, Some(As::Selected)),
        (Ar::TreeItem, Some(As::Selected)),
        (Ar::MenuItem, None),
        (Ar::MenuItemCheckbox, Some(As::Checked)),
        (Ar::MenuItemRadio, Some(As::Checked)),
    ];
    let (tx, pressed) = mpsc::channel();
    let mut state = button_window(tx);
    state.window.present();
    let sent = || -> Vec<Target> {
        let presses = pressed.try_iter().filter_map(|action| match action {
            Action::Press(at) => Some(at),
            _ => None,
        });
        presses.collect()
    };
    assert_eq!(frames.len(), 2);
    for (on, frame) in [false, true].into_iter().zip(frames) {
        state.present(frame).unwrap();
        let widget = |at: Target| state.widgets[&at].widget.clone();
        for ((at, (name, _)), (role, says)) in targets.into_iter().zip(ROLES).zip(roles) {
            let w = widget(at);
            assert_eq!(w.accessible_role(), role, "{name}");
            assert!(semantics::label_matches(
                &w,
                &std::ffi::CString::new(format!("The {name}")).unwrap()
            ));
            if let Some(says) = says {
                assert!(gtk4::test_accessible_has_state(&w, says), "{name}");
                assert!(says_state(&w, says, on), "{name} is not {on}");
            }
            // AT-SPI runs the action of this name.
            w.activate_action("click", None).unwrap();
            assert_eq!(sent(), [at], "{name}");
            assert!(w.is_focusable() && w.grab_focus() && w.is_focus(), "{name}");
        }
        // The press of a control inside is its own.
        native::button(&widget(inner)).unwrap().emit_clicked();
        assert_eq!(sent(), [inner]);
        assert!(widget(holder).is_focusable());
        assert!(!widget(off).is_sensitive() && !widget(off).grab_focus());
        let _ = widget(off).activate_action("click", None);
        assert_eq!(sent(), []);
    }
    state.window.destroy();
}

/// The pointer and the keys of a person, on a window of its own.
#[cfg(feature = "context-menus")]
#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn a_box_takes_the_pointer_tab_enter_and_space() {
    use layers::tests::{in_window, Hand};
    const APP: &str = r#"component App:
  state n = 0
  action press:
    n = n + 1
  action inner:
    n = n + 100
  view:
    column width=240 gap=8:
      row role="option" height=30 gap=80 press=press:
        text "Song"
        button "Share" press=inner
        row role="group" aria-label="Stars" tabindex=0:
          text "Four"
      row role="link" height=30 press=press:
        text "Album"
      row role="tab" height=30 tabindex=-1 press=press:
        text "Skipped"
      column role="treeitem" height=60 press=press:
        text "Fruit"
        row role="treeitem" height=30 press=inner:
          text "Apple"
      text `${n} presses`
"#;
    let name = "worker::tests::pressed_boxes::a_box_takes_the_pointer_tab_enter_and_space";
    in_window(name, contract::compile(APP).unwrap(), async {
        let hand = Hand::opened("Song").await;
        hand.click("1", "Song").await;
        hand.shows("1 presses").await;
        hand.focused("Song").await;
        for (key, count) in [("Return", "2 presses"), ("space", "3 presses")] {
            hand.key(key).await;
            hand.shows(count).await;
        }
        // The button inside takes its own click and its own keys.
        hand.click("1", "Share").await;
        hand.shows("103 presses").await;
        hand.focused("Share").await;
        hand.key("space").await;
        hand.shows("203 presses").await;
        // Enter on a box inside that does nothing with it does not press this one.
        hand.key("Tab").await;
        hand.focused("Four").await;
        hand.key("Return").await;
        hand.key("Tab").await;
        hand.focused("Album").await;
        // Space does not press a link.
        hand.key("space").await;
        hand.key("Return").await;
        hand.shows("204 presses").await;
        hand.key("Tab").await;
        hand.focused("Fruit").await;
        hand.click("1", "Skipped").await;
        hand.shows("205 presses").await;
        hand.click("1", "Apple").await;
        hand.shows("305 presses").await;
        hand.click("1", "Fruit").await;
        hand.shows("306 presses").await;
        hand.0.close();
    });
}

#[cfg(feature = "context-menus")]
#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn the_arrow_keys_of_a_menu_stop_at_a_box() {
    use layers::tests::{in_window, Hand};
    const APP: &str = r#"component App:
  state n = 0
  action press:
    n = n + 1
  view:
    column width=240:
      button "Open" popovertarget="menu"
      text `${n} presses`
      column id="menu" popover="auto" role="menu" position="absolute" width=120:
        button "Copy" role="menuitem"
        row role="menuitem" height=30 press=press:
          text "Paste"
        button "Delete" role="menuitem"
"#;
    let name = "worker::tests::pressed_boxes::the_arrow_keys_of_a_menu_stop_at_a_box";
    in_window(name, contract::compile(APP).unwrap(), async {
        let hand = Hand::opened("Open").await;
        hand.click("1", "Open").await;
        hand.focused("Copy").await;
        for name in ["Paste", "Delete"] {
            hand.key("Down").await;
            hand.focused(name).await;
        }
        hand.key("Up").await;
        hand.focused("Paste").await;
        hand.key("Right").await;
        hand.shows("1 presses").await;
        hand.0.close();
    });
}
