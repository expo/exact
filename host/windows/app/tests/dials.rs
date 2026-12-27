//! A dial of the design recolours the window while the app runs (LLP 1172.020).
#![cfg(feature = "standard")]
mod support;
use exact_plan::Plan;
use exact_windows::Display;
use exact_windows_api::App;
use exact_windows_app::Standard;
use std::path::Path;
use support::*;

const DESIGN: &str = "forma dials

dials
  hue: number = 295  in 0..360  step=1  runtime persist

theme
  surface.page = light-dark(oklch(0.985 0.005 hue), oklch(0.17 0.015 hue))
  brand.ink = light-dark(oklch(0.54 calc(0.11 + 0.1 * pow(max(0, cos((hue - 295) * 1deg)), 3)) hue), oklch(0.8 0.15 hue))
";

/// The middle of the slider is 120.
const PLACES: &str = r##"component App:
  state name = ""
  action pick(value: number):
    setDial("hue", value)
  action type(value: string):
    name = value
  view:
    column gap=6 align-items="start" padding=10 background-color="surface.page" testId="page":
      input type="range" min=0 max=240 step=1 value=dial("hue") input=pick aria-label="Hue" testId="hue" width=200 height=20
      text "Words" color="brand.ink" testId="words"
      text testId="paragraph":
        text "Plain "
        text "run" color="brand.ink"
      column background-color="brand.ink" width=40 height=20 testId="fill"
      column border="4px solid brand.ink" width=40 height=20 testId="edge"
      svg width=20 height=20 viewBox="0 0 20 20" testId="drawing":
        rect width=20 height=20 fill="brand.ink"
      image "assets/sample.png" width=30 height=30 -exact-tint-color="brand.ink" testId="tint"
      input type="text" value=name input=type placeholder="Name" aria-label="Name" color="#010203" background-color="brand.ink" testId="field"
      button background-color="brand.ink" color="surface.page" padding=10 testId="button":
        text "Press"
      column background-color="#123456" width=40 height=20 testId="literal"
"##;

fn compile() -> Plan {
    let app = tempfile::tempdir().unwrap();
    std::fs::write(app.path().join("app.forma"), DESIGN).unwrap();
    contract::compile_path_source(&app.path().join("app.contract"), PLACES).unwrap()
}

fn start(folder: &Path) -> Display<Standard> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../apps/apple-images");
    let keep = Some((folder, (|_| ()) as fn(&str)));
    launch(&root, App::default(), compile(), keep, || {})
}

/// The page and the ink in light and in dark. Every architecture gives these bits.
const DEFAULT: [[u32; 2]; 2] = [[0xfaf9fd, 0x7c47d9], [0x100e15, 0xc5a9ff]];
const CHOSEN: [[u32; 2]; 2] = [[0xf9fbf7, 0x677823], [0x0e1009, 0xb2cb52]];

fn shows(display: &mut Display<Standard>, colours: [[u32; 2]; 2]) {
    for (dark, [page, ink]) in [false, true].into_iter().zip(colours) {
        display.host.set_dark(dark);
        show(display);
        for (name, colour, least) in [
            ("page", page, 1000),
            ("words", ink, 5),
            ("paragraph", ink, 5),
            ("fill", ink, 800),
            ("edge", ink, 400),
            ("drawing", ink, 300),
            ("tint", ink, 100),
            ("field", ink, 100),
            ("button", ink, 100),
            ("button", page, 5),
            ("literal", 0x123456, 800),
        ] {
            let shown = count(display, name, colour);
            assert!(
                shown >= least,
                "{shown} of {colour:06x} on {name}, dark {dark}"
            );
        }
    }
    display.host.set_dark(false);
    show(display);
}

#[test]
fn seeded_every_place_follows_the_slider_and_a_restart_opens_in_the_saved_colours() {
    let folder = tempfile::tempdir().unwrap();
    let mut display = start(folder.path());
    shows(&mut display, DEFAULT);
    click(&mut display, "hue");
    shows(&mut display, CHOSEN);
    let everything = [0, 0, SIZE.0 as i32, SIZE.1 as i32];
    let left = colours(&display, bounds(&display, "fill"));
    drop(display);
    // `launch` draws one frame.
    let display = start(folder.path());
    assert_eq!(colours(&display, bounds(&display, "fill")), left);
    let first = colours(&display, everything);
    for colour in DEFAULT[0] {
        assert!(
            first.iter().all(|(shown, _)| *shown != colour),
            "{colour:06x}"
        );
    }
}
