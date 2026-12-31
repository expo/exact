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
            r#"button "Add note" press=add disabled=(draft.trim() == "" || pending(added)) testId="add""#,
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
                target: hero,
                source: "assets/character.mp4".into(),
                cuts: None,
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

#[test]
fn seeded_a_video_of_the_last_account_cannot_reach_the_next_screen() {
    let source = fixture::NOTES
        .replacen(
            "column gap=8:",
            r#"column gap=8:
      video "assets/character.mp4" id="hero" autoplay=true ended=again width=240 height=100
      text `Ended ${times}`"#,
            1,
        )
        .replacen(
            "  view:",
            "  state times = 0
  action again:
    times = times + 1
    fastSeek(\"hero\", 3.5)
  view:",
            1,
        );
    signed_in(&source, |input, pages, shown, _, _| {
        let send = |a| input.send(a).unwrap();
        let hero = |f: &Frame| {
            f.controls
                .iter()
                .find(|c| c.video.is_some())
                .unwrap()
                .target
        };
        let ended = |target| {
            send(Action::Played(Box::new(Event {
                target,
                source: "assets/character.mp4".into(),
                cuts: None,
                kind: Ended,
                time: None,
            })))
        };
        // The clip ends twice and the person signs out before the window shows the first end.
        ended(hero(&shown));
        let first = wait_for(input, pages, |f| target(f, "Ended 1").is_some());
        ended(hero(&shown));
        send(Action::Press(target(&first, "Sign out").unwrap()));
        send(Action::Presented(first.receipt.id));
        wait_for(input, pages, |f| matches!(f.screen, Screen::Waiting));
        let locked = wait_for(input, pages, |f| target(f, "Sign in").is_some());
        let next = hero(&locked);
        assert!(target(&locked, "Sign in").is_some());
        assert_eq!(locked.seeks, []);
        // Only the visit tells the two videos apart.
        let node = |t: Target| (t.node, t.generation);
        assert_eq!(node(hero(&shown)), node(next));
        send(Action::Presented(locked.receipt.id));
        ended(hero(&shown));
        send(Action::Size(520, 450));
        let still = wait_for(input, pages, |f| f.size == (520, 450));
        assert!(target(&still, "Ended 0").is_some());
        send(Action::Presented(still.receipt.id));
        ended(next);
        let heard = wait_for(input, pages, |f| target(f, "Ended 1").is_some());
        assert_eq!(heard.seeks, [(next.node, 3.5)]);
    });
}
