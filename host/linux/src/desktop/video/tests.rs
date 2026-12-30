//! Reads the pictures that a window gets. Each frame of `numbers.mp4` has its number, counted from
//! 1, in eight squares: 30 frames a second for 4 seconds, with a key frame at each second.
use super::player::{Player, Said};
use exact_core_engine::VideoFacts;
use exact_plan::EventKind::{self, *};
use std::{
    sync::mpsc::{channel, Receiver},
    time::{Duration, Instant},
};

const NUMBERS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../web/tests/fixtures/video-part/assets/numbers.mp4"
);

fn part(start: f64, end: f64) -> VideoFacts {
    VideoFacts {
        source: "assets/numbers.mp4".into(),
        paused: false,
        repeats: false,
        volume: 0.,
        time: None,
        part: [start, end],
    }
}

struct Window {
    player: Player,
    said: Receiver<(Instant, Said)>,
    frames: Vec<(Instant, i32)>,
    events: Vec<(EventKind, Option<f64>)>,
}

impl Window {
    fn open(facts: VideoFacts) -> Self {
        Self::busy(facts, |_, _| false)
    }

    /// Opens a player whose thread is busy for a moment after each event that `slow` picks.
    fn busy(
        facts: VideoFacts,
        slow: impl Fn(EventKind, Option<f64>) -> bool + Send + Sync + 'static,
    ) -> Self {
        let (tx, said) = channel();
        let uri = gtk4::glib::filename_to_uri(NUMBERS, None)
            .unwrap()
            .to_string();
        let player = Player::open(uri, facts, move |said| {
            let slow = matches!(said, Said::Event(kind, time) if slow(kind, time));
            let _ = tx.send((Instant::now(), said));
            if slow {
                std::thread::sleep(Duration::from_millis(400));
            }
        });
        Self {
            player,
            said,
            frames: Vec::new(),
            events: Vec::new(),
        }
    }

    /// Reads the next thing that the player says, or nothing for `wait`.
    fn next(&mut self, wait: Duration) -> bool {
        let Ok((at, said)) = self.said.recv_timeout(wait) else {
            return false;
        };
        match said {
            Said::Event(kind, time) => self.events.push((kind, time)),
            Said::Picture(picture) => {
                let (w, h) = (picture.size.0 as usize, picture.size.1 as usize);
                let bit = |i: usize| {
                    let x = (2 * i + 1) * w / 16;
                    i32::from(picture.rgbx[h / 2 * picture.stride + x * 4] > 127)
                };
                let number = (0..8).fold(0, |all, i| all * 2 + bit(i)) - 1;
                // A move shows its first picture before the clock runs, and again when it does.
                if self.frames.last().is_none_or(|last| last.1 != number) {
                    self.frames.push((at, number));
                }
            }
        }
        true
    }

    fn until(&mut self, what: &str, ready: impl Fn(&Self) -> bool) {
        while !ready(self) {
            let heard = self.next(Duration::from_secs(20));
            assert!(heard, "no {what}: {:?} {:?}", self.runs(), self.events);
        }
    }

    fn past(&mut self, number: i32) {
        self.until(&format!("frame {number}"), |w| {
            w.frames.last().is_some_and(|last| last.1 >= number)
        });
    }

    /// The first and last frame of each stretch without a gap.
    fn runs(&self) -> Vec<(i32, i32)> {
        let mut runs: Vec<(i32, i32)> = Vec::new();
        for &(_, number) in &self.frames {
            match runs.last_mut() {
                Some(run) if run.1 + 1 == number => run.1 = number,
                _ => runs.push((number, number)),
            }
        }
        runs
    }

    fn heard(&self, kind: EventKind) -> usize {
        self.events.iter().filter(|event| event.0 == kind).count()
    }

    /// The events without the reports of the time.
    fn story(&self) -> Vec<EventKind> {
        let events = self.events.iter().map(|event| event.0);
        events
            .filter(|kind| !matches!(kind, Timeupdate | Durationchange))
            .collect()
    }

    /// The longest time between two pictures.
    fn longest(&self) -> Duration {
        let pairs = self.frames.windows(2).map(|pair| pair[1].0 - pair[0].0);
        pairs.max().unwrap()
    }
}

#[test]
fn seeded_a_part_shows_its_first_and_last_frame_and_ends_once() {
    let mut window = Window::open(part(1., 2.));
    window.until("end", |w| w.heard(Ended) > 0);
    // The player rests, so nothing more comes.
    while window.next(Duration::from_millis(400)) {}
    assert_eq!(window.runs(), [(30, 59)]);
    assert_eq!(window.story(), [Play, Playing, Pause, Ended]);
    let last = window.events.iter().rfind(|event| event.0 == Timeupdate);
    assert_eq!(last, Some(&(Timeupdate, Some(2.))));
    assert!(window.events.contains(&(Durationchange, Some(4.))));
    // Play starts the part again.
    let mut facts = part(1., 2.);
    facts.paused = true;
    window.player.follow(facts);
    window.player.follow(part(1., 2.));
    window.until("second end", |w| w.heard(Ended) > 1);
    assert_eq!(window.runs(), [(30, 59), (30, 59)]);
}

#[test]
fn seeded_a_part_that_touches_goes_on_and_one_from_elsewhere_follows_at_the_end() {
    let mut window = Window::open(part(0., 1.));
    window.past(10);
    window.player.follow(part(1., 2.));
    window.past(40);
    window.player.follow(part(0.5, 1.));
    window.until("jump", |w| w.runs().len() > 1);
    window.until("end", |w| w.heard(Pause) > 0 && w.heard(Ended) > 2);
    assert_eq!(window.runs(), [(0, 59), (15, 29)]);
    assert_eq!(window.story(), [Play, Playing, Ended, Ended, Pause, Ended]);
}

#[test]
fn seeded_a_repeat_stays_in_its_part_until_the_app_sets_another() {
    let mut facts = part(1., 1.5);
    facts.repeats = true;
    let mut window = Window::open(facts);
    window.until("fourth round", |w| w.runs().len() > 3);
    assert_eq!(window.story(), [Play, Playing]);
    window.past(43);
    // The next round is queued by now, and does not show.
    window.player.follow(part(3., 4.));
    window.until("end", |w| w.heard(Ended) > 1);
    let runs = window.runs();
    let (last, rounds) = runs.split_last().unwrap();
    assert!(rounds.iter().all(|run| *run == (30, 44)), "{runs:?}");
    assert_eq!(*last, (90, 119));
    assert_eq!(
        window.story(),
        [Play, Playing, Ended, Playing, Pause, Ended]
    );
}

#[test]
fn seeded_a_pause_and_a_move_near_the_end_stay_in_the_part() {
    let paused = |mut facts: VideoFacts| {
        facts.paused = true;
        facts
    };
    let mut window = Window::open(part(0., 1.));
    window.past(27);
    window.player.follow(paused(part(0., 1.)));
    window.until("pause", |w| w.heard(Pause) > 0);
    while window.next(Duration::from_millis(300)) {}
    let rested = window.frames.last().unwrap().1;
    assert!((27..30).contains(&rested), "{rested}");
    // The picture after the one that shows is ready too, and waits.
    let time = window.events.iter().rfind(|event| event.0 == Timeupdate);
    let time = time.unwrap().1.unwrap();
    assert!(f64::from(rested) <= time * 30. + 0.1, "{rested} at {time}");
    window.player.follow(part(0., 1.));
    window.until("end", |w| w.heard(Ended) > 0);
    assert_eq!(window.runs(), [(0, 29)]);

    // A move out of the part ends at its edge, and one into the next part starts that part.
    let mut window = Window::open(paused(part(1., 2.)));
    window.past(30);
    window.player.seek(3.9);
    window.past(59);
    window.player.seek(1.5);
    window.until("frame 45", |w| w.frames.last().unwrap().1 == 45);
    window.player.follow(part(1., 2.));
    window.past(50);
    window.player.follow(part(3., 4.));
    window.player.seek(3.5);
    window.until("end", |w| w.heard(Ended) > 0);
    let runs = window.runs();
    assert_eq!(runs[..2], [(30, 30), (59, 59)]);
    assert_eq!((runs[2].0, runs.last()), (45, Some(&(105, 119))));
    assert!(runs[2].1 < 60, "{runs:?}");
}

/// The player hears of the pause before it hears that the queued round has begun.
#[test]
fn seeded_a_pause_as_the_last_round_ends_is_told_once() {
    let near = |kind, time: Option<f64>| {
        kind == Timeupdate && time.is_some_and(|time| (1.4..1.59).contains(&time))
    };
    let mut facts = part(1., 1.6);
    facts.repeats = true;
    let mut window = Window::busy(facts.clone(), near);
    window.until("report near the end", |w| {
        w.events.iter().any(|&(kind, time)| near(kind, time))
    });
    (facts.repeats, facts.paused) = (false, true);
    window.player.follow(facts);
    window.until("end", |w| w.heard(Ended) > 0);
    assert_eq!(window.story(), [Play, Playing, Pause, Ended]);
}

/// How long a cut takes. It needs a computer with little else to do.
#[test]
#[ignore = "measures the time between two frames"]
fn seeded_the_frames_at_a_cut_are_one_frame_apart() {
    let mut window = Window::open(part(0., 1.));
    window.past(5);
    window.player.follow(part(1., 2.));
    window.past(35);
    let mut facts = part(3., 3.5);
    facts.repeats = true;
    window.player.follow(facts);
    window.until("fourth round", |w| w.runs().len() > 4);
    let longest = window.longest();
    println!("{:?}, the longest wait {longest:?}", window.runs());
    assert!(longest < Duration::from_millis(50), "{longest:?}");
}

#[cfg(feature = "origin")]
const CHARACTER: &str = r#"component App:
  state from = 0
  state to = 2.5
  state ends = 0
  state second = 0
  action next:
    ends = ends + 1
    from = to
    to = to + 2.5
  action runs(at: number):
    second = at
  action now:
    fastSeek("hero", 3.5)
  view:
    column:
      video "assets/character.mp4" id="hero" autoplay=true startTime=from endTime=to ended=next playing=runs width=240 height=320
      button "Now" press=now
      text `Ended ${ends} at ${second}`
"#;

/// The page and its video, without the player: what the app asks reaches the window, and what the
/// player says reaches the app.
#[cfg(feature = "origin")]
#[test]
fn seeded_the_end_of_a_part_runs_an_action_that_sets_the_next() {
    use super::Event;
    use crate::desktop::{
        close_tests::page_worker,
        origin::tests::{target, wait_for},
        worker::Frame,
        Action,
    };
    page_worker(CHARACTER, |input, pages| {
        let video = |f: &Frame| {
            let mut videos = f.controls.iter();
            let found = videos.find_map(|c| Some((c.target, c.video.as_ref()?.facts.clone())));
            found.unwrap()
        };
        let frame = wait_for(input, pages, |f| target(f, "Now").is_some());
        let (hero, facts) = video(&frame);
        assert_eq!((facts.part, facts.paused), ([0., 2.5], false));
        input.send(Action::Presented(frame.receipt.id)).unwrap();
        for (source, kind, time) in [
            ("assets/another.mp4", Ended, None),
            ("assets/character.mp4", Playing, Some(1.5)),
            ("assets/character.mp4", Ended, None),
        ] {
            let event = Event {
                key: (hero.node, hero.generation),
                source: source.into(),
                kind,
                time,
            };
            input.send(Action::Played(Box::new(event))).unwrap();
        }
        let frame = wait_for(input, pages, |f| target(f, "Ended 1 at 1.5").is_some());
        input.send(Action::Presented(frame.receipt.id)).unwrap();
        assert_eq!(video(&frame).1.part, [2.5, 5.]);
        let now = target(&frame, "Now").unwrap();
        input.send(Action::Press(now)).unwrap();
        let moved = wait_for(input, pages, |f| !f.seeks.is_empty());
        assert_eq!(moved.seeks, [(hero.node, 3.5)]);
    });
}
