//! A game's page opens with what it saved, beside the save of the game itself (LLP 1231.000 D4).
use super::*;
use crate::desktop::close_tests::window_tests::{showing, until};
use crate::desktop::layers::tests::alone;

/// A game that draws nothing.
struct Blank;

impl Canvas for Blank {
    fn save(&mut self, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn event(&mut self, _: u64, _: u8, _: Point) -> Result<(), String> {
        Ok(())
    }
    fn key(&mut self, _: u64, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn post(&mut self, _: u64, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn draw(
        &mut self,
        (width, height): (u32, u32),
        _: u64,
        _: u64,
    ) -> Result<(crate::Frame, String), String> {
        let pixels = vec![0xff00_0000; (width * height) as usize];
        let frame = crate::Frame {
            width,
            height,
            pixels,
        };
        Ok((frame, String::new()))
    }
}

/// The button of the page. The game's picture has its caption.
fn button(widget: &Widget) -> Option<gtk4::Button> {
    if widget.type_().name() == "ExactDesktopPressable" {
        return widget.clone().downcast().ok();
    }
    std::iter::successors(widget.first_child(), |w| w.next_sibling()).find_map(|w| button(&w))
}

#[test]
#[ignore = "requires a GTK display"]
fn seeded_a_game_opens_with_the_saved_value() {
    let source = r#"component App:
  state count = 1 persist
  action add:
    count = count + 1
  view:
    canvas surface=world() width="100%" height="100%" position="relative":
      column position="absolute" top=12 left=12:
        text `Count ${count}`
        button "Add" press=add
"#;
    let plan = contract::compile(source).unwrap();
    let opened = Rc::<Cell<u32>>::default();
    let launches = opened.clone();
    alone(
        "world::tests::seeded_a_game_opens_with_the_saved_value",
        async move {
            for launch in 1..=3 {
                until("the next launch", || launches.get() == launch).await;
                let page = || showing(&format!("Count {launch}")).pop();
                until("the saved count", || page().is_some()).await;
                let window = page().unwrap();
                button(window.upcast_ref()).unwrap().emit_clicked();
                let after = format!("Count {}", launch + 1);
                until(&after, || showing(&after).len() == 1).await;
                window.close();
            }
        },
        |name| {
            (1..=3).try_for_each(|launch| {
                opened.set(launch);
                show(
                    name.clone(),
                    plan.clone(),
                    api::Images::default(),
                    false,
                    Transport::Cairo,
                    false,
                    app_folder("test.app", false),
                    |_| Ok(Some(Blank)),
                )
            })
        },
    );
}
