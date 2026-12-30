//! Pictures decode near the view, into the pixels of their boxes (LLP 1271.003 D1).
#![cfg(feature = "standard")]
#[path = "../../../linux/tests/photos/large.rs"]
mod large;
mod support;
use exact_windows::{status::Face, Input};
use exact_windows_api::describe;
use large::{jpeg, near, png, TURNED};
use std::path::Path;
use std::time::Duration;
use support::*;

const QUIET: Duration = Duration::from_millis(400);

/// Open `source` in an app whose package has this picture as `assets/a.png`.
fn app(picture: Vec<u8>, source: &str) -> Page {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("assets")).unwrap();
    std::fs::write(root.path().join("assets/a.png"), picture).unwrap();
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../apps/apple-images");
    let (app, plan) = (describe(&apps, false), contract::compile(source));
    Page::open(|wake| launch(root.path(), app.unwrap(), plan.unwrap(), None, wake))
}

/// Take wakes until none comes for a while. Returns how many came, of which few may.
fn settle(page: &mut Page) -> usize {
    let mut woken = 0;
    while page.woken.recv_timeout(QUIET).is_ok() {
        send(&mut page.display, Input::Tick);
        show(&mut page.display);
        woken += 1;
        assert!(woken < 12, "the page never rests");
    }
    woken
}

fn rgb(color: u32) -> [u8; 3] {
    let [_, r, g, b] = color.to_be_bytes();
    [r, g, b]
}

#[test]
fn a_turned_png_gets_the_pixels_of_its_box() {
    let web = serve(png(400, 100, 6));
    for source in ["assets/a.png", &web] {
        let page = format!(
            r#"component App:
  view:
    column align-items="start":
      image "{source}" width=100 height=400 object-fit="contain" testId="photo"
"#
        );
        let mut page = app(png(400, 100, 6), &page);
        settle(&mut page);
        let [x, y, _, h] = bounds(&page.display, "photo");
        let mixed = (0..h).filter(|dy| {
            let color = rgb(pixel(&page.display, x + 20, y + dy));
            !TURNED[0].iter().any(|corner| near(color, *corner))
        });
        assert!(mixed.count() < 5, "{source} is blurred");
    }
}

#[test]
fn a_packaged_picture_is_in_the_first_frame_that_shows_it() {
    // Each shows a red picture at the middle of `mark` or beside it.
    let dialog = r#"component App:
  state open = false
  action show:
    open = true
    showModal("about")
  view:
    scroll width=400 height=400:
      column:
        dialog id="about" aria-label="About":
          view position="relative" width=100 height=60:
            button "Mark" testId="mark" width=80 height=40 position="absolute" top=0 left=0
            if open:
              image "assets/a.png" width=160 height=80 position="absolute" top=0 left=0
        view height=3000
        button "Open" press=show testId="open"
        view height=1000
"#;
    let sticky = r#"component App:
  state open = false
  action show:
    open = true
  view:
    scroll width=400 height=400:
      column:
        view position="sticky" top=0 height=60 testId="mark":
          button "Open" press=show testId="open" width=80 height=40 position="absolute" top=0 left=100
          if open:
            image "assets/a.png" width=40 height=20 position="absolute" top=0 left=0
        view height=5000
"#;
    let next = r#"component App:
  state page = 1
  action next:
    page = page + 1
  view:
    column align-items="start":
      button "Next" press=next testId="open" width=80 height=40
      if page == 1:
        image "assets/a.png" width=10 height=5
        scroll width=400 height=300:
          column:
            view height=5000
            image "assets/a.png" width=40 height=20
      if page == 3:
        image "assets/a.png" width=80 height=40 position="absolute" top=0 left=200 testId="mark"
"#;
    for (of, source, presses, scrolled) in [
        ("a dialog", dialog, 1, 2900.),
        ("a sticky box", sticky, 1, 3000.),
        ("the next page", next, 2, 0.),
    ] {
        let mut page = app(png(400, 200, 1), source);
        settle(&mut page);
        if scrolled > 0. {
            send(&mut page.display, Input::Wheel(20, 200, scrolled));
            show(&mut page.display);
        }
        let mut frame = None;
        for _ in 0..presses {
            settle(&mut page);
            let (x, y) = middle(&page.display, "open");
            for input in [Input::Down(x, y), Input::Up(x, y)] {
                let message = page.display.targets().capture(input);
                let keep = |shown: exact_windows::Frame, _| {
                    frame = Some(shown.clone());
                    Ok(shown)
                };
                page.display.deliver(message, keep).unwrap();
            }
        }
        // Its place in the last frame, as the presenter has it.
        let shown = page.display.host.presented().unwrap();
        let node = page.display.host.find("mark");
        let control = shown.controls.iter().find(|c| Some(c.node) == node);
        let (x, y) = match (control, of) {
            (Some(control), _) => (control.rect.x, control.rect.y),
            (None, "the next page") => (200, 0),
            _ => (0, 0),
        };
        let first = rgb(frame.unwrap().pixel(x + 4, y + 4).unwrap());
        assert!(near(first, TURNED[0][0]), "{of} shows {first:?} first");
    }
}

/// A blue square with a red border on each side.
fn framed(side: u32, border: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut bytes, side, side);
    encoder.set_color(::png::ColorType::Rgb);
    let edge = |n: u32| n < border || n >= side - border;
    let pixels = (0..side * side).flat_map(|i| {
        if edge(i % side) || edge(i / side) {
            [255, 0, 0]
        } else {
            [0, 0, 255]
        }
    });
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(&pixels.collect::<Vec<_>>())
        .unwrap();
    writer.finish().unwrap();
    bytes
}

#[test]
fn an_icon_keeps_its_far_edge_in_every_box() {
    let source = r#"component App:
  view:
    view position="relative" width=100 height=100:
      image "assets/a.png" width=16 height=16 position="absolute" left=0 top=0 testId="large"
      image "assets/a.png" width=14 height=14 position="absolute" left=30 top=0 testId="small"
      image "assets/a.png" width=15.4 height=15.4 position="absolute" left=60 top=0 testId="between"
"#;
    let mut page = app(framed(64, 8), source);
    settle(&mut page);
    for (name, right) in [("large", 15), ("small", 43), ("between", 74)] {
        let [red, _, blue] = rgb(pixel(&page.display, right, 7));
        assert!(red > 150 && blue < 105, "{name} ends in {red}, {blue}");
    }
}

#[test]
fn a_picture_above_the_budget_shows_and_is_requested_once() {
    let photo = jpeg(4096, 2048);
    let (asked, requests) = std::sync::mpsc::channel();
    let web = serve_each(move |turn| {
        asked.send(turn).unwrap();
        photo.clone()
    });
    let source = format!(
        r#"component App:
  state told = ""
  action loaded:
    told = "loaded"
  view:
    column align-items="start":
      image "{web}" width=300 height=300 object-fit="none" testId="photo" load=loaded
      text `told ${{told}}` testId="told"
"#
    );
    let mut page = app(png(8, 8, 1), &source);
    page.says("told loaded");
    let start = std::time::Instant::now();
    let shown = |page: &Page| {
        let [x, y, ..] = bounds(&page.display, "photo");
        near(rgb(pixel(&page.display, x + 10, y + 10)), TURNED[0][0])
    };
    while !shown(&page) {
        assert!(start.elapsed() < Duration::from_secs(20), "no photo");
        let _ = page.woken.recv_timeout(QUIET);
        send(&mut page.display, Input::Tick);
        show(&mut page.display);
    }
    settle(&mut page);
    assert_eq!(requests.try_iter().count(), 1);
}

#[test]
fn a_file_that_cannot_show_reports_only_its_error() {
    let mut animated = b"RIFF\x1e\0\0\0WEBPVP8X\x0a\0\0\0\x02\0\0\0\x0f\0\0\x0f\0\0".to_vec();
    animated.extend(b"ANIM\0\0\0\0");
    let mut cut = png(200, 200, 1);
    cut.truncate(cut.len() - 40);
    for (of, bytes) in [("an animated WebP", animated), ("a cut PNG", cut)] {
        let source = format!(
            r#"component App:
  state told = ""
  action loaded:
    told = `${{told}}loaded.`
  action failed(reason: string):
    told = `${{told}}failed.`
  view:
    column align-items="start":
      image "{}" load=loaded error=failed
      text `told ${{told}}` testId="told"
"#,
            serve(bytes)
        );
        let mut page = app(png(8, 8, 1), &source);
        page.says("failed.");
        settle(&mut page);
        let told = page.display.host.text("told");
        assert_eq!(told.as_deref(), Some("told failed."), "{of}");
    }
}

#[test]
fn an_icon_of_the_system_has_its_picture_wherever_the_page_is() {
    let web = serve(png(1024, 1024, 1));
    for (image, above) in [
        (format!(r#"image "{web}""#), 0),
        (r#"image "assets/a.png" width=16 height=16"#.into(), 5000),
    ] {
        let source = format!(
            r#"component App:
  view:
    scroll width=400 height=400:
      column:
        view height={above}
        button -exact-menu="status" aria-label="A":
          {image}
"#
        );
        let mut page = app(png(40, 20, 1), &source);
        settle(&mut page);
        let host = &page.display.host;
        let Some(Face::Given(name)) = host.status_face(&host.statuses()[0], 16, 0, true) else {
            panic!("no face for {image}");
        };
        assert!(!host.picture(&name).unwrap().pixels.is_empty(), "{image}");
    }
}
