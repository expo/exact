use crate::{exercise_window, workspace_root};
use std::fs;

#[test]
#[ignore = "resolves class colours in an offscreen AppKit window"]
fn a_name_alone_repaints_inherited_ink_and_the_box() {
    check_paint(true);
    check_paint(false);
}

fn check_paint(shaped: bool) {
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
    let source = r##"component Board:
  state swap = false
  action flip:
    swap = !swap
  view:
    column color=(swap ? "line" : "dot"):
      text "Inherited" testId="ink"
      text testId="runs" font-size=30:
        text "Nested "
        text "Orange" color="line"
      text "Direct" testId="direct" font-size=30 background-color="line" color="-exact-platform-color(macos systemTealColor, #ff00ff)"
      text "Board" testId="under" font-size=30 color="#000000" text-decoration-line="underline" text-decoration-color=(swap ? "dot" : "line")
      box width=120 height=40 testId="single" background-image="linear-gradient(to right, dot 25%, white 75%)"
      box width=120 height=40 testId="double" background-image=(swap ? "linear-gradient(to right, line 25%, dot 75%)" : "linear-gradient(to right, dot 25%, line 75%)")
      box width=120 height=40 testId="circle" background-image="radial-gradient(circle 40px, dot 25%, white 75%)"
      box width=120 height=40 testId="pair" background-image="radial-gradient(circle 40px, dot 25%, line 75%)"
      box width=120 height=40 testId="flat" background-image="radial-gradient(0px 10px, dot, line)"
      box width=120 height=40 testId="accent" background-image="linear-gradient(to right, -exact-platform-color(macos controlAccentColor, #00ff00), transparent)"
      box height=42 testId="fill" background-color=(swap ? "dot" : "line")
      box height=42 testId="fixed" background-color="#ff00ff"
      button "Switch" testId="flip" press=flip
"##;
    let source = if shaped {
        source.replace(
            "font-size=30",
            r#"font-size=30 text-wrap-style="balance" width=240"#,
        )
    } else {
        source.to_owned()
    };
    fs::write(app.join("app.contract"), source).unwrap();
    let output = if shaped {
        "target/macos-platform-paint"
    } else {
        "target/macos-label-paint"
    };
    exercise_window(
        app,
        &workspace_root().join(output),
        "Board",
        include_str!("PlatformPaintWindow.swift"),
        false,
    );
}
