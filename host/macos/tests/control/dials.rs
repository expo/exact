//! A slider repaints an existing layer and the next launch uses the saved hue.
use super::Picture;
use crate::{build_app, run_probe_command, MacosBuildOptions};
use std::{fs, process::Command};

#[test]
#[ignore = "builds and relaunches a packaged AppKit window"]
fn the_first_frame_and_the_slider_show_the_saved_hue() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"org.example.dial","name":"Dial"}}"#,
    )
    .unwrap();
    fs::write(
        app.join("app.forma"),
        r#"forma sample

dials
  hue: number = 295  in 0..360  step=1  runtime persist

theme
  primary.fill = light-dark(oklch(0.54 calc(0.11 + 0.1 * pow(max(0, cos((hue - 295) * 1deg)), 3)) hue), oklch(0.8 0.15 hue))
"#,
    )
    .unwrap();
    fs::write(
        app.join("app.contract"),
        r#"component App:
  action pick(value: number):
    setDial("hue", value)
  view:
    column:
      column height=100 background-color="primary.fill"
      column height=100 background-color="light-dark(#7c47d9, #c5a9ff)"
      column height=100 background-color="light-dark(#677823, #b2cb52)"
      input type="range" min=0 max=360 step=1 value=dial("hue") input=pick aria-label="Hue" testId="hue"
"#,
    )
    .unwrap();
    let host = build_app(
        app,
        &MacosBuildOptions {
            out_dir: Some(app.join("out")),
            unsigned: true,
            ..Default::default()
        },
    )
    .unwrap();
    for scheme in ["light", "dark"] {
        let show = |change| {
            let png = app.join("page.png");
            let mut cmd = Command::new(&host.executable);
            cmd.args(["--exact-background", "--exact-appearance", scheme])
                .arg("--exact-probe")
                .arg(app.join("report.json"))
                .arg("--exact-settings-dir")
                .arg(app.join(scheme))
                .arg("--exact-snapshot-png")
                .arg(&png)
                .arg("--exact-exit-after-probe");
            if change {
                cmd.args(["--exact-script", "range:hue:120"]);
            }
            assert!(run_probe_command(&host.executable, &mut cmd).success());
            // The window's display profile applies to both the dial and the fixed swatches.
            let picture = Picture::read(&png);
            [40, 140, 240].map(|y| picture.pixel(40, y))
        };
        let [initial, before, after] = show(false);
        assert_ne!(before, after);
        assert_eq!(initial, before, "{scheme} at launch");
        assert_eq!(show(true)[0], after, "{scheme} after input");
        assert_eq!(show(false)[0], after, "{scheme} at relaunch");
    }
}
