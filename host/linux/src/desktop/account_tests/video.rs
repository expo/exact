//! A video in the window of an account (LLP 1042).
use super::*;
use crate::desktop::video::Event;
use exact_plan::EventKind::{Ended, Playing};

#[test]
fn seeded_a_video_in_an_account_window_hears_and_moves() {
    let source = fixture::NOTES
        .replace(
            "  action add:",
            r#"  state from = 0
  state second = 0
  action next:
    from = 2.5
  action runs(at: number):
    second = at
  action now:
    fastSeek("hero", 3.5)
  action add:"#,
        )
        .replace(
            r#"button "Add note" press=add testId="add""#,
            r#"video "assets/character.mp4" id="hero" autoplay=true startTime=from endTime=5 ended=next playing=runs width=240 height=100
          button "Now" press=now
          text `At ${second}`"#,
        );
    signed_in(&source, |input, pages, shown, _, _| {
        let video = |f: &Frame| {
            let mut videos = f.controls.iter();
            videos.find_map(|c| Some((c.target, c.video.as_ref()?.facts.part)))
        };
        let (hero, part) = video(&shown).unwrap();
        assert_eq!(part, [0., 5.]);
        for (kind, time) in [(Playing, Some(1.5)), (Ended, None)] {
            let event = Event {
                key: (hero.node, hero.generation),
                source: "assets/character.mp4".into(),
                kind,
                time,
            };
            input.send(Action::Played(Box::new(event))).unwrap();
        }
        let frame = wait_for(input, pages, |f| {
            target(f, "At 1.5").is_some() && video(f).unwrap().1 == [2.5, 5.]
        });
        input.send(Action::Presented(frame.receipt.id)).unwrap();
        let now = target(&frame, "Now").unwrap();
        input.send(Action::Press(now)).unwrap();
        let moved = wait_for(input, pages, |f| !f.seeks.is_empty());
        assert_eq!(moved.seeks, [(hero.node, 3.5)]);
    });
}
