//! A word with a `press` of its own inside a text: a control for the pointer, the keys and a screen reader.
use super::{
    semantics::{self, button_window},
    *,
};

/// The widgets of the words in `widget`, in the order of the text.
fn words(widget: &Widget) -> Vec<Widget> {
    let mut found = Vec::new();
    let mut next = widget.first_child();
    while let Some(child) = next {
        next = child.next_sibling();
        if native::word(&child).is_some() {
            found.push(child);
        } else {
            found.extend(words(&child));
        }
    }
    found
}

fn says(widget: &Widget, name: &str) -> bool {
    semantics::label_matches(widget, &std::ffi::CString::new(name).unwrap())
}

const PAGE: &str = r#"component App:
  state log = "Log"
  state off = false
  state open = false
  action run(name: string):
    log = `${log} ${name}`
  action turn:
    off = !off
    open = !open
  view:
    column width=240:
      text testId="text":
        text "Read the "
        text "rules" role="link" testId="rules" press=run("rules")
        text " or "
        text role="button" aria-label="Ask us" aria-expanded=open testId="ask" disabled=off press=run("ask"):
          text "ask "
          text "us" font-weight=700
      button testId="held" press=turn:
        text:
          text "In a "
          text "button" role="link" press=run("inner")
      text log testId="log"
"#;

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn a_screen_reader_finds_and_presses_a_word() {
    use gtk4::{AccessibleRole as Ar, AccessibleState as As};
    let plan = contract::compile(PAGE).unwrap();
    exact_linux_api::describe(tempfile::tempdir().unwrap().path(), &plan, false).unwrap();
    let host: Host<(), _> = Host::boot(plan, "/", (), (), (240, 400)).unwrap();
    let [text, rules, ask, held, log] =
        ["text", "rules", "ask", "held", "log"].map(|id| target(&host, id));
    let actions = [
        Action::Presented(1),
        Action::Press(rules),
        Action::Presented(2),
        Action::Press(held),
        Action::Presented(3),
        // A word that is off takes no press.
        Action::Press(ask),
        Action::End,
    ];
    let frames = replies(host, actions);
    assert_eq!(frames.len(), 3);
    let (tx, sent) = mpsc::channel();
    let mut state = button_window(tx);
    state.window.present();
    let mut first = None;
    for (step, frame) in frames.into_iter().enumerate() {
        let logged = frame.controls.iter().find(|c| c.target == log).unwrap();
        assert_eq!(logged.title, ["Log", "Log rules", "Log rules"][step]);
        state.present(frame).unwrap();
        let [link, button] = &words(&state.widgets[&text].widget)[..] else {
            panic!("the text has two words");
        };
        assert_eq!(link.accessible_role(), Ar::Link);
        assert_eq!(button.accessible_role(), Ar::Button);
        assert!(says(link, "rules") && says(button, "Ask us"));
        assert!(gtk4::test_accessible_has_state(button, As::Expanded));
        assert!(!gtk4::test_accessible_has_state(link, As::Expanded));
        assert_eq!(button.is_sensitive(), step < 2);
        // A word keeps its widget, and with it the focus.
        let kept = first.get_or_insert_with(|| link.clone());
        assert!(kept == link && link.grab_focus() && link.is_focus());
        for (word, at, presses) in [(link, rules, true), (button, ask, step < 2)] {
            let _ = word.activate_action("click", None);
            let presses = presses.then_some(at);
            let heard = sent.try_iter().filter_map(|action| match action {
                Action::Press(at) => Some(at),
                _ => None,
            });
            assert!(heard.eq(presses));
        }
        // As with the text of any button, a press on it is the button's.
        assert!(words(&state.widgets[&held].widget).is_empty());
    }
    state.window.destroy();
}

#[cfg(feature = "context-menus")]
mod hand {
    use super::*;
    use layers::tests::{in_window, Hand};

    /// The word that a screen reader calls `name`.
    async fn find(hand: &Hand, name: &str) -> Widget {
        let named = |w: &Window| words(w.upcast_ref()).into_iter().find(|w| says(w, name));
        hand.eventually(|window| named(window).is_some()).await;
        named(&hand.0).unwrap()
    }

    async fn focused(hand: &Hand, name: &str) {
        find(hand, name).await;
        let holds =
            |w: &Window| gtk4::prelude::GtkWindowExt::focus(w).is_some_and(|w| says(&w, name));
        hand.eventually(holds).await;
    }

    /// Click at a place in a widget.
    async fn click(hand: &Hand, widget: &Widget, (x, y): (i32, i32)) {
        hand.drawn().await;
        let at = graphene::Point::new(x as f32, y as f32);
        let at = widget.compute_point(&hand.0, &at).unwrap();
        let (dx, dy) = hand.0.surface_transform();
        let (x, y) = (at.x() as i32 + dx as i32, at.y() as i32 + dy as i32);
        // GTK gives a press that comes before a frame to the widget at the old place.
        for x in [x - 1, x] {
            let (x, y) = (x.to_string(), y.to_string());
            hand.run(&["mousemove", "--window", "%1", &x, &y]).await;
            hand.drawn().await;
        }
        hand.run(&["click", "1"]).await;
    }

    #[test]
    #[ignore = "requires an isolated X11 display with xdotool"]
    fn a_word_takes_the_pointer_tab_and_enter_also_over_a_line_break() {
        const APP: &str = r#"component App:
  state log = "Log"
  action run(name: string):
    log = `${log} ${name}`
  action aim:
    focus("rules")
  view:
    column width=200 gap=8:
      button "Aim" press=aim
      text:
        text "Before you enter, please read "
        text "the long house rules" id="rules" role="link" press=run("rules")
        text " and then "
        text "ask" role="button" press=run("ask")
      button "Last" press=run("last")
      text log
"#;
        let name = "worker::tests::pressed_words::hand::a_word_takes_the_pointer_tab_and_enter_also_over_a_line_break";
        in_window(name, contract::compile(APP).unwrap(), async {
            let hand = Hand::opened("Aim").await;
            let rules = find(&hand, "the long house rules").await;
            let places = native::word(&rules).unwrap();
            let [first, .., last] = &places[..] else {
                panic!("the word wraps: {places:?}");
            };
            let middle = |r: &Rect| (r.x + r.w / 2, r.y + r.h / 2);
            click(&hand, &rules, middle(first)).await;
            hand.shows("Log rules").await;
            focused(&hand, "the long house rules").await;
            click(&hand, &rules, middle(last)).await;
            hand.shows("Log rules rules").await;
            // The words before it share its first line, and are not in it.
            assert!(first.x > 8, "{places:?}");
            click(&hand, &rules, (first.x - 6, middle(first).1)).await;
            hand.key("Return").await;
            hand.shows("Log rules rules rules").await;
            // Space does not press a link.
            hand.key("space").await;
            hand.key("Tab").await;
            focused(&hand, "ask").await;
            hand.key("space").await;
            hand.shows("Log rules rules rules ask").await;
            hand.key("Tab").await;
            hand.focused("Last").await;
            hand.key("shift+Tab").await;
            focused(&hand, "ask").await;
            hand.key("shift+Tab").await;
            focused(&hand, "the long house rules").await;
            hand.key("shift+Tab").await;
            hand.focused("Aim").await;
            hand.key("Return").await;
            focused(&hand, "the long house rules").await;
            hand.0.close();
        });
    }

    /// The log that every host gives. The tests of the web and of Windows press the same page.
    #[test]
    #[ignore = "requires an isolated X11 display with xdotool"]
    fn a_control_in_a_pressed_box_acts_alone() {
        let name = "worker::tests::pressed_words::hand::a_control_in_a_pressed_box_acts_alone";
        let page =
            include_str!("../../../../engine/core-engine/tests/contract/nested_press.contract");
        in_window(name, contract::compile(page).unwrap(), async {
            let hand = Hand::opened("Log").await;
            hand.click("1", "Share").await;
            hand.shows("Log share").await;
            let terms = find(&hand, "terms").await;
            let place = native::word(&terms).unwrap()[0];
            click(
                &hand,
                &terms,
                (place.x + place.w / 2, place.y + place.h / 2),
            )
            .await;
            hand.shows("Log share terms").await;
            hand.click("1", "Song").await;
            hand.shows("Log share terms card").await;
            // The letters beside the word belong to the box.
            click(&hand, &terms.parent().unwrap(), (4, place.y + place.h / 2)).await;
            hand.shows("Log share terms card card").await;
            hand.0.close();
        });
    }
}
