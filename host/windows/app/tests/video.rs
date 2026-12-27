//! A change to the chosen part alone must reach the decoder.
#![cfg(feature = "video")]
mod support;
use exact_windows::{AudioEvent, Input};
use support::*;

#[test]
fn seeded_changing_only_the_part_preserves_the_track() {
    let page = r#"component App:
  state a = 0
  state b = 2.5
  state again = false
  action next:
    a = 2.5
    b = 4
    again = true
  action jump:
    a = 1
    b = 2
    fastSeek("clip", 1.5)
  view:
    column:
      video "assets/numbers.mp4" id="clip" startTime=a endTime=b autoplay=true muted=true loop=again ended=next width=128 height=32
      button "Jump" testId="jump" press=jump
"#;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../web/tests/fixtures/video-part");
    let mut display = launch(
        &root,
        Default::default(),
        contract::compile(page).unwrap(),
        None,
        || {},
    );
    let (tx, rx) = std::sync::mpsc::channel();
    display
        .host
        .on_media_seek(move |track, at| tx.send((track.clone(), at)).unwrap());
    let first = display.host.companion();
    let track = first.audio.values().next().unwrap().clone();
    assert!(!track.paused);
    assert_eq!(first.playback[&track.node].volume.unwrap(), 0.);
    let part = first.playback[&track.node].part.unwrap();
    assert_eq!(
        (part.start, part.end, part.repeat),
        (Some(0.), Some(2.5), false)
    );
    display.host.audio_event(&track, AudioEvent::Ended).unwrap();
    send(&mut display, Input::Tick);
    let next = display.host.companion();
    assert_eq!(next.audio[&track.node], track);
    let part = next.playback[&track.node].part.unwrap();
    assert_eq!(
        (part.start, part.end, part.repeat),
        (Some(2.5), Some(4.), true)
    );

    click(&mut display, "jump");
    assert_eq!(rx.try_recv().unwrap(), (track.clone(), 1.5));
    let part = display.host.companion().playback[&track.node].part.unwrap();
    assert_eq!((part.start, part.end), (Some(1.), Some(2.)));
}
