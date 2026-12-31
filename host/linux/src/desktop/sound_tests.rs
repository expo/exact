//! From a press in a window to what a loudspeaker plays, and when it plays it.
use super::*;
use crate::desktop::{
    close_tests::window_worker,
    origin::tests::{channels, compiled, open_window, target, wait_for, Pages},
    Action, LaunchUrl,
};
use gstreamer_app::{AppSink, AppSinkCallbacks};
use std::{
    path::Path,
    sync::{mpsc::Sender, Mutex},
};

const PADS: &str = r#"sound "assets/low.wav"
sound "assets/high.wav"
component Pads:
  state presses = 0
  action both:
    presses = presses + 1
    playSound("assets/low.wav", at=performanceNow() + 300)
    playSound("assets/high.wav", at=performanceNow() + 400)
  action hit:
    presses = presses + 1
    playSound("assets/low.wav")
  view:
    column:
      button "Both" press=both
      button "Hit" press=hit
      text `Pressed ${presses}`
"#;

/// Makes [`PADS`] an app that keeps records, whose window takes its turns another way.
const RECORDS: &str = r#"      list virtualized=true height=96 estimated-item-height=48:
        for note in notes:
          text note.title height=48
type Note = { id: string, title: string }
collection notes: Note key id origin:
  order (id)
"#;

/// The level of each file on each side, since the middle has the power of one side.
const LOW: f32 = 0.25 * std::f32::consts::FRAC_1_SQRT_2;
const HIGH: f32 = 0.5 * std::f32::consts::FRAC_1_SQRT_2;

/// A file that holds one level for 200 ms.
fn level(level: f64) -> Vec<u8> {
    let frames = RATE / 5;
    let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    for word in [RATE, RATE * 2, 0x0010_0002] {
        file.extend(word.to_le_bytes());
    }
    file.extend(b"data");
    file.extend((frames * 2).to_le_bytes());
    let sample = (level * 32768.) as i16;
    file.extend((0..frames).flat_map(|_| sample.to_le_bytes()));
    file
}

fn files(root: &Path) {
    std::fs::create_dir(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/low.wav"), level(0.25)).unwrap();
    std::fs::write(root.join("assets/high.wav"), level(0.5)).unwrap();
}

/// The left samples that the stand-in for the loudspeaker played, and when each buffer began.
#[derive(Default)]
struct Heard(Vec<(Instant, ClockTime, Vec<f32>)>);

impl Heard {
    fn samples(&self) -> Vec<f32> {
        self.0.iter().flat_map(|(.., left)| left.clone()).collect()
    }

    /// When sample `at` played. A thread can be late to note a buffer and never early, so the
    /// earliest note is the best.
    fn time(&self, at: usize) -> Instant {
        let first = self.0[0].1;
        let notes = self
            .0
            .iter()
            .map(|(seen, pts, _)| *seen - Duration::from(*pts - first));
        notes.min().unwrap() + Duration::from_secs_f64(at as f64 / f64::from(RATE))
    }

    /// Where the level of the left side changes, and what it becomes.
    fn steps(&self) -> Vec<(usize, f32)> {
        let samples = self.samples();
        let edges = (1..samples.len()).filter(|&at| (samples[at] - samples[at - 1]).abs() > 0.01);
        edges.map(|at| (at, samples[at])).collect()
    }
}

/// A window on [`PADS`] whose loudspeaker is a sink that plays by the clock. The first `broken`
/// loudspeakers do not open.
fn pads(
    records: bool,
    broken: usize,
    check: impl FnOnce(&dyn Fn(&str) -> [Instant; 2], &dyn Fn(&dyn Fn(&Heard) -> bool)),
) {
    let root = tempfile::tempdir().unwrap();
    files(root.path());
    let (mut channels, pages) = channels(
        LaunchUrl::default(),
        #[cfg(feature = "commands")]
        false,
    );
    let heard = Arc::new(Mutex::new(Heard::default()));
    let (played, broken) = (heard.clone(), Mutex::new(broken));
    channels.speaker = Speaker {
        folder: root.path().into(),
        open: Arc::new(move || {
            let mut broken = broken.lock().unwrap();
            if *broken > 0 {
                *broken -= 1;
                return Err(glib::bool_error!("no loudspeaker"));
            }
            let played = played.clone();
            let play = move |sink: &AppSink| {
                let (now, sample) = (Instant::now(), sink.pull_sample().unwrap());
                let buffer = sample.buffer().unwrap();
                let bytes = buffer.map_readable().unwrap();
                let samples = bytes.chunks_exact(8);
                let left = samples.map(|both| f32::from_le_bytes(both[..4].try_into().unwrap()));
                let row = (now, buffer.pts().unwrap(), left.collect());
                played.lock().unwrap().0.push(row);
                Ok(gst::FlowSuccess::Ok)
            };
            let sink = AppSink::builder()
                .sync(true)
                .callbacks(AppSinkCallbacks::builder().new_sample(play).build());
            Ok(sink.build().upcast())
        }),
    };
    let check = |input: &Sender<Action>, pages: &mut Pages| {
        let frame = wait_for(input, pages, |f| target(f, "Pressed 0").is_some());
        input.send(Action::Presented(frame.receipt.id)).unwrap();
        let state = std::cell::RefCell::new((pages, 0));
        let press = |name: &str| {
            let (pages, presses) = &mut *state.borrow_mut();
            *presses += 1;
            let sent = Instant::now();
            input
                .send(Action::Press(target(&frame, name).unwrap()))
                .unwrap();
            let next = format!("Pressed {presses}");
            let shown = wait_for(input, pages, |f| target(f, &next).is_some());
            let ran = Instant::now();
            input.send(Action::Presented(shown.receipt.id)).unwrap();
            [sent, ran]
        };
        let until = |done: &dyn Fn(&Heard) -> bool| {
            let limit = Instant::now() + Duration::from_secs(20);
            while !done(&heard.lock().unwrap()) {
                assert!(
                    Instant::now() < limit,
                    "{:?}",
                    heard.lock().unwrap().steps()
                );
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        check(&press, &until);
    };
    if records {
        let (app, envelope) = compiled(root.path(), &format!("{PADS}{RECORDS}"));
        let (input, mut pages, window) = open_window(
            root.path(),
            app,
            envelope,
            (channels, pages),
            #[cfg(any(feature = "script", feature = "providers", feature = "app-code"))]
            None,
        );
        check(&input, &mut pages);
        input.send(Action::End).unwrap();
        return window.join().unwrap().unwrap();
    }
    let app = root.path().join("app.contract");
    std::fs::write(&app, PADS).unwrap();
    let plan = contract::compile_path(&app).unwrap();
    window_worker(plan, (channels, pages), check);
}

#[test]
fn seeded_two_sounds_start_at_their_times_and_overlap() {
    pads(false, 0, |press, until| {
        let [sent, ran] = press("Both");
        until(&|heard| heard.steps().len() == 4);
        until(&|heard| {
            let steps = heard.steps();
            let levels = [LOW, LOW + HIGH, HIGH, 0.];
            for ((_, level), due) in steps.iter().zip(levels) {
                assert!((level - due).abs() < 0.001, "{steps:?}");
            }
            let frames = steps.windows(2).map(|pair| pair[1].0 - pair[0].0);
            let frames: Vec<_> = frames.collect();
            assert!(frames.iter().all(|n| n.abs_diff(4800) <= 1), "{frames:?}");
            // The action ran between the press and its frame.
            let (due, period) = (Duration::from_millis(300), Duration::from_millis(10));
            let played = heard.time(steps[0].0);
            assert!(
                played + period >= sent + due,
                "early by {:?}",
                sent + due - played
            );
            assert!(
                played <= ran + due + period,
                "late by {:?}",
                played - ran - due
            );
            true
        });
    });
}

#[test]
fn seeded_a_press_opens_an_output_again_after_one_that_failed() {
    pads(false, 1, |press, until| {
        press("Hit");
        std::thread::sleep(Duration::from_millis(100));
        press("Hit");
        until(&|heard| heard.steps().len() == 2);
        until(&|heard| {
            let steps = heard.steps();
            // The sound is whole, though the output opened after its time.
            assert!((steps[1].0 - steps[0].0).abs_diff(9600) <= 1, "{steps:?}");
            true
        });
    });
}

#[test]
fn seeded_a_window_that_keeps_records_plays_its_sounds() {
    pads(true, 0, |press, until| {
        press("Both");
        until(&|heard| heard.steps().len() == 4);
    });
}
