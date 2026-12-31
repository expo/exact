use super::super::layers::tests::{in_app, labelled, Hand};
use super::*;

/// The first widget of a type in `widget`, in order.
fn first<W: IsA<Widget>>(widget: &Widget) -> Option<W> {
    if let Some(found) = widget.downcast_ref::<W>() {
        return Some(found.clone());
    }
    std::iter::successors(widget.first_child(), |w| w.next_sibling()).find_map(|w| first(&w))
}

const ASKS: &str = r#"component App:
  state log = "-"
  state draft = ""
  state notes = "Two bags"
  action add(name: string):
    log = `${log}${name}`
  view:
    column gap=8 padding=8:
      button "Page" -exact-menu="file" aria-keyshortcuts="Mod+Enter Mod+K" press=add("p")
      button "Ask" commandfor="ask" command="show-modal"
      text `Log ${log}`
      dialog id="ask" aria-label="Question":
        input bind=draft aria-label="Draft" width=200
        textarea bind=notes aria-label="Notes" width=200 height=60
        button "Confirm" aria-keyshortcuts="Mod+Enter" press=add("c")
        button "More" aria-keyshortcuts="Mod+M" commandfor="more" command="show-modal"
        button "Close" aria-keyshortcuts="Mod+E" commandfor="ask" command="close"
      dialog id="more" aria-label="Details":
        button "Agree" aria-keyshortcuts="Mod+Enter" press=add("a")
        button "Return" aria-keyshortcuts="Mod+E" commandfor="more" command="close"
"#;

async fn answer_by_keyboard() {
    let hand = Hand::opened("Log -").await;
    let root = hand.0.clone().upcast::<Widget>();
    let closed = async |text: &str| {
        for _ in 0..250 {
            if labelled(&root, text).is_none() {
                return;
            }
            glib::timeout_future(std::time::Duration::from_millis(20)).await;
        }
        panic!("{text} still shows");
    };
    let bar = || first::<PopoverMenuBar>(&root).unwrap().is_visible();
    hand.key("ctrl+Return").await;
    hand.shows("Log -p").await;
    assert!(bar());

    // The app counts keys in order, so the log also shows that the page heard none of them.
    hand.click("1", "Ask").await;
    hand.shows("Confirm").await;
    hand.key("ctrl+k").await;
    hand.key("ctrl+Return").await;
    hand.shows("Log -pc").await;
    // The keys of the window stay with the page.
    hand.key("ctrl+w").await;
    // A field in the dialog leaves the shortcut to the button.
    labelled(&root, "").unwrap().grab_focus();
    hand.key("ctrl+Return").await;
    hand.shows("Log -pcc").await;
    // A text view gets no line break from the shortcut, and still gets one from Enter alone.
    let notes = first::<gtk4::TextView>(&root).unwrap();
    notes.grab_focus();
    let lines = || notes.buffer().line_count();
    hand.key("ctrl+Return").await;
    hand.shows("Log -pccc").await;
    assert_eq!(lines(), 1);
    hand.key("Return").await;
    for _ in 0..250 {
        if lines() == 2 {
            break;
        }
        glib::timeout_future(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(lines(), 2);
    assert!(!bar());

    // Only the dialog on top hears.
    hand.key("ctrl+m").await;
    hand.shows("Agree").await;
    hand.key("ctrl+k").await;
    hand.key("ctrl+Return").await;
    hand.shows("Log -pccca").await;
    hand.key("ctrl+e").await;
    closed("Agree").await;
    hand.shows("Confirm").await;
    hand.key("ctrl+Return").await;
    hand.shows("Log -pcccac").await;
    hand.key("ctrl+e").await;
    closed("Confirm").await;
    hand.key("ctrl+k").await;
    hand.shows("Log -pcccacp").await;
    assert!(bar());
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn a_dialog_hears_the_shortcuts_of_its_own_buttons() {
    let name = "commands::tests::a_dialog_hears_the_shortcuts_of_its_own_buttons";
    let plan = contract::compile(ASKS).unwrap();
    in_app(name, plan, answer_by_keyboard(), |app, plan| {
        start::show::<true, ()>(app, plan, LaunchUrl::default(), false, |_| Ok(()))
    });
}
