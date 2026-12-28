//! `elementsFromPoint` in a real window (LLP 1172.002 E7).
use super::super::layers::tests::{in_window, labelled, Hand};
use super::*;

const PAGE: &str = r#"component App:
  state seen = "Saw nothing"
  action look(id: string):
    let at = frame(id)
    seen = `Saw ${elementsFromPoint(at.x + 5, at.y + 5).join(" ")}`
  view:
    column id="page" width="100%" position="relative":
      view id="mark" position="absolute" right=0 top=0 width=80 height=40
      scroll id="feed" width=200 height=100:
        column id="first" height=80 flex-shrink=0
        column id="second" height=500 flex-shrink=0:
          text "Down"
          view id="pin" position="fixed" right=0 top=0 width=80 height=40
      scroll id="rail" width=200 height=40 overflow="auto":
        row width=1000 height=20 flex-shrink=0:
          column id="left" width=200 height=20 flex-shrink=0
          column id="right" width=800 height=20 flex-shrink=0:
            text "Across"
      view id="pile" position="relative" width=200 height=20:
        view id="high" z-index=2 position="absolute" top=0 left=0 width=50 height=20
        view id="low" position="absolute" top=0 left=0 width=50 height=20
      view id="frame" position="relative" overflow="hidden" width=100 height=40 border-width=10 border-style="solid":
        view id="wide" position="absolute" top=-10 left=-10 width=80 height=40
      button "Look pile" press=look("pile")
      button "Look frame" press=look("frame")
      button "Look feed" press=look("feed")
      button "Look rail" press=look("rail")
      button "Look mark" press=look("mark")
      text seen
"#;

async fn look_under_points() {
    let hand = Hand::opened("Look feed").await;
    // No event tells that the engine has heard of a movement, so ask until it has.
    let looks = async |id: &str, answer: &str| {
        for _ in 0..100 {
            let label = labelled(hand.0.upcast_ref(), &format!("Look {id}")).unwrap();
            let button = label.ancestor(gtk4::Button::static_type()).unwrap();
            button.downcast::<gtk4::Button>().unwrap().emit_clicked();
            glib::timeout_future(std::time::Duration::from_millis(20)).await;
            if labelled(hand.0.upcast_ref(), &format!("Saw {answer}")).is_some() {
                return;
            }
        }
        panic!("{id} never came to {answer}");
    };
    let port = |text: &str| {
        let inside = labelled(hand.0.upcast_ref(), text).unwrap();
        let port = inside.ancestor(ScrolledWindow::static_type()).unwrap();
        port.downcast::<ScrolledWindow>().unwrap()
    };
    looks("feed", "first feed page").await;
    looks("rail", "left rail page").await;
    looks("mark", "pin mark page").await;
    looks("pile", "high low pile page").await;
    // The border of a box does not show what the box clips.
    looks("frame", "frame page").await;
    port("Down").vadjustment().set_value(200.);
    port("Across").hadjustment().set_value(300.);
    looks("feed", "second feed page").await;
    looks("rail", "right rail page").await;
    looks("mark", "pin mark page").await;
    hand.0.close();
}

#[test]
#[ignore = "requires an isolated X11 display with xdotool"]
fn a_point_finds_what_a_scroller_shows_there_and_a_fixed_box() {
    in_window(
        "scroll::point_tests::a_point_finds_what_a_scroller_shows_there_and_a_fixed_box",
        contract::compile(PAGE).unwrap(),
        look_under_points(),
    );
}
