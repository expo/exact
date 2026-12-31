//! Notes that start at a time of the session, in a GTK window (LLP 1055.003).
use super::*;

/// The note crosses 200 pixels in two seconds.
fn take(paused: bool, start: &str) -> String {
    format!(
        r##"keyframes pass:
  from translate="0px 0px"
  to translate="200px 0px"
component App:
  state paused = {paused}
  action toggle:
    paused = !paused
  view:
    column width=400 height=300:
      button "Go" press=toggle testId="go" height=40
      box testId="card" width=100 height=40 background-color="#ff0000" animation=(paused ? "pass 2s linear both paused" : "pass 2s linear both") -exact-animation-start-time={start}
"##
    )
}

impl Stage {
    /// How far the note is from its place in the layout.
    fn moved(&self) -> f32 {
        self.seen().1[0] - 50.
    }

    #[track_caller]
    fn at_session(&self, seconds: f64, place: f32) -> Option<f64> {
        let now = self.player.hold_clock(seconds);
        let next = self.player.step(now);
        self.wait();
        assert!((self.moved() - place).abs() < 0.1, "{}", self.moved());
        next.map(|next| next - now)
    }
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_a_note_keeps_the_session_clock_through_a_pause_and_a_late_frame() {
    let mut stage = Stage::open(&take(false, "60000"), "card", 2, true);
    // It sleeps until the start.
    let next = stage.at_session(59., 0.).unwrap();
    assert!((next - 1.).abs() < 1e-6, "{next}");
    assert!(stage.at_session(60.5, 50.).is_some());
    // The last frame was a quarter of a second ago.
    stage.player.hold_clock(60.75);
    stage.next();
    stage.at_session(60.8, 75.);
    assert_eq!(stage.at_session(61., 75.), None);
    stage.player.hold_clock(61.2);
    stage.next();
    stage.at_session(61.25, 125.);
    stage.at_session(61.9, 190.);
    assert_eq!(stage.at_session(63., 200.), None);
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_a_note_that_opens_paused_holds_its_place_and_then_catches_up() {
    // The window shows it a moment after the session began, a second into the note.
    let mut stage = Stage::open(&take(true, "-1000"), "card", 1, true);
    let held = stage.moved();
    assert!((100. ..200.).contains(&held), "{held}");
    assert_eq!(stage.at_session(0.9, held), None);
    stage.next();
    stage.at_session(0.95, 195.);
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_a_note_starts_again_when_only_its_start_changes() {
    let source = take(false, "(paused ? 61000 : 60000)").replace("both paused", "both");
    let mut stage = Stage::open(&source, "card", 1, true);
    stage.at_session(61.5, 150.);
    stage.next();
    stage.at_session(61.5, 50.);
    stage.at_session(62.5, 150.);
}

/// The frames here come from GTK, and one of them is late.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn seeded_the_frame_clock_puts_a_note_at_its_time_of_the_session() {
    let source = take(false, "0")
        .replace("200px", "40000px")
        .replace("2s", "400s");
    let stage = Stage::open(&source, "card", 0, false);
    let clock = stage.state.window.frame_clock().unwrap();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (frames, card, fixed) = (seen.clone(), stage.widget(), stage.state.fixed.clone());
    clock.connect_after_paint(move |clock| {
        let place = card.compute_point(&fixed, &Point::new(0., 0.)).unwrap();
        frames.borrow_mut().push((clock.frame_time(), place.x()));
    });
    for count in [5, 10] {
        while seen.borrow().len() < count {
            glib::MainContext::default().iteration(true);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let zero = stage.player.zero();
    let seen = seen.borrow();
    assert!(
        seen.windows(2).any(|w| w[1].0 - w[0].0 > 190_000),
        "{seen:?}"
    );
    for (time, x) in seen.iter() {
        let place = (time - zero) as f64 / 1e4;
        assert!((f64::from(*x) - place).abs() < 0.1, "{x} for {place}");
    }
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn a_note_mounts_at_its_live_pose_before_the_first_tick() {
    let running = Stage::open(&take(false, "-1000"), "card", 0, true);
    let x = running.moved();
    assert!((100. ..200.).contains(&x), "{x}");
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn a_note_that_ended_before_mount_needs_no_tick() {
    let past = Stage::open(&take(false, "-3000"), "card", 0, true);
    assert_eq!((past.moved(), past.player.resting()), (200., true));
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn a_note_shows_the_live_pose_on_resume_before_the_next_tick() {
    let mut stage = Stage::open(&take(true, "60000"), "card", 1, true);
    stage.at_session(60.5, 0.);
    stage.player.hold_clock(61.25);
    stage.next();
    stage.wait();
    assert_eq!(stage.moved(), 125.);
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn a_note_paused_during_play_keeps_its_place_when_animations_return() {
    let mut stage = Stage::open(&take(false, "60000"), "card", 1, true);
    stage.at_session(60.5, 50.);
    stage.next();
    let settings = stage.state.window.settings();
    settings.set_gtk_enable_animations(false);
    stage.wait();
    let end = stage.moved();
    stage.player.hold_clock(61.25);
    settings.set_gtk_enable_animations(true);
    stage.wait();
    assert_eq!((end, stage.moved()), (200., 50.));
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn a_note_paused_before_its_start_finishes_only_while_animations_are_off() {
    let stage = Stage::open(&take(true, "60000"), "card", 0, true);
    let settings = stage.state.window.settings();
    settings.set_gtk_enable_animations(false);
    stage.wait();
    let end = stage.moved();
    stage.player.hold_clock(61.25);
    settings.set_gtk_enable_animations(true);
    stage.wait();
    assert_eq!((end, stage.moved()), (200., 0.));
}

/// A note that starts on the session clock shares a revision with a box that waits for a frame.
#[gtk4::test]
#[ignore = "requires a GTK display"]
fn a_note_leaves_the_transition_beside_it_to_the_first_frame() {
    let card = r#"box testId="card" width=100 height=40 "#;
    let moves = [
        r#"translate=(on ? "200px 0px" : "0px 0px") transition="translate 2s linear""#,
        r#"transform=(on ? "translateX(200px)" : "translateX(0px)") transition="transform 2s linear""#,
        r#"animation=(on ? "pass 2s linear both" : "none")"#,
    ];
    let note = r#"box width=100 height=40 animation="pass 2s linear both" -exact-animation-start-time=(on ? 59000 : 60000)"#;
    let head = r#"keyframes pass:
  from translate="0px 0px"
  to translate="200px 0px"
component App:
  state on = false
  action toggle:
    on = !on
  view:
    column width=400 height=300:
      button "Go" press=toggle testId="go" height=40
"#;
    for moves in moves {
        for [first, last] in [
            [&format!("{card}{moves}"), note],
            [note, &format!("{card}{moves}")],
        ] {
            let source = format!("{head}      {first}\n      {last}\n");
            let mut stage = Stage::open(&source, "card", 1, true);
            stage.at_session(50., 0.);
            stage.player.hold_clock(60.);
            stage.next();
            stage.wait();
            assert_eq!(stage.moved(), 0., "{source}");
            // The first frame is late, and the box begins with it.
            stage.at_session(60.5, 0.);
            stage.at_session(61., 50.);
            stage.at_session(62., 150.);
            stage.at_session(62.5, 200.);
        }
    }
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn a_note_forgets_a_start_that_the_app_takes_away() {
    let play = r#""pass 2s linear both""#;
    for (animation, start, between) in [
        // It plays on without a start, and again from the same one.
        (play, "(paused ? none : 60000)", 100.),
        (r#"(paused ? "none" : "pass 2s linear both")"#, "60000", 0.),
    ] {
        let source = take(false, start).replace(
            r#"(paused ? "pass 2s linear both paused" : "pass 2s linear both")"#,
            animation,
        );
        // The test steps the clock of a note that keeps its start.
        let clock =
            "      box width=9 height=9 animation=\"pass 2s\" -exact-animation-start-time=0\n";
        let mut stage = Stage::open(&(source + clock), "card", 2, true);
        stage.at_session(60.5, 50.);
        stage.next();
        stage.at_session(61., between);
        stage.player.hold_clock(61.5);
        stage.next();
        stage.wait();
        assert_eq!(stage.moved(), 150., "{start}");
    }
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn a_note_with_a_negative_delay_plays_before_its_start() {
    let source = take(false, "60000").replace("2s linear", "2s linear -1s");
    let mut stage = Stage::open(&source, "card", 2, true);
    stage.at_session(59.5, 50.);
    stage.next();
    stage.at_session(59.75, 50.);
    stage.next();
    stage.at_session(60.5, 150.);
}
