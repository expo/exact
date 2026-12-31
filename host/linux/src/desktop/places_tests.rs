use super::*;
use layers::tests::{in_app, Hand};
use std::time::Duration;

fn shown(name: &str, source: &str, hand: impl std::future::Future<Output = ()> + 'static) {
    let plan = contract::compile(source).unwrap();
    in_app(name, plan, hand, |app, plan| {
        start::show::<true, ()>(app, plan, LaunchUrl::default(), false, |_| Ok(()))
    });
}

/// Press each key in turn. Each gives the focus to the control beside it.
async fn press(hand: &Hand, steps: &[(&str, &str)]) {
    for &(key, name) in steps {
        hand.key(key).await;
        hand.focused(name).await;
    }
}

/// Go from the first control around the window, and back.
async fn around(hand: &Hand, stops: &[&str]) {
    let forward = stops[1..].iter().chain(&stops[..1]);
    press(hand, &forward.map(|name| ("Tab", *name)).collect::<Vec<_>>()).await;
    let back = stops.iter().rev();
    press(hand, &back.map(|name| ("shift+Tab", *name)).collect::<Vec<_>>()).await;
}

async fn unfocused(hand: &Hand) {
    hand.eventually(|window| GtkWindowExt::focus(window).is_none())
        .await;
    // GTK could still give the focus away when it draws.
    glib::timeout_future(Duration::from_millis(200)).await;
    assert!(GtkWindowExt::focus(&hand.0).is_none());
}

/// The columns have no widget of their own, so GTK sees their buttons side by side.
const COLUMNS: &str = r#"component App:
  action ask:
    showModal("card")
  view:
    column gap=4:
      row gap=8:
        column width=140:
          button "Left 1"
          button "Left 2"
          row role="toolbar" aria-label="Format":
            button "Bold"
            button "Italic"
          button "Left 3"
        column width=140:
          button "Right 1"
          button "Right 2" press=ask
      row gap=8:
        button "Shown last" order=2
        button "Shown first" order=1
      dialog id="card" aria-label="Card" width=300:
        row gap=8:
          column width=120:
            button "One"
            button "Two"
          column width=120:
            button "Three"
            button "Four" commandfor="card" command="close"
"#;

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn tab_finishes_a_column_before_the_next_on_gtk() {
    let name = "places::tests::tab_finishes_a_column_before_the_next_on_gtk";
    shown(name, COLUMNS, async {
        let hand = Hand::opened("Left 1").await;
        hand.click("1", "Left 1").await;
        hand.focused("Left 1").await;
        let stops = [
            "Left 1",
            "Left 2",
            "Bold",
            "Left 3",
            "Right 1",
            "Right 2",
            "Shown last",
            "Shown first",
        ];
        around(&hand, &stops).await;
        hand.click("1", "Right 2").await;
        hand.focused("One").await;
        around(&hand, &["One", "Two", "Three", "Four"]).await;
        press(&hand, &[("shift+Tab", "Four"), ("space", "Right 2")]).await;
        press(&hand, &[("Tab", "Shown last")]).await;
        hand.0.close();
    });
}

/// The title bar comes between the end of the page and its start.
#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn tab_goes_through_the_title_bar_on_gtk() {
    let source = r#"routes nav:
  home "/" Home:
    note "/note" Note

component App:
  view:
    column:
      outlet

component Home:
  action enter:
    nav = push(nav, "/note")
  view:
    column:
      button "Enter" press=enter

component Note:
  view:
    row gap=8:
      column width=140:
        button "Left 1"
        button "Left 2"
      column width=140:
        button "Right 1"
"#;
    let name = "places::tests::tab_goes_through_the_title_bar_on_gtk";
    shown(name, source, async {
        let hand = Hand::opened("Enter").await;
        hand.click("1", "Enter").await;
        hand.shows("Back").await;
        hand.click("1", "Left 1").await;
        hand.focused("Left 1").await;
        around(&hand, &["Left 1", "Left 2", "Right 1", "Back"]).await;
        hand.0.close();
    });
}

/// A button that hides itself, at once or after a transition, on its own or with its box.
const HIDING: &str = r#"component App:
  state off = ""
  state presses = 0
  action hide(name: string):
    off = name
    presses = presses + 1
  view:
    column gap=4:
      button "First"
      row gap=8:
        column width=140:
          button "At once" visibility=(off == "once" ? "hidden" : "visible") press=hide("once")
          button "Slowly" visibility=(off == "slowly" ? "hidden" : "visible") transition="visibility 200ms" press=hide("slowly")
          column visibility=(off == "box" ? "hidden" : "visible"):
            button "With its box" press=hide("box")
          button "After"
        column width=140:
          button "Beside 1"
          button "Beside 2"
          button "Beside 3"
      row role="toolbar" aria-label="Format":
        button "Bold"
        button "Italic" visibility=(off == "tool" ? "hidden" : "visible") press=hide("tool")
        button "Code"
      text `${presses} presses`
"#;

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn seeded_a_control_that_hides_leaves_its_place_to_tab_on_gtk() {
    let name = "places::tests::seeded_a_control_that_hides_leaves_its_place_to_tab_on_gtk";
    shown(name, HIDING, async {
        let hand = Hand::opened("First").await;
        let steps = [
            ("At once", "Tab", "Slowly"),
            ("Slowly", "Tab", "With its box"),
            ("Slowly", "shift+Tab", "At once"),
            ("With its box", "Tab", "After"),
            ("With its box", "shift+Tab", "Slowly"),
        ];
        for (at, (gone, key, next)) in steps.into_iter().enumerate() {
            hand.click("1", "First").await;
            hand.focused("First").await;
            hand.click("1", gone).await;
            hand.shows(&format!("{} presses", at + 1)).await;
            unfocused(&hand).await;
            // Nothing hears a key that would press the button again.
            hand.key("space").await;
            hand.key(key).await;
            hand.focused(next).await;
            hand.shows(&format!("{} presses", at + 1)).await;
        }
        // In a toolbar the neighbour takes the focus.
        hand.click("1", "Italic").await;
        hand.focused("Code").await;
        press(&hand, &[("Left", "Bold"), ("shift+Tab", "Beside 3")]).await;
        hand.0.close();
    });
}
