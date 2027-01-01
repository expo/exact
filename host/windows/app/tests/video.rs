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
    let plan = |height: usize| {
        contract::compile(&format!(
            r#"component App:
  view:
    scroll height={height} width=100:
      column align-items="start":
        for id in ["a", "b", "c", "d", "e"] key=id:
          video "https://example.com/film.mp4" autoplay=true muted=true width=80 height=40
"#
        ))
        .unwrap()
    };
    let app = exact_windows_api::App {
        grants: vec!["net.fetch https://example.com".into()],
        ..Default::default()
    };
    let root = tempfile::tempdir().unwrap();
    for (height, active) in [(200, 4), (80, 2)] {
        let display = launch(root.path(), app.clone(), plan(height), None, || {});
        assert_eq!(display.host.companion().audio.len(), 5);
        assert_eq!(display.active_videos().len(), active);
    }
}

#[test]
fn the_feed_supplies_the_address_and_poster_of_a_visible_row() {
    use std::time::{Duration, Instant};
    let (reply, receive) = std::sync::mpsc::channel();
    let server = serve_each(move |turn| match turn {
        0 => receive.recv().unwrap(),
        _ => include_bytes!("../../../../apps/apple-images/assets/sample.png").to_vec(),
    });
    let playlist = format!("{server}/master.m3u8");
    reply
        .send(
            format!(r#"[{{"id":"first","url":"{playlist}","cover":"{server}/cover.png"}}]"#)
                .into_bytes(),
        )
        .unwrap();
    let source = r#"type Clip = { id: string, url: string, cover: string }

source feed() -> Clip[]:
  url "FEED"

component App:
  resource clips = feed()
  view:
    list virtualized=true height=200 estimated-item-height=100:
      for clip in clips key=clip.id:
        video clip.url poster=clip.cover -exact-video-start="best" autoplay=true muted=true playsinline=true width=200 height=100 object-fit="cover"
"#.replace("FEED", &server);
    let root = tempfile::tempdir().unwrap();
    let mut page = Page::open(|wake| {
        launch(
            root.path(),
            Default::default(),
            contract::compile(&source).unwrap(),
            None,
            wake,
        )
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    while pixel(&page.display, 100, 50) != 0xff0000 {
        page.woken
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("the network poster");
        send(&mut page.display, Input::Tick);
        show(&mut page.display);
    }
    let active = page.display.active_videos();
    assert_eq!(active.len(), 1);
    let node = active[0];
    let rows = page.display.host.companion();
    assert_eq!(rows.audio[&node].source, playlist);
    assert!(rows.videos[&node].best);
    assert_eq!(page.display.box_size(node), (200, 100));
}

#[test]
fn a_lone_video_keeps_its_player_out_of_view() {
    let plan = contract::compile(
        r#"component App:
  state faded = false
  action fade:
    faded = true
  view:
    scroll height=100 width=100 testId="port":
      column:
        button "Fade" press=fade testId="fade"
        box height=40 opacity=(faded ? 0 : 1):
          video "https://example.com/film.mp4" autoplay=true width=80 height=40
        box height=400
"#,
    )
    .unwrap();
    let app = exact_windows_api::App {
        grants: vec!["net.fetch https://example.com".into()],
        ..Default::default()
    };
    let root = tempfile::tempdir().unwrap();
    let mut display = launch(root.path(), app, plan, None, || {});
    let shown = display.active_videos();
    assert_eq!(shown.len(), 1);
    click(&mut display, "fade");
    show(&mut display);
    assert_eq!(display.active_videos(), shown, "faded");
    send(&mut display, Input::Wheel(50, 50, 300.));
    show(&mut display);
    assert_eq!(display.active_videos(), shown, "scrolled away");
}

#[test]
fn an_empty_address_waits_without_a_player() {
    let plan = contract::compile(
        r#"component App:
  state url = ""
  action pick(next: string):
    url = next
  view:
    column align-items="start":
      video url autoplay=true width=80 height=40
      button "Pick" press=pick("https://example.com/film.mp4") testId="pick"
"#,
    )
    .unwrap();
    let app = exact_windows_api::App {
        grants: vec!["net.fetch https://example.com".into()],
        ..Default::default()
    };
    let root = tempfile::tempdir().unwrap();
    let mut display = launch(root.path(), app, plan, None, || {});
    assert_eq!(display.active_videos(), [0; 0]);
    click(&mut display, "pick");
    show(&mut display);
    assert_eq!(display.active_videos().len(), 1);
}

#[test]
fn the_window_opens_only_the_addresses_that_its_package_grants() {
    use exact_windows::Sources;
    let plan = contract::compile(
        r#"component App:
  state url = "https://example.com/film.mp4"
  action pick(next: string):
    url = next
  view:
    video url width=80 height=40
"#,
    )
    .unwrap();
    let app = exact_windows_api::App {
        grants: vec!["net.fetch https://example.com".into()],
        ..Default::default()
    };
    let root = tempfile::tempdir().unwrap();
    let mut files = None;
    begin(root.path(), app, plan, |page| files = page.media(), || {});
    let files = files.unwrap();
    assert!(files.remote("https://example.com/other.m3u8"));
    assert!(!files.remote("https://example.org/film.mp4"));
    assert!(!files.remote("assets/film.mp4"));
}

#[cfg(feature = "modules")]
#[test]
fn a_video_plays_beside_a_pasted_picture() {
    use exact_module_schema::{local, Target};
    use exact_windows::Display;
    use exact_windows_api::{admit, encode, Art};
    use exact_windows_app::{check_linked, modules::*};

    /// Answers with a picture that the app keeps. A test has no clipboard to read.
    struct Paste;
    impl Service for Paste {
        fn invoke(&mut self, _: &Context, name: &str, _: &Fields) -> Result<Json, String> {
            assert_eq!(name, "readImage");
            Ok(serde_json::json!({
                "path": "app:/data/pasted.png", "type": "image/png", "width": 40, "height": 40,
            }))
        }
    }

    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    use exact_core_plan::clipboard_identity::PACKAGE_ID;
    let source = format!(
        r#"use readImage, ClipboardImage from "{PACKAGE_ID}"

component App:
  mutation pasted as shape ClipboardImage
  derive path = match pasted {{ case some(picture) => picture.path ?? "", case none => "" }}
  action paste:
    send pasted = readImage()
  view:
    column align-items="start":
      video "assets/clip.mp4" width=40 height=40
      if path != "":
        image path alt="Pasted picture" width=40 height=40 testId="pasted"
      button "Paste" press=paste testId="paste"
"#
    );
    let assets = tempfile::tempdir().unwrap();
    let manifest = serde_json::json!({
        "app": {"id": "dev.example.paste", "name": "Paste"},
        "packages": [PACKAGE_ID],
        "grants": ["clipboard.read"]
    });
    std::fs::write(assets.path().join("app.json"), manifest.to_string()).unwrap();
    let page = assets.path().join("app.contract");
    std::fs::write(&page, source).unwrap();
    let compiled = contract::compile_path_ported_for_target(&page, "windows").unwrap();
    let contract::PortCompiled::Ordinary(plan, _) = compiled else {
        panic!("the page has no collection")
    };
    let app = exact_windows_api::App {
        providers: Some("this build".into()),
        ..exact_windows_api::describe(assets.path(), false).unwrap()
    };
    std::fs::create_dir(assets.path().join("assets")).unwrap();
    std::fs::copy(
        root.join("host/windows/tests/player/lines.mp4"),
        assets.path().join("assets/clip.mp4"),
    )
    .unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::copy(
        root.join("apps/apple-images/assets/sample.png"),
        data.path().join("pasted.png"),
    )
    .unwrap();
    let runner = admit(&plan, &app).unwrap();
    let art = Art::collect(assets.path(), &plan).unwrap();
    let bytes = encode(&app, &plan, &art).unwrap();
    let id = format!("local/{}", exact_pkg_clipboard::PACKAGE_ID);
    let declared = exact_pkg_clipboard::schema();
    let mut schema = local::clipboard_provider(&plan, &id, declared, Target::Windows).unwrap();
    // The page has no window that could be in front.
    schema.operations[0].requires_foreground = false;
    let schema = serde_json::to_vec(&schema).unwrap();
    let packages = || Ok(vec![Package::linked(&schema, || Box::new(Paste))?]);
    let linked = link("this build", packages, |_| Some(data.path().into()));
    let (_, plan, standard) = check_linked(&bytes, runner, linked).unwrap();
    let mut page = Page::open(|wake| {
        let mut display = Display::with_calls(plan, standard, SIZE, 96, wake).unwrap();
        let mut frame = Some(0x0000ffff);
        display.host.video_pictures_with(
            |key| key.starts_with("\0video/"),
            Box::new(move |_| {
                Some(exact_linux::Picture {
                    width: 1,
                    height: 1,
                    pixels: vec![frame.take()?],
                })
            }),
        );
        display
    });
    click(&mut page.display, "paste");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while page.display.host.find("pasted").is_none() || pixel(&page.display, 20, 60) != 0xff0000 {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        page.woken.recv_timeout(left).expect("the pasted picture");
        send(&mut page.display, Input::Tick);
        show(&mut page.display);
    }
    assert_eq!(pixel(&page.display, 20, 20), 0xff);
}
