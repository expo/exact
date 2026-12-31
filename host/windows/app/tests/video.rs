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

#[test]
fn two_videos_share_an_address_but_keep_their_frames_and_events() {
    let plan = contract::compile(r#"component App:
  state url = "https://example.com/a.mp4"
  state events = ""
  action replace:
    url = "https://example.com/b.m3u8"
  action failed(reason: string):
    events = events + reason
  action ended:
    events = events + "end"
  view:
    column align-items="start":
      video url poster="assets/sample.png" autoplay=true muted=true -exact-video-start="best" width=40 height=40 error=failed ended=ended
      video "https://example.com/a.mp4" autoplay=true width=40 height=40 ended=ended
      button "Next" press=replace testId="next"
      text events testId="events"
"#).unwrap();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../apps/apple-images");
    let app = exact_windows_api::App {
        grants: vec!["net.fetch https://example.com".into()],
        ..Default::default()
    };
    let mut display = launch(&root, app, plan, None, || {});
    let tracks: Vec<_> = display.host.companion().audio.values().cloned().collect();
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].source, tracks[1].source);
    assert_eq!(pixel(&display, 20, 20), 0xff0000);
    let keys = tracks
        .iter()
        .map(exact_linux::paint::video_key)
        .collect::<Vec<_>>();
    let mut frames = std::collections::HashMap::from([
        (keys[0].clone(), 0x0000ffff),
        (keys[1].clone(), 0x00ff00ff),
    ]);
    display.host.video_pictures_with(
        |key| key.starts_with("\0video/"),
        Box::new(move |key| {
            Some(exact_linux::Picture {
                width: 1,
                height: 1,
                pixels: vec![frames.remove(key)?],
            })
        }),
    );
    show(&mut display);
    assert_eq!(pixel(&display, 20, 20), 0xff);
    assert_eq!(pixel(&display, 20, 60), 0xff00);
    display
        .host
        .audio_event(&tracks[1], AudioEvent::Ended)
        .unwrap();
    click(&mut display, "next");
    display
        .host
        .audio_event(&tracks[0], AudioEvent::Ended)
        .unwrap();
    let next = display.host.companion().audio[&tracks[0].node].clone();
    assert!(next.source.ends_with("b.m3u8"));
    display.host.audio_event(&next, AudioEvent::Error).unwrap();
    show(&mut display);
    assert_eq!(display.host.text("events").as_deref(), Some("enderror"));
    assert_eq!(pixel(&display, 20, 60), 0xff00);
    assert_eq!(pixel(&display, 20, 20), 0xff0000);
}

#[test]
fn only_four_visible_rows_get_players() {
    let plan = contract::compile(
        r#"component App:
  view:
    column align-items="start":
      for id in ["a", "b", "c", "d", "e"] key=id:
        video "https://example.com/film.mp4" autoplay=true muted=true width=80 height=40
"#,
    )
    .unwrap();
    let app = exact_windows_api::App {
        grants: vec!["net.fetch https://example.com".into()],
        ..Default::default()
    };
    let root = tempfile::tempdir().unwrap();
    let display = launch(root.path(), app, plan, None, || {});
    assert_eq!(display.host.companion().audio.len(), 5);
    assert_eq!(display.active_videos().len(), 4);
}
