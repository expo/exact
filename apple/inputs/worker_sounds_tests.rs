use super::*;
use exact_apple_session::sounds::SoundRecord;

type Seen = Vec<(u32, u64, f64)>;

extern "C" fn collect(context: *mut c_void, record: *const SoundRecord) {
    // SAFETY: the test passes a live `Seen`, and the record outlives the call.
    unsafe { (*context.cast::<Seen>()).push(((*record).kind, (*record).id, (*record).at)) }
}

#[test]
fn sounds_wake_the_player_without_a_scene_and_leave_once() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../semantics/corpus/actions/play-sound.contract"
    );
    let bytes = contract::compile_path(path.as_ref()).unwrap().encode();
    unsafe {
        let session = exact_worker_create_inputs(
            bytes.as_ptr(),
            bytes.len(),
            105,
            390.,
            700.,
            17.,
            Some(measure_fixed),
            ptr::null_mut(),
        );
        assert!(exact_worker_live_clock(session, test_fixed_uptime));
        let wake = attach_wake(session);
        let mut frame = wait_revision(session, &wake);
        let take = || {
            let mut seen = Seen::new();
            commands::exact_worker_take_sounds(session, (&raw mut seen).cast(), Some(collect));
            seen
        };
        let press = |frame: &Revision, button: usize| {
            let button = (frame.nodes.iter())
                .filter(|n| n.flags & exact_scene::flag::PRESSABLE != 0)
                .nth(button)
                .unwrap();
            let target = Target::new(frame.header.revision, button.node, button.generation);
            let seen = *wake.count.lock().unwrap();
            let mut queued = false;
            assert!(exact_worker_press(session, &target, ptr::null(), &mut queued) && queued);
            wake.wait_for_increment(seen, Duration::from_secs(5));
        };
        assert!(take().is_empty());
        press(&frame, 0);
        let plays = take();
        assert_eq!(plays.iter().map(|p| p.1).collect::<Vec<_>>(), [1, 2, 3]);
        // The lent clock holds still, so the second hit is 100 ms after its reading.
        assert!((plays[1].2 - test_fixed_uptime() - 100.).abs() < 1e-3);
        assert!(take().is_empty());
        let changed = wait_revision(session, &wake);
        frame.header = changed.header;
        press(&frame, 1);
        assert!(exact_worker_take(session).is_null());
        let ends: Vec<_> = take().iter().map(|e| (e.0, e.1)).collect();
        assert_eq!(ends, [(2, 2), (2, 1), (2, 3)]);
        exact_worker_free(session);
    }
}

#[cfg(all(exact_sounds, exact_page))]
fn metronome() -> Vec<u8> {
    let plan = contract::compile(r#"type Step = {
  beat: number, src: string, gain: number, group: string, note: number,
  velocity: number, channel: number, duration: number, haptic: string,
}
type Track = { beats: number, loops: number, offset: number, output: string, steps: Step[] }
fn step(beat: number, high: bool) -> Step = Step(beat=beat, src=high ? "assets/click-high.wav" : "assets/click-low.wav", gain=high ? 1 : 0.6, group="", note=high ? 76 : 77, velocity=127, channel=9, duration=0.1, haptic="")
component Metronome:
  state playing = false
  state bpm = 120
  state countIn = true
  derive clicks = [step(0, true), step(1, true), step(2, true), step(3, true)]
  derive tracks = [Track(beats=4, loops=0, offset=0, output="", steps=[step(0, true), step(1, false), step(2, false), step(3, false)])]
  action toggle:
    playing = !playing
  action faster:
    bpm = min(300, bpm + 1)
  sequence click when playing:
    play(tracks, bpm=bpm, from=countIn ? -4 : 0, countIn=clicks)
  view:
    column:
      button press=toggle:
        text (playing ? "Stop" : "Start")
      button "+" press=faster
      text `${bpm}`
"#).unwrap();
    let mut builder = exact_plan::builder::PlanBuilder::from_plan(plan);
    for src in ["assets/click-high.wav", "assets/click-low.wav"] {
        builder.sound(src, 2, 8000, 1, "");
    }
    builder.plan().encode()
}

#[test]
#[cfg(all(exact_sounds, exact_page))]
fn captured_metronome_wakes_the_resident_player_without_a_scene() {
    use crate::captured::both::{exact_session_acknowledge, fire, read_deadline};
    use exact_apple_session::{exact_session_take_sounds, Session};
    use std::{cell::Cell, rc::Rc};
    let bytes = metronome();
    let engine = core_engine(
        &bytes,
        108,
        Box::new(PlatformMeasure(measure_fixed)),
        DEFAULT_VIEWPORT,
    )
    .unwrap();
    let mut session = Session::prepared::<true>(engine).unwrap();
    let clock = Rc::new(Cell::new(0.));
    let now = clock.clone();
    assert_eq!(
        session
            .engine()
            .unwrap()
            .engine
            .live_clock(Box::new(move || now.get())),
        Verdict::Accepted
    );
    let frame = session.take().unwrap();
    let raw = (&raw mut session).cast();
    let take = |session: &mut Session| {
        let mut seen = Seen::new();
        unsafe { exact_session_take_sounds(session, (&raw mut seen).cast(), Some(collect)) };
        seen
    };
    unsafe {
        assert!(exact_session_acknowledge(raw, &receipt(&frame)));
        let button = frame
            .nodes
            .iter()
            .find(|n| n.flags & exact_scene::flag::PRESSABLE != 0)
            .unwrap();
        assert!(session.post(Event::Press { node: button.node }));
        assert!(session.run());
        let changed = session.take().unwrap();
        assert_eq!(take(&mut session), [(0, 1, 0.), (0, 2, 500.)]);
        assert!(exact_session_acknowledge(raw, &receipt(&changed)));
        let (mut at, mut leeway, mut arm) = (0., 0., ptr::null_mut());
        assert!(read_deadline(raw, 0., &mut at, &mut leeway, &mut arm));
        assert_eq!(at, 500.);
        clock.set(at);
        let mut ran = false;
        assert!(fire(raw, arm, at, &mut ran) && ran);
        crate::captured::exact_armed_deadline_release(arm);
        assert!(session.take().is_none());
        assert_eq!(take(&mut session), [(0, 3, 1000.)]);
        extern "C" {
            fn exact_session_window_visibility(
                raw: *mut c_void,
                focused: bool,
                hidden: bool,
            ) -> i32;
        }
        clock.set(625.);
        assert_eq!(exact_session_window_visibility(raw, false, true), 1);
        assert_eq!(take(&mut session), [(2, 3, 625.)]);
        assert_eq!(exact_session_window_visibility(raw, true, false), 0);
        assert!(take(&mut session).is_empty());
        assert!(!read_deadline(raw, 625., &mut at, &mut leeway, &mut arm));
    }
}

#[test]
#[cfg(all(exact_sounds, exact_page))]
fn metronome_refills_without_a_frame_and_stays_stopped_after_background() {
    static NOW: AtomicUsize = AtomicUsize::new(50_000);
    unsafe extern "C" fn uptime() -> f64 {
        NOW.load(Ordering::Relaxed) as f64
    }
    let bytes = metronome();
    unsafe {
        let session = grid_worker(&bytes, 107, 17.);
        assert!(exact_worker_live_clock(session, uptime));
        let wake = attach_wake(session);
        let take = || {
            let mut seen = Seen::new();
            commands::exact_worker_take_sounds(session, (&raw mut seen).cast(), Some(collect));
            seen
        };
        let first = wait_revision(session, &wake);
        let press = |frame: &Revision, index| {
            let button = first
                .nodes
                .iter()
                .filter(|n| n.flags & exact_scene::flag::PRESSABLE != 0)
                .nth(index)
                .unwrap();
            let target = Target::new(frame.header.revision, button.node, button.generation);
            let mut queued = false;
            assert!(exact_worker_press(session, &target, ptr::null(), &mut queued) && queued);
            wait_revision(session, &wake)
        };
        let due = || {
            let mut arm = ptr::null_mut();
            let mut at = 0.;
            exact_worker_deadline(session, uptime(), &mut at, ptr::null_mut(), &mut arm)
                .then_some((at, arm))
        };
        let settle = || {
            (*session.cast::<WorkerSession>())
                .worker
                .as_ref()
                .unwrap()
                .turns(0)
                .unwrap();
        };
        let running = press(&first, 0);
        assert_eq!(take(), [(0, 1, 50_000.), (0, 2, 50_500.)]);
        // UIKit allows playback while the page itself remains hidden.
        (*session.cast::<WorkerSession>())
            .queue_signal(WorkerSignal::Page {
                focused: false,
                hidden: true,
                stop_sequence: false,
            })
            .unwrap();
        settle();
        assert!(take().is_empty());
        for i in 1..=3 {
            let (at, arm) = due().unwrap();
            assert_eq!(at, 50_000. + i as f64 * 500.);
            NOW.store(at as usize, Ordering::Relaxed);
            let mut queued = false;
            assert!(exact_worker_wake(session, arm, at, &mut queued) && queued);
            crate::captured::exact_armed_deadline_release(arm);
            settle();
            assert!(exact_worker_take(session).is_null());
            assert_eq!(take(), [(0, 2 + i, at + 500.)]);
        }
        assert_eq!(exact_worker_window_visibility(session, true, false), 0);
        settle();
        NOW.store(51_750, Ordering::Relaxed);
        let faster = press(&running, 1);
        let edits = take();
        assert_eq!(edits[0], (2, 5, 51_750.));
        assert!((edits[1].2 - 51_750. - 30_000. / 121.).abs() < 1e-6);
        assert_eq!(exact_worker_window_visibility(session, false, true), 0);
        settle();
        assert_eq!(take(), [(2, 6, 51_750.), (2, 7, 51_750.)]);
        assert!(due().is_none());
        assert_eq!(exact_worker_window_visibility(session, true, false), 0);
        settle();
        assert!(take().is_empty() && due().is_none());
        let stopped = press(&faster, 0);
        assert!(take().is_empty());
        let restarted = press(&stopped, 0);
        assert_eq!(take().len(), 3);
        press(&restarted, 0);
        assert_eq!(take(), [(2, 8, 51_750.), (2, 9, 51_750.), (2, 10, 51_750.)]);
        assert!(due().is_none());
        exact_worker_free(session);
    }
}
