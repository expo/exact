extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker else {
      fatalError("wrong session")
    }
    func id(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func until(_ ready: () -> Bool) {
      let limit = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > limit { fatalError("missing text update") }
        _ = RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    until { id("clear") != nil }
    window.layoutIfNeeded()
    let plain = host.views[id("plain")!] as! SceneTextView
    let spaced = host.views[id("spaces")!] as! SceneTextView
    let rich = host.views[id("reader")!] as! SceneTextView
    let selection = NSRange(location: 4, length: 5)
    func check(_ showing: Bool) {
      plain.updateLayer(allowDefer: false)
      let image = NSBitmapImageRep(cgImage: plain.layer!.contents as! CGImage)
      let yellow = (0..<image.pixelsWide).filter { x in
        (0..<image.pixelsHigh).contains { y in
          guard let color = image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { return false }
          return color.alphaComponent > 0.9 && color.redComponent > 0.95
            && color.greenComponent > 0.8 && color.blueComponent < 0.65
        }
      }
      precondition(yellow.isEmpty != showing)
      let line = "The quick brown fox"
      for (text, expected) in [
        (plain.readerText(plain.label!), line), (rich.readerText(rich.label!), line),
        (spaced.readerText(spaced.label!), line.uppercased()),
      ] {
        precondition(text.string == expected)
        var range = NSRange()
        let color =
          text.attribute(
            .backgroundColor, at: 4, longestEffectiveRange: &range,
            in: NSRange(location: 0, length: text.length)) as? NSColor
        precondition(
          showing ? color == packedNSColor(0xffe0_8aff) && range == selection : color == nil)
      }
    }
    check(true)
    rich.setAccessibilitySelectedTextRange(selection)
    precondition(rich.painted.range == selection)
    precondition(host.performAccessiblePress(id("clear")!))
    until { host.snapshot?.sideText(id("plain")!, .fielddecorations) == "" }
    check(false)
    precondition(rich.painted.range == selection)
  }
}
