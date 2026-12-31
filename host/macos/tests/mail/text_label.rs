#[test]
#[ignore = "asks AppKit for the names of labels and selectable text on the worker"]
fn text_labels_on_appkit() {
    exercise_labels(true, "TextLabels", "");
}

#[test]
#[ignore = "asks AppKit for the names of shaped text on the main thread"]
fn text_labels_on_main() {
    exercise_labels(false, "ShapedLabels", r#" text-wrap="balance""#);
}

fn exercise_labels(worker: bool, name: &str, shaped: &str) {
    let source = format!(
        r##"component App:
  state spoken = "4.9 of 5 stars"
  state opened = 0
  action say(value: string):
    spoken = value
  action open:
    opened = opened + 1
  view:
    column width="100%" height="100%":
      input value=spoken input=say aria-label="Spoken" testId="spoken" width=200 height=24
      text "★ 4.9" aria-label=spoken testId="named"{shaped}
      text "★ 4.9" testId="bare"{shaped}
      text "★ 4.9" user-select="text" aria-label=spoken testId="copied"
      text "★ 4.9" user-select="text" testId="copied-bare"
      text "★ 4.9" aria-label=spoken aria-hidden=true testId="hidden"{shaped}
      button aria-label="Open the reviews" press=open testId="open":
        text "★ 4.9" aria-label=spoken testId="inside"
      text `${{opened}} opened` testId="opened"
      list virtualized=true width=220 height=120:
        for i in range(40) key=i:
          row height=20:
            if i < 20:
              text "★ 4.9" aria-label=`Row ${{i}}` testId=`row${{i}}`
            else:
              text "★ 4.9" testId=`row${{i}}`
"##
    );
    super::exercise_list_fixture(worker, name, &source, include_str!("TextLabelWindow.swift"));
}

#[test]
#[ignore = "checks the pixels of a caption in an AppKit window"]
fn caption_shadow_on_appkit() {
    let source = r##"component App:
  state lit = true
  action clear:
    lit = false
  view:
    column:
      text "78" font-size=32 width=160 color="black" background-color="white" text-shadow=(lit ? "70px 0 6px red" : "none") testId="caption"
      button "Clear" press=clear testId="clear"
"##;
    super::exercise_list_fixture(
        false,
        "CaptionShadow",
        source,
        r#"extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func id(_ name: String) -> UInt32 { host.testIds.first { $0.value == name }!.key }
    let caption = host.views[id("caption")]!
    func check(_ lit: Bool) {
      window.displayIfNeeded()
      let image = caption.bitmapImageRepForCachingDisplay(in: caption.bounds)!
      caption.cacheDisplay(in: caption.bounds, to: image)
      var red = 0, soft = 0
      for y in 0..<image.pixelsHigh {
        for x in (image.pixelsWide * 3 / 8)..<image.pixelsWide {
          let pixel = image.colorAt(x: x, y: y)!.usingColorSpace(.sRGB)!
          let strength = pixel.redComponent - pixel.greenComponent
          if strength > 0.1 { red += 1 }
          if strength > 0.1 && strength < 0.5 { soft += 1 }
        }
      }
      if lit ? red < 100 || soft < 80 : red != 0 {
        fatalError("lit=\(lit), red=\(red), soft=\(soft)")
      }
    }
    check(true)
    precondition(host.performAccessiblePress(id("clear")))
    check(false)
  }
}
"#,
    );
}
