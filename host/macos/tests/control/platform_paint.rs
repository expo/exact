use crate::{exercise_window, workspace_root};
use std::fs;

#[test]
#[ignore = "resolves class colours in an offscreen AppKit window"]
fn a_name_alone_repaints_inherited_ink_and_the_box() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    fs::write(
        app.join("app.json"),
        r#"{"app":{"id":"org.example.board","name":"Board"},"host":{"macos":{"workerEngine":false}}}"#,
    )
    .unwrap();
    fs::write(
        app.join("app.forma"),
        "forma Board\ntheme\n  dot = -exact-platform-color(macos systemTealColor, #ff00ff)\n  line = -exact-platform-color(macos systemOrangeColor, #ff00ff)\n",
    )
    .unwrap();
    fs::write(
        app.join("app.contract"),
        r##"component Board:
  state swap = false
  action flip:
    swap = !swap
  view:
    column color=(swap ? "line" : "dot"):
      text "Inherited" testId="ink"
      text testId="runs":
        text "Nested "
        text "Orange" color="line"
      text "Direct" testId="direct" color="-exact-platform-color(macos systemTealColor, #ff00ff)"
      box height=42 testId="fill" background-color=(swap ? "dot" : "line")
      box height=42 testId="fixed" background-color="#ff00ff"
      button "Switch" testId="flip" press=flip
"##,
    )
    .unwrap();
    exercise_window(
        app,
        &workspace_root().join("target/macos-platform-paint"),
        "Board",
        include_str!("PlatformPaintWindow.swift"),
        false,
    );
}
