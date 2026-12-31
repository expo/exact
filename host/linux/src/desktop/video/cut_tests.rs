//! Plays lists of cuts (`-exact-video-cuts`) and reads the frames, the events and the sound.
use super::{
    stream::Guide,
    tests::{part, Window, NUMBERS},
};
use exact_core_engine::VideoFacts;
use exact_plan::EventKind::*;
use gstreamer::{self as gst, prelude::*};
use gstreamer_app::{AppSink, AppSinkCallbacks};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

fn cuts(list: &str) -> VideoFacts {
    VideoFacts {
        cuts: Some(list.into()),
        ..part(0., f64::INFINITY)
    }
}

fn paused(list: &str, time: Option<f64>) -> VideoFacts {
    VideoFacts {
        paused: true,
        time,
        ..cuts(list)
    }
}

/// The second that the last `timeupdate` before each `ended` told.
fn ends(window: &Window) -> Vec<f64> {
    let mut last = -1.;
    let mut ends = Vec::new();
    for &(kind, time) in &window.events {
        match kind {
            Timeupdate => last = time.unwrap(),
            Ended => ends.push(last),
            _ => {}
        }
    }
    ends
}

#[test]
fn seeded_cuts_play_in_order_and_report_the_seconds_of_the_file() {
    let mut window = Window::open(cuts("0:0.5,1:1.5,3:4"));
    window.until("the last end", |w| w.heard(Ended) > 2);
    while window.next(Duration::from_millis(400)) {}
    assert_eq!(window.runs(), [(0, 14), (30, 44), (90, 119)]);
    let story = [Play, Playing, Ended, Ended, Pause, Ended];
    assert_eq!(window.story(), story);
    assert_eq!(ends(&window), [0.5, 1.5, 4.]);
    let times = window.events.iter().filter(|event| event.0 == Timeupdate);
    let mut times = times.map(|event| event.1.unwrap());
    let inside = |t: f64| t <= 0.5 || (1.0..=1.5).contains(&t) || (3.0..=4.).contains(&t);
    assert!(times.all(inside), "{:?}", window.events);
    let lengths = window
        .events
        .iter()
        .filter(|event| event.0 == Durationchange);
    assert_eq!(lengths.collect::<Vec<_>>(), [&(Durationchange, Some(4.))]);

    // Play starts the list again.
    window.player.follow(paused("0:0.5,1:1.5,3:4", None));
    window.player.follow(cuts("0:0.5,1:1.5,3:4"));
    window.until("the first cut again", |w| w.runs().len() > 3);
    assert_eq!(window.frames.last().unwrap().1, 0);
}

/// Each cut is shorter than the time that a part has to be queued in.
#[test]
fn seeded_short_cuts_leave_out_no_frame() {
    let mut window = Window::open(cuts("0.5:0.6,1.5:1.6,2.5:2.6,3.5:3.6"));
    window.until("the last end", |w| w.heard(Ended) > 3);
    while window.next(Duration::from_millis(400)) {}
    assert_eq!(window.runs(), [(15, 17), (45, 47), (75, 77), (105, 107)]);
    assert_eq!(ends(&window), [0.6, 1.6, 2.6, 3.6]);

    // A cut of a millisecond does not take the next one, which touches it, with it.
    let mut window = Window::open(cuts("1:1.001,1.001:1.5"));
    window.until("the last end", |w| w.heard(Pause) > 0 && w.heard(Ended) > 1);
    assert_eq!(window.runs(), [(30, 44)]);
    assert_eq!(ends(&window), [1.001, 1.5]);
}

#[test]
fn seeded_a_move_in_a_list_goes_to_a_second_of_the_file() {
    let list = "1:2,3:3.5";
    let mut window = Window::open(paused(list, Some(1.5)));
    window.past(45);
    // Between two cuts, the next one shows. Behind the last, its last frame does.
    for (second, shown, told) in [(2.5, 90, 3.), (5., 104, 3.5), (0., 30, 1.), (5., 104, 3.5)] {
        window.player.seek(second);
        window.until(&format!("frame {shown} at {told}"), |w| {
            let last = w.events.last().unwrap();
            let there = last.0 == Timeupdate && (last.1.unwrap() - told).abs() < 0.001;
            there && w.frames.last().unwrap().1 == shown
        });
    }
    let opened: Vec<_> = window.frames.iter().map(|frame| frame.1).collect();
    assert_eq!(opened, [45, 90, 104, 30, 104]);
    assert_eq!(window.heard(Ended), 0);
    window.player.follow(VideoFacts {
        time: Some(1.5),
        ..cuts(list)
    });
    window.until("the first cut", |w| w.frames.last().unwrap().1 == 30);

    // A move while the list plays leaves out what lies between and tells no end for it.
    let mut window = Window::open(cuts("0:1,1.5:2,3:4"));
    window.past(5);
    window.player.seek(3.5);
    window.until("the end", |w| w.heard(Pause) > 0 && w.heard(Ended) > 0);
    assert_eq!(window.runs().last(), Some(&(105, 119)));
    assert_eq!(ends(&window), [4.]);
}

#[test]
fn seeded_opening_at_or_past_the_last_cut_holds_the_last_frame() {
    let list = "1:2,3:3.5";
    for (stopped, time) in [(true, Some(5.)), (false, Some(3.5)), (false, Some(3.75))] {
        let mut window = Window::open(VideoFacts {
            paused: stopped,
            time,
            ..cuts(list)
        });
        window.until("the last frame and its time", |w| {
            !w.frames.is_empty() && w.heard(Timeupdate) > 0
        });
        assert_eq!(window.runs(), [(104, 104)]);
        assert_eq!(
            window.events,
            [(Durationchange, Some(4.)), (Timeupdate, Some(3.5))]
        );
        window.player.follow(paused(list, time));
        window.player.follow(VideoFacts { time, ..cuts(list) });
        window.until("play from the first cut", |w| {
            w.heard(Playing) > 0 && w.frames.len() > 1
        });
        assert_eq!(window.story(), [Play, Playing]);
        assert_eq!(window.runs()[1].0, 30);
    }
}

#[test]
fn seeded_a_list_goes_on_after_a_pause_and_at_another_speed() {
    let list = "0:0.5,2:2.5,3:3.5";
    let mut window = Window::open(cuts(list));
    window.past(12);
    window.player.follow(paused(list, None));
    window.until("the pause", |w| w.heard(Pause) > 0);
    while window.next(Duration::from_millis(400)) {}
    let rested = window.frames.last().unwrap().1;
    window.player.follow(VideoFacts {
        rate: 2.,
        ..cuts(list)
    });
    window.until("the end", |w| w.heard(Pause) > 1 && w.heard(Ended) > 2);
    let runs = window.runs();
    // A busy computer can reach the next cut before it pauses.
    assert!(rested < 75, "{rested}");
    assert_eq!((runs[0].0, runs.last().unwrap().1), (0, 104), "{runs:?}");
    let inside = |n: i32| [0..15, 60..75, 90..105].iter().any(|cut| cut.contains(&n));
    assert!(window.frames.iter().all(|frame| inside(frame.1)));
    assert_eq!(ends(&window), [0.5, 2.5, 3.5]);
}

#[test]
fn seeded_a_list_that_the_player_cannot_use_sends_an_error() {
    for list in ["", "1", "-1:2", "1:1", "1:3,2:4", "0:2,", "NaN:2", "3:4.5"] {
        let mut window = Window::open(cuts(list));
        window.until(&format!("error for {list:?}"), |w| w.heard(Error) > 0);
        while window.next(Duration::from_millis(100)) {}
        assert!(window.frames.is_empty(), "{list:?}");
        assert_eq!(window.events, [(Error, None)], "{list:?}");
    }
}

/// Runs a pipeline to its end.
fn make(pipeline: &str) {
    let pipe = gst::parse::launch(pipeline).unwrap();
    pipe.set_state(gst::State::Playing).unwrap();
    let ends = [gst::MessageType::Eos, gst::MessageType::Error];
    let limit = gst::ClockTime::from_seconds(20);
    let end = pipe.bus().unwrap().timed_pop_filtered(limit, &ends);
    assert_eq!(end.unwrap().type_(), gst::MessageType::Eos);
    pipe.set_state(gst::State::Null).unwrap();
}

/// The pictures of `numbers.mp4` with a tone, in a folder that goes with the value.
fn with_tone(sound: &str, seconds: u32) -> (tempfile::TempDir, String) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("tone.mov").to_str().unwrap().to_owned();
    make(&format!(
        "qtmux name=mux ! filesink location={file} \
         filesrc location={NUMBERS} ! qtdemux ! h264parse ! queue ! mux. \
         audiotestsrc freq=600 samplesperbuffer=480 num-buffers={} ! audio/x-raw,rate=48000,channels=1 \
         ! audioconvert ! {sound} ! queue ! mux.",
        seconds * 100
    ));
    (folder, file)
}

/// The sound as a loudspeaker gets it: when each piece plays, in seconds, and its waves.
type Heard = Arc<Mutex<Vec<(f64, Vec<i16>)>>>;

fn microphone() -> (gst::Element, Heard) {
    let caps = gst::Caps::builder("audio/x-raw")
        .field("format", "S16LE")
        .field("rate", 48_000)
        .field("channels", 1);
    let sink = AppSink::builder().caps(&caps.build()).build();
    let heard = Heard::default();
    let keep = heard.clone();
    let hear = move |sink: &AppSink| {
        let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
        let buffer = sample.buffer().unwrap();
        let segment = sample.segment().unwrap().downcast_ref::<gst::ClockTime>();
        let at = segment.unwrap().to_running_time(buffer.pts()).unwrap();
        let bytes = buffer.map_readable().unwrap();
        let waves = bytes.chunks_exact(2);
        let waves = waves.map(|wave| i16::from_le_bytes([wave[0], wave[1]]));
        let piece = (at.nseconds() as f64 / 1e9, waves.collect());
        keep.lock().unwrap().push(piece);
        Ok(gst::FlowSuccess::Ok)
    };
    sink.set_callbacks(AppSinkCallbacks::builder().new_sample(hear).build());
    (sink.upcast(), heard)
}

#[test]
fn seeded_the_sound_goes_on_across_the_cuts() {
    gst::init().unwrap();
    sounds_through("audio/x-raw,format=S16LE");
    // Films have AAC, whose decoder needs the piece before the one that it plays.
    if gst::ElementFactory::find("avenc_aac").is_some() {
        sounds_through("avenc_aac");
    }
}

fn sounds_through(encoder: &str) {
    let (_folder, file) = with_tone(encoder, 4);
    let (sink, heard) = microphone();
    let mut guide = Guide::default();
    guide.sound = Some(sink);
    let facts = VideoFacts {
        volume: 1.,
        ..cuts("0:1,2:2.5,3:4")
    };
    let mut window = Window::guided(&file, guide, facts, |_, _| false);
    window.until("the last end", |w| w.heard(Ended) > 2);
    assert_eq!(window.runs(), [(0, 29), (60, 74), (90, 119)]);
    let heard = heard.lock().unwrap();
    let seconds = |waves: &[i16]| waves.len() as f64 / 48_000.;
    for pair in heard.windows(2) {
        let gap = pair[1].0 - pair[0].0 - seconds(&pair[0].1);
        assert!(gap.abs() < 0.002, "{gap} s at {}", pair[1].0);
    }
    let waves: Vec<i16> = heard.iter().flat_map(|piece| piece.1.clone()).collect();
    assert!((2.45..2.55).contains(&seconds(&waves)), "{}", waves.len());
    // An encoder can put a silence before the tone, which is not longer than one of its pieces.
    let silent = |waves: &[i16]| waves.iter().all(|wave| wave.abs() < 1000);
    let silent = (0..waves.len() / 48).filter(|ms| silent(&waves[ms * 48..][..48]));
    let silent: Vec<_> = silent.filter(|ms| *ms > 21).collect();
    assert!(silent.is_empty(), "{encoder}: silent at {silent:?} ms");
}

/// The pictures of the file end at 4 seconds. The sound of a cut plays to its end all the same.
#[test]
fn seeded_a_cut_with_sound_alone_ends_too() {
    gst::init().unwrap();
    let (_folder, file) = with_tone("audio/x-raw,format=S16LE", 7);
    for (list, expected, duration) in [
        ("3.5:3.8,4.5:6,6.2:6.5", [3.8, 6., 6.5], 2.1),
        ("3.5:3.8,4.5:5.5,5.5:6.5", [3.8, 5.5, 6.5], 2.3),
    ] {
        let (sink, heard) = microphone();
        let mut guide = Guide::default();
        guide.sound = Some(sink);
        let facts = cuts(list);
        let mut window = Window::guided(&file, guide, facts, |_, _| false);
        window.until("the last end", |w| w.heard(Pause) > 0 && w.heard(Ended) > 2);
        assert_eq!(ends(&window), expected);
        let heard = heard.lock().unwrap();
        let waves: usize = heard.iter().map(|piece| piece.1.len()).sum();
        let seconds = waves as f64 / 48_000.;
        assert!((seconds - duration).abs() < 0.05, "{list}: {seconds}");
    }
}

#[cfg(all(feature = "reads", feature = "context-menus"))]
mod window {
    use crate::desktop::{
        layers::tests::{alone, Hand},
        start,
        video::{feed_tests::below, View},
        LaunchUrl,
    };
    use gtk4::{
        gdk::prelude::TextureExt, gdk::prelude::TextureExtManual, prelude::*, subclass::prelude::*,
    };

    const PREVIEW: &str = r#"component App:
  state cuts = "1:1.5,2.5:3"
  state from = 0
  state ends = 0
  state failed = "no"
  action over:
    ends = ends + 1
  action broke(why: string):
    failed = why
  action longer:
    from = 2.75
    cuts = "1:1.5,2.5:3.5"
  action broken:
    cuts = "2:1"
  action mended:
    from = 0
    cuts = "0:0.2"
  view:
    column:
      video "assets/cuts.mp4" -exact-video-cuts=cuts currentTime=from autoplay=true muted=true ended=over error=broke width=256 height=64
      button "Longer" press=longer
      button "Broken" press=broken
      button "Mended" press=mended
      text `Ended ${ends}`
      text `Failed ${failed}`
"#;

    /// The number of the frame that the view shows, counted from 0.
    fn shown(view: &View) -> Option<i32> {
        let picture = view.imp().picture.borrow().clone()?;
        let (w, h) = (picture.width() as usize, picture.height() as usize);
        let mut pixels = vec![0; w * h * 4];
        picture.download(&mut pixels, w * 4);
        let bit = |i: usize| i32::from(pixels[(h / 2 * w + (2 * i + 1) * w / 16) * 4] > 127);
        Some((0..8).fold(0, |all, i| all * 2 + bit(i)) - 1)
    }

    async fn preview() {
        let hand = Hand::opened("Ended 0").await;
        let view = below::<View>(hand.0.upcast_ref()).remove(0);
        hand.shows("Ended 2").await;
        hand.eventually(|_| shown(&view) == Some(89)).await;
        // The new preview starts at the second that the app names, and the last picture stays
        // until then.
        hand.click("1", "Longer").await;
        hand.eventually(|_| {
            let shown = shown(&view).expect("a picture");
            assert!(shown == 89 || (82..105).contains(&shown), "{shown}");
            shown == 104
        })
        .await;
        hand.shows("Ended 3").await;
        hand.click("1", "Broken").await;
        hand.shows("Failed error").await;
        assert_eq!(shown(&view), Some(104));
        hand.click("1", "Mended").await;
        hand.shows("Ended 4").await;
        hand.eventually(|_| shown(&view) == Some(5)).await;
        hand.0.close();
    }

    #[test]
    #[ignore = "requires an isolated X11 display with xdotool"]
    fn seeded_a_window_starts_another_list_where_the_app_says() {
        // The window reads the files beside its program.
        let program = std::env::current_exe().unwrap();
        let root = program.parent().unwrap();
        std::fs::create_dir_all(root.join("assets")).unwrap();
        std::fs::copy(super::NUMBERS, root.join("assets/cuts.mp4")).unwrap();
        let name =
            "video::cut_tests::window::seeded_a_window_starts_another_list_where_the_app_says";
        alone(name, preview(), |name| {
            let plan = contract::compile(PREVIEW).unwrap();
            let mut app = exact_linux_api::describe(root, &plan, false).unwrap();
            app.name = name;
            start::show::<false, ()>(app, plan, LaunchUrl::default(), false, |_| Ok(()))
        });
    }
}

#[cfg(feature = "origin")]
const TRIM: &str = r#"component App:
  state cuts = "1:5,7:10"
  state heard = 0
  state at = 0
  action tick(second: number):
    heard = heard + 1
    at = second
  action trim:
    cuts = "1:5,7:9"
  view:
    column:
      video "assets/character.mp4" -exact-video-cuts=cuts autoplay=true timeupdate=tick width=320 height=180
      button "Trim" press=trim
      text `Heard ${heard} at ${at}`
"#;

/// The player of the old list still talks when the app has set another.
#[cfg(feature = "origin")]
#[test]
fn seeded_an_app_hears_nothing_from_the_list_that_it_replaced() {
    use super::Event;
    use crate::desktop::{
        close_tests::page_worker,
        origin::tests::{target, wait_for},
        worker::Frame,
        Action,
    };
    page_worker(TRIM, |input, pages| {
        let video = |f: &Frame| {
            let mut videos = f.controls.iter();
            videos.find_map(|c| Some((c.target, c.video.as_ref()?.facts.cuts.clone())))
        };
        let frame = wait_for(input, pages, |f| target(f, "Trim").is_some());
        let (preview, old) = video(&frame).unwrap();
        assert_eq!(old.as_deref(), Some("1:5,7:10"));
        input.send(Action::Presented(frame.receipt.id)).unwrap();
        let trim = target(&frame, "Trim").unwrap();
        input.send(Action::Press(trim)).unwrap();
        let new = Some("1:5,7:9".to_owned());
        let frame = wait_for(input, pages, |f| video(f).is_some_and(|v| v.1 == new));
        input.send(Action::Presented(frame.receipt.id)).unwrap();
        for (cuts, second) in [(old, 9.5), (new, 1.5)] {
            let event = Event {
                target: preview,
                source: "assets/character.mp4".into(),
                cuts,
                kind: Timeupdate,
                time: Some(second),
            };
            input.send(Action::Played(Box::new(event))).unwrap();
        }
        wait_for(input, pages, |f| target(f, "Heard 1 at 1.5").is_some());
    });
}

/// How long a cut takes. It needs a computer with little else to do.
#[test]
#[ignore = "measures the time between two frames"]
fn seeded_the_frames_across_a_cut_are_one_frame_apart() {
    let mut window = Window::open(cuts("0:0.5,2.5:3,3.5:4"));
    window.until("the last end", |w| w.heard(Ended) > 2);
    let longest = window.longest();
    println!("{:?}, the longest wait {longest:?}", window.runs());
    assert!(longest < Duration::from_millis(50), "{longest:?}");
}
